//! Asks websites for things, with Windows' own web support.
#![cfg_attr(not(windows), allow(dead_code, unused_variables))]
use std::io::Write;

pub struct Request<'a> {
    pub method: &'a str,
    pub url: &'a str,
    /// Lines such as "Accept: text/plain".
    pub headers: &'a [String],
    pub body: &'a [u8],
    /// The longest answer to accept, in bytes.
    pub limit: u64,
    /// Who is being asked, for messages.
    pub who: &'a str,
    /// Lets http through, for servers at home.
    pub allow_plain: bool,
}

#[cfg(not(windows))]
pub fn fetch(r: &Request, to: &mut dyn Write, stop: &dyn Fn() -> bool) -> Result<u32, String> {
    // SongLight Box only uses this to send an error report, and its installer adds curl.
    let mut c = std::process::Command::new("curl");
    c.args(["-sS", "--max-time", "60", "--noproxy", "localhost,127.0.0.1", "-X", r.method, "--data-binary", "@-", "-w", "%{stderr}%{http_code}", r.url]);
    for h in r.headers {
        c.args(["-H", h]);
    }
    let pipe = std::process::Stdio::piped;
    let mut child = c.stdin(pipe()).stdout(pipe()).stderr(pipe()).spawn().map_err(|e| e.to_string())?;
    let _ = child.stdin.take().map(|mut i| i.write_all(r.body));
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let status = String::from_utf8_lossy(&out.stderr).into_owned();
    if !out.status.success() || out.stdout.len() as u64 > r.limit {
        return Err(format!("Could not reach {} ({})", r.who, status.trim().trim_end_matches("000").trim_end()));
    }
    to.write_all(&out.stdout).map_err(|e| e.to_string())?;
    status.trim().parse().map_err(|_| "No answer".into())
}

/// Follows redirects, but never from https to http, nor when a key could go to the wrong
/// place. Returns the status code.
#[cfg(windows)]
pub fn fetch(r: &Request, to: &mut dyn Write, stop: &dyn Fn() -> bool) -> Result<u32, String> {
    use std::ffi::c_void;
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Networking::WinHttp::*;

    struct Handle(*mut c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                let _ = unsafe { WinHttpCloseHandle(self.0) };
            }
        }
    }
    let e = |e: windows::core::Error| {
        let why = match e.code().0 as u32 & 0xffff {
            12002 => "it took too long to answer".into(),
            12007 => "there's nothing with that name".into(),
            12029 | 12030 => "nothing answered at that address".into(),
            12175 => "its security certificate isn't trusted by Windows".into(),
            _ => crate::why(&e),
        };
        format!("Could not reach {} ({why})", r.who)
    };
    let handle = |p: *mut c_void| if p.is_null() { Err(e(windows::core::Error::from_thread())) } else { Ok(Handle(p)) };

    let (secure, rest) = match r.url.strip_prefix("https://") {
        Some(u) => (true, u),
        None if r.allow_plain => (false, r.url.strip_prefix("http://").ok_or("Bad address")?),
        None => return Err("Refused an address that isn't secure".into()),
    };
    let (host, path) = rest.split_once('/').ok_or("Bad address")?;
    let (host, port) = match host.split_once(':') {
        Some((h, p)) => (h, p.parse().map_err(|_| "Bad address")?),
        None => (host, if secure { 443 } else { 80 }),
    };
    unsafe {
        let agent = HSTRING::from(concat!("SongLight/", env!("CARGO_PKG_VERSION")));
        let session = handle(WinHttpOpen(&agent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 30_000).map_err(e)?;
        let connection = handle(WinHttpConnect(session.0, &HSTRING::from(host), port, 0))?;
        let flags = if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let (method, path) = (HSTRING::from(r.method), HSTRING::from(format!("/{path}")));
        let request = handle(WinHttpOpenRequest(connection.0, &method, &path, PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags))?;
        if r.headers.iter().any(|h| h.starts_with("Authorization:")) {
            WinHttpSetOption(Some(request.0), WINHTTP_OPTION_REDIRECT_POLICY, Some(&WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_ne_bytes())).map_err(e)?;
        }
        let headers: Vec<u16> = r.headers.join("\r\n").encode_utf16().collect();
        let body = (!r.body.is_empty()).then_some(r.body.as_ptr() as *const c_void);
        let size = r.body.len() as u32;
        WinHttpSendRequest(request.0, (!headers.is_empty()).then_some(&headers[..]), body, size, size, 0).map_err(e)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(e)?;
        let (mut status, mut four) = (0u32, 4u32);
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut c_void),
            &mut four,
            std::ptr::null_mut(),
        )
        .map_err(e)?;
        let mut buf = vec![0u8; 64 * 1024];
        let mut total = 0u64;
        loop {
            if stop() {
                return Err("Stopped".into());
            }
            let mut got = 0u32;
            WinHttpReadData(request.0, buf.as_mut_ptr() as *mut c_void, buf.len() as u32, &mut got).map_err(e)?;
            if got == 0 {
                return Ok(status);
            }
            total += got as u64;
            if total > r.limit {
                return Err("The answer was larger than expected".into());
            }
            to.write_all(&buf[..got as usize]).map_err(|e| format!("Could not save the download ({e})"))?;
        }
    }
}
