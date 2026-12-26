//! Looks for new versions on GitHub and installs them when the app closes.
#![cfg_attr(not(windows), allow(dead_code))]
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Updates {
    /// Download in the background, install when the app closes.
    #[default]
    Auto,
    /// Say so, and wait to be asked.
    Tell,
    Off,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ask {
    Check,
    /// Download if needed, then close, install and open again.
    Install,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Release {
    pub version: String,
    pub notes: String,
    url: String,
    sha256: String,
    size: u64,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub enum Phase {
    #[default]
    Idle,
    Checking,
    Latest,
    /// A newer version is out.
    Found,
    Downloading,
    Ready(PathBuf),
    Failed(String),
}

#[derive(Clone, Default, Debug)]
pub struct State {
    pub phase: Phase,
    pub release: Option<Release>,
    pub ask: Option<Ask>,
    /// The person pressed update: close now and open again afterwards.
    pub restart: bool,
}

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
const SETUP: &str = "SongLight-Setup.exe";
/// Only ever set while testing the updater against a stand-in for GitHub.
const TEST_FEED: Option<&str> = option_env!("SONGLIGHT_TEST_FEED");
const LARGEST: u64 = 100_000_000;

fn feed() -> &'static str {
    TEST_FEED.unwrap_or("https://api.github.com/repos/LifespanSoftware/songlight/releases/latest")
}

fn version(s: &str) -> Option<[u32; 3]> {
    let p: Vec<u32> = s.split('.').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    p.try_into().ok()
}

/// Reads GitHub's answer. `Ok(None)` means there is nothing newer.
pub fn read_release(json: &[u8], current: &str) -> Result<Option<Release>, String> {
    #[derive(Deserialize)]
    struct Asset {
        name: String,
        browser_download_url: String,
        size: u64,
        digest: Option<String>,
    }
    #[derive(Deserialize)]
    struct Latest {
        tag_name: String,
        body: Option<String>,
        #[serde(default)]
        draft: bool,
        #[serde(default)]
        prerelease: bool,
        assets: Vec<Asset>,
    }
    let r: Latest = serde_json::from_slice(json).map_err(|_| "GitHub's answer made no sense")?;
    let name = r.tag_name.trim_start_matches('v');
    let new = version(name).ok_or("The newest release has an unexpected version number")?;
    if r.draft || r.prerelease || Some(new) <= version(current) {
        return Ok(None);
    }
    let a = r.assets.into_iter().find(|a| a.name == SETUP).ok_or("The newest release has no installer")?;
    let home = "https://github.com/LifespanSoftware/songlight/releases/download/";
    if TEST_FEED.is_none() && !a.browser_download_url.starts_with(home) {
        return Err("The installer is somewhere unexpected".into());
    }
    let sha256 = a.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")).unwrap_or_default().to_lowercase();
    if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) || a.size == 0 || a.size > LARGEST {
        return Err("The newest release can't be checked".into());
    }
    Ok(Some(Release {
        version: name.into(),
        notes: r.body.unwrap_or_default(),
        url: a.browser_download_url,
        sha256,
        size: a.size,
    }))
}

/// The changelog lines worth showing: everything before "Try it".
pub fn plain_notes(notes: &str) -> Vec<String> {
    let mut out = vec![];
    for line in notes.lines().map(str::trim).take_while(|l| *l != "### Try it") {
        if let Some(l) = line.strip_prefix("- ") {
            out.push(l.replace("**", "").replace('`', ""));
        }
    }
    out
}

fn hash_file(path: &Path) -> std::io::Result<String> {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(std::fs::read(path)?);
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn genuine(path: &Path, r: &Release) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.len() == r.size) && hash_file(path).is_ok_and(|h| h == r.sha256)
}

fn folder() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from).join("SongLight").join("updates")
}

/// True when the installer put this copy here, so the installer can replace it.
pub fn installed() -> bool {
    std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("Uninstall.exe").exists())).unwrap_or(false)
}

#[cfg(windows)]
pub use win::{install, run};

#[cfg(windows)]
mod win {
    use super::*;
    use crate::{lock, Shared};
    use std::ffi::c_void;
    use std::io::Write;
    use std::sync::Arc;
    use std::time::{Duration, Instant};
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::Networking::WinHttp::*;

    pub fn run(shared: Arc<Shared>) {
        // Whatever was downloaded last time is installed by now, or out of date.
        let _ = std::fs::remove_dir_all(folder());
        let mut next = Instant::now() + Duration::from_secs(5);
        while !shared.stopping() {
            std::thread::sleep(Duration::from_millis(200));
            let ask = lock(&shared.update).ask.take();
            let mode = lock(&shared.cfg).updates;
            let due = mode != Updates::Off && Instant::now() >= next;
            if ask.is_none() && !due {
                continue;
            }
            if ask != Some(Ask::Install) || lock(&shared.update).release.is_none() {
                next = Instant::now() + Duration::from_secs(24 * 3600);
                check(&shared);
            }
            let wanted = ask == Some(Ask::Install) || (mode == Updates::Auto && installed());
            if wanted {
                download(&shared);
            }
            let mut u = lock(&shared.update);
            if ask == Some(Ask::Install) && matches!(u.phase, Phase::Ready(_)) {
                u.restart = true;
            }
        }
    }

    fn set(shared: &Shared, phase: Phase) {
        lock(&shared.update).phase = phase;
    }

    fn check(shared: &Shared) {
        // Keep an update that is already waiting to be installed.
        let before = lock(&shared.update).clone();
        set(shared, Phase::Checking);
        let mut json = vec![];
        let result = fetch(feed(), 5_000_000, &mut json, shared).and_then(|status| match status {
            200 => read_release(&json, CURRENT),
            404 => Ok(None),
            s => Err(format!("GitHub answered with error {s}")),
        });
        let mut u = lock(&shared.update);
        match result {
            Ok(Some(r)) => {
                u.phase = if before.release.as_ref() == Some(&r) && matches!(before.phase, Phase::Ready(_)) { before.phase } else { Phase::Found };
                u.release = Some(r);
            }
            Ok(None) => {
                u.phase = Phase::Latest;
                u.release = None;
            }
            Err(e) => u.phase = if matches!(before.phase, Phase::Ready(_)) { before.phase } else { Phase::Failed(e) },
        }
    }

    fn download(shared: &Shared) {
        let (phase, release) = {
            let u = lock(&shared.update);
            (u.phase.clone(), u.release.clone())
        };
        let Some(r) = release else { return };
        if matches!(phase, Phase::Ready(_)) {
            return;
        }
        set(shared, Phase::Downloading);
        let get = || -> Result<PathBuf, String> {
            let disk = |e: std::io::Error| format!("Could not save the update ({e})");
            let path = folder().join(format!("SongLight-{}.exe", r.version));
            let part = path.with_extension("part");
            std::fs::create_dir_all(folder()).map_err(disk)?;
            let mut file = std::fs::File::create(&part).map_err(disk)?;
            let status = fetch(&r.url, r.size, &mut file, shared)?;
            if status != 200 {
                return Err(format!("The download answered with error {status}"));
            }
            file.sync_all().map_err(disk)?;
            drop(file);
            if !genuine(&part, &r) {
                let _ = std::fs::remove_file(&part);
                return Err("The download didn't match the release, so it was deleted".into());
            }
            std::fs::rename(&part, &path).map_err(disk)?;
            Ok(path)
        };
        let result = get();
        set(shared, result.map_or_else(Phase::Failed, Phase::Ready));
    }

    /// Called once the app has closed. Starts the installer, which waits for this
    /// program to finish before replacing it.
    pub fn install(shared: &Shared) {
        let u = lock(&shared.update).clone();
        let auto = lock(&shared.cfg).updates == Updates::Auto;
        let (Phase::Ready(path), Some(r)) = (u.phase, u.release) else { return };
        if !(auto || u.restart) || !installed() || !genuine(&path, &r) {
            return;
        }
        let mut c = std::process::Command::new(&path);
        c.arg("/S").arg("/UPDATE");
        if u.restart {
            c.arg("/RESTART");
        }
        let _ = c.spawn();
    }

    struct Handle(*mut c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                let _ = unsafe { WinHttpCloseHandle(self.0) };
            }
        }
    }
    fn handle(p: *mut c_void) -> Result<Handle, String> {
        if p.is_null() { Err(offline(&windows::core::Error::from_thread())) } else { Ok(Handle(p)) }
    }

    fn offline(e: &windows::core::Error) -> String {
        format!("Could not reach GitHub ({})", crate::why(e))
    }

    /// Reads an address with Windows' own web support, following redirects but
    /// never from https to http. Returns the status code.
    fn fetch(url: &str, limit: u64, to: &mut impl Write, shared: &Shared) -> Result<u32, String> {
        let (secure, rest) = match url.strip_prefix("https://") {
            Some(r) => (true, r),
            None if TEST_FEED.is_some() => (false, url.strip_prefix("http://").ok_or("Bad address")?),
            None => return Err("Refused an address that isn't secure".into()),
        };
        let (host, path) = rest.split_once('/').ok_or("Bad address")?;
        let (host, port) = match host.split_once(':') {
            Some((h, p)) => (h, p.parse().map_err(|_| "Bad address")?),
            None => (host, if secure { 443 } else { 80 }),
        };
        let e = |e: windows::core::Error| offline(&e);
        unsafe {
            let agent = HSTRING::from(format!("SongLight/{CURRENT}"));
            let session = handle(WinHttpOpen(&agent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
            WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 30_000).map_err(e)?;
            let connection = handle(WinHttpConnect(session.0, &HSTRING::from(host), port, 0))?;
            let flags = if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
            let request = handle(WinHttpOpenRequest(connection.0, w!("GET"), &HSTRING::from(format!("/{path}")), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags))?;
            WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(e)?;
            WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(e)?;
            let (mut status, mut size) = (0u32, 4u32);
            WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some(&mut status as *mut u32 as *mut c_void),
                &mut size,
                std::ptr::null_mut(),
            )
            .map_err(e)?;
            let mut buf = vec![0u8; 64 * 1024];
            let mut total = 0u64;
            loop {
                if shared.stopping() {
                    return Err("Stopped".into());
                }
                let mut got = 0u32;
                WinHttpReadData(request.0, buf.as_mut_ptr() as *mut c_void, buf.len() as u32, &mut got).map_err(e)?;
                if got == 0 {
                    return Ok(status);
                }
                total += got as u64;
                if total > limit {
                    return Err("The answer was larger than expected".into());
                }
                to.write_all(&buf[..got as usize]).map_err(|e| format!("Could not save the update ({e})"))?;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json(tag: &str, url: &str, digest: &str) -> Vec<u8> {
        format!(
            r####"{{"tag_name":"{tag}","body":"### Added\n\n- **New** thing.\n\n### Try it\n\n- Press it.","draft":false,"prerelease":false,
            "assets":[{{"name":"SHA256SUMS.txt","browser_download_url":"x","size":1,"digest":null}},
            {{"name":"SongLight-Setup.exe","browser_download_url":"{url}","size":10,"digest":"{digest}"}}]}}"####
        )
        .into_bytes()
    }
    const URL: &str = "https://github.com/LifespanSoftware/songlight/releases/download/v0.1.10/SongLight-Setup.exe";

    #[test]
    fn only_newer_versions_count() {
        let sum = format!("sha256:{}", "a".repeat(64));
        let r = read_release(&json("v0.1.10", URL, &sum), "0.1.9").unwrap().unwrap();
        assert_eq!((r.version.as_str(), plain_notes(&r.notes)), ("0.1.10", vec!["New thing.".to_string()]));
        for current in ["0.1.10", "0.1.11", "1.0.0"] {
            assert_eq!(read_release(&json("v0.1.10", URL, &sum), current).unwrap(), None);
        }
    }

    #[test]
    fn suspicious_releases_are_refused() {
        let sum = format!("sha256:{}", "a".repeat(64));
        assert!(read_release(&json("v0.2.0", "https://example.com/SongLight-Setup.exe", &sum), "0.1.0").is_err());
        assert!(read_release(&json("v0.2.0", URL, ""), "0.1.0").is_err());
        assert!(read_release(&json("latest", URL, &sum), "0.1.0").is_err());
        assert!(read_release(b"<html>", "0.1.0").is_err());
    }

    #[test]
    fn a_changed_download_is_not_genuine() {
        let path = std::env::temp_dir().join(format!("songlight-test-{}", std::process::id()));
        std::fs::write(&path, b"abc").unwrap();
        let mut r = Release {
            version: "9.9.9".into(),
            notes: String::new(),
            url: String::new(),
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
            size: 3,
        };
        assert!(genuine(&path, &r));
        std::fs::write(&path, b"abd").unwrap();
        assert!(!genuine(&path, &r));
        r.size = 4;
        assert!(!genuine(&path, &r));
        std::fs::remove_file(path).unwrap();
    }
}
