//! Keeps a list of what went wrong, and sends it to Lifespan Software when someone asks.
//! Nothing leaves the device by itself. What's private is taken out before it's written down.
use crate::model::{Config, OutputKind};
use crate::web::{self, Request};
use crate::{dmx, jellyfin, lock, spotify, update, Shared};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const SITE: &str = "https://songlight.tavvi.app";
/// The oldest go first.
const MOST: usize = 150;
/// As much as the site takes, in bytes.
const LONGEST: usize = 19_000;

#[derive(Clone, PartialEq, Debug)]
struct Entry {
    at: String,
    kind: String,
    place: String,
    what: String,
    times: u32,
}

impl Entry {
    fn line(&self) -> String {
        let times = if self.times > 1 { format!(" ({} times)", self.times) } else { String::new() };
        format!("{} {} [{}] {}{times}", self.at, self.kind, self.place, self.what)
    }
    fn read(l: &str) -> Option<Entry> {
        let (at, rest) = (l.get(..19)?, l.get(20..)?);
        let (kind, rest) = rest.split_once(" [")?;
        let (place, what) = rest.split_once("] ")?;
        let times = what.strip_suffix(" times)").and_then(|w| w.rsplit_once(" (")).and_then(|(w, n)| Some((w, n.parse().ok()?)));
        let (what, times) = times.unwrap_or((what, 1));
        Some(Entry { at: at.into(), kind: kind.into(), place: place.into(), what: what.into(), times })
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub enum Phase {
    #[default]
    Idle,
    Sending,
    /// Its reference number.
    Sent(String),
    Failed(String),
}

/// Read from the file the first time it's needed.
static LOG: Mutex<Option<Vec<Entry>>> = Mutex::new(None);

pub fn file() -> PathBuf {
    Config::path().with_file_name("errors.log")
}

fn read() -> Vec<Entry> {
    // Tests must not touch the settings of whoever runs them.
    if cfg!(test) {
        return vec![];
    }
    std::fs::read_to_string(file()).unwrap_or_default().lines().filter_map(Entry::read).collect()
}

fn write(log: &[Entry]) {
    if cfg!(test) {
        return;
    }
    let path = file();
    let _ = path.parent().map(std::fs::create_dir_all);
    let text: String = log.iter().map(|e| e.line() + "\n").collect();
    let _ = std::fs::write(path, text);
}

fn add(mut held: MutexGuard<Option<Vec<Entry>>>, kind: &str, place: &str, what: &str) {
    let log = held.get_or_insert_with(read);
    let what = clean(what, &private());
    // The same again only counts up, so one fault can't push the others out.
    match log.iter_mut().rev().take(20).find(|e| e.kind == kind && e.place == place && e.what == what) {
        Some(e) => e.times += 1,
        None => log.push(Entry { at: stamp(SystemTime::now()), kind: kind.into(), place: place.into(), what, times: 1 }),
    }
    let extra = log.len().saturating_sub(MOST);
    log.drain(..extra);
    write(log);
}

/// Writes down that something went wrong.
pub fn note(place: &str, what: &str) {
    add(lock(&LOG), "error", place, what);
}

/// Writes down crashes too, even ones SongLight carries on after.
pub fn catch_crashes() {
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        let why = p.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| p.payload().downcast_ref::<String>().cloned()).unwrap_or_else(|| "no reason given".into());
        let at = p.location().map(|l| format!(" at {}:{}", l.file().replace('\\', "/").rsplit("/registry/src/").next().unwrap_or_default(), l.line())).unwrap_or_default();
        // Never waits: the crash may have come from in here.
        if let Ok(held) = LOG.try_lock() {
            add(held, "crash", "Crash", &format!("{why}{at}"));
        }
        usual(p);
    }));
}

pub fn count() -> usize {
    lock(&LOG).get_or_insert_with(read).len()
}

pub fn clear() {
    let mut log = lock(&LOG);
    *log = Some(vec![]);
    write(&[]);
}

/// Looks at every part's problem once a second, and writes down each new one.
pub fn watch(shared: Arc<Shared>) {
    let mut last: Vec<(&str, String)> = vec![];
    while !shared.stopping() {
        let now = problems(&shared);
        for p in now.iter().filter(|p| !last.contains(p)) {
            note(p.0, &p.1);
        }
        last = now;
        std::thread::sleep(Duration::from_secs(1));
    }
}

fn problems(s: &Shared) -> Vec<(&'static str, String)> {
    let mut all = vec![];
    if let dmx::Status::Problem(p) = &lock(&s.live).output {
        all.push(("Lights", p.clone()));
    }
    all.push(("Sound", lock(&s.audio).problem.clone()));
    all.push(("Music", lock(&s.music).problem.clone()));
    all.push(("DJ", lock(&s.dj).problem.clone()));
    all.push(("DJ tags", lock(&s.tag).problem.clone()));
    all.push(("Phones", lock(&s.remote).problem.clone()));
    all.push(("Wi-Fi", without_network(&lock(&s.host).wifi.problem)));
    if let spotify::Phase::Failed(p) = &lock(&s.spotify).phase {
        all.push(("Spotify", p.clone()));
    }
    if let update::Phase::Failed(p) = &lock(&s.update).phase {
        all.push(("Updates", p.clone()));
    }
    {
        let j = lock(&s.jellyfin);
        if let jellyfin::Phase::Failed(p) = &j.phase {
            all.push(("Jellyfin", p.clone()));
        }
        all.push(("Jellyfin library", j.library.problem.clone()));
        all.push(("Jellyfin players", j.remote.problem.clone()));
    }
    #[cfg(feature = "window")]
    {
        let p = lock(&s.screen);
        all.push(("Second screen", p.problem.clone()));
        all.push(("Second screen file", p.refused.clone()));
    }
    // Something still to be chosen isn't an error.
    all.retain(|(_, p)| !p.is_empty() && !p.starts_with("Choose "));
    all
}

/// Takes out the Wi-Fi's name, which Linux puts in quotes inside the brackets.
fn without_network(p: &str) -> String {
    let Some((ours, theirs)) = p.split_once(" (") else { return p.into() };
    let parts: Vec<_> = theirs.split('\'').enumerate().map(|(i, part)| if i % 2 == 1 { "[name]" } else { part }).collect();
    format!("{ours} ({}", parts.join("'"))
}

/// The report, just as it would be sent.
pub fn text(cfg: &Config, doing: &str, reply_to: &str) -> String {
    let lights = match cfg.output.kind {
        OutputKind::Preview => "Not connected",
        OutputKind::OpenDmx => "Open DMX USB",
        OutputKind::DmxPro => "DMX USB Pro",
        OutputKind::ArtNet => "Art-Net",
        OutputKind::Sacn => "sACN",
    };
    let mut head = format!("SongLight error report\nVersion: {}\nSystem: {}\nLights: {lights}, {} of them\n", update::CURRENT, system(), cfg.lights.len());
    let line = |s: &str, most: usize| s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(most).collect::<String>();
    // Typed by the person, so sent as it is.
    for (name, said) in [("What happened", line(doing, 1000)), ("Reply to", line(reply_to, 200))] {
        if !said.is_empty() {
            head += &format!("{name}: {said}\n");
        }
    }
    let log = lock(&LOG).get_or_insert_with(read).clone();
    if log.is_empty() {
        return head + "\nNo errors";
    }
    let mut room = LONGEST - head.len();
    let mut lines: Vec<String> = log.iter().rev().map(Entry::line).take_while(|l| { let fits = l.len() < room; room = room.saturating_sub(l.len() + 1); fits }).collect();
    lines.reverse();
    format!("{head}\n{}", lines.join("\n"))
}

/// Sends a report, away from the window.
pub fn send(shared: &Arc<Shared>, text: String) {
    let mut p = lock(&shared.report);
    if *p == Phase::Sending {
        return;
    }
    *p = Phase::Sending;
    drop(p);
    let s = shared.clone();
    std::thread::spawn(move || {
        let done = post(SITE, &text, &|| s.stopping());
        *lock(&s.report) = done.map_or_else(Phase::Failed, Phase::Sent);
    });
}

fn post(site: &str, text: &str, stop: &dyn Fn() -> bool) -> Result<String, String> {
    let r = Request {
        method: "POST",
        url: &format!("{site}/report"),
        headers: &["Content-Type: text/plain; charset=utf-8".into(), "X-App-Report: 1".into()],
        body: text.as_bytes(),
        limit: 64 * 1024,
        who: "Lifespan Software",
        allow_plain: cfg!(test),
    };
    let mut out = vec![];
    let status = web::fetch(&r, &mut out, stop).map_err(|e| format!("{e}. Check you're online, then try again"))?;
    let answer: serde_json::Value = serde_json::from_slice(&out).unwrap_or_default();
    match status {
        200..=299 => Ok(answer["ref"].as_str().unwrap_or_default().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(40).collect()),
        429 => Err("Several reports have been sent already. Try again in an hour".into()),
        _ => Err(format!("The report couldn't be sent (error {status}). Copy it and use Contact us instead")),
    }
}

/// Words that would say who or where someone is: their user name and their own folder.
fn private() -> Vec<(String, &'static str)> {
    let get = |k| std::env::var(k).ok().filter(|v: &String| v.len() > 2);
    let mut all = vec![];
    for k in ["USERPROFILE", "HOME"] {
        all.extend(get(k).map(|v| (v, "[home]")));
    }
    for k in ["USERNAME", "USER", "COMPUTERNAME"] {
        all.extend(get(k).filter(|v| !["root", "songlight"].contains(&v.as_str())).map(|v| (v, "[name]")));
    }
    all
}

/// Takes out what's private: names, email and network addresses, and long codes.
fn clean(text: &str, private: &[(String, &str)]) -> String {
    let mut text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    for (p, instead) in private {
        text = replace_word(&text, p, instead);
    }
    let part = |c: char| c.is_alphanumeric() || "._-@+=/:%?&~#\\[]".contains(c);
    let (mut out, mut word) = (String::new(), String::new());
    for c in text.chars().chain(['\n']) {
        if part(c) {
            word.push(c);
            continue;
        }
        out += &hide(&word);
        word.clear();
        if c != '\n' {
            out.push(c);
        }
    }
    out.chars().take(400).collect()
}

/// Replaces `what` wherever it stands alone, in any case.
fn replace_word(text: &str, what: &str, instead: &str) -> String {
    let (low, want) = (text.to_ascii_lowercase(), what.to_ascii_lowercase());
    let (mut out, mut from) = (String::new(), 0);
    for (at, _) in low.match_indices(&want) {
        let end = at + want.len();
        let joined = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        if joined(text[..at].chars().next_back()) || joined(text[end..].chars().next()) {
            continue;
        }
        out += &text[from..at];
        out += instead;
        from = end;
    }
    out + &text[from..]
}

fn hide(word: &str) -> String {
    let bare = word.trim_end_matches(['.', ':', '?']);
    let end = &word[bare.len()..];
    let is_ip = |w: &str| w.trim_start_matches('/').parse::<std::net::IpAddr>().is_ok() || w.trim_start_matches('/').parse::<std::net::SocketAddr>().is_ok();
    let known = ["github.com", "api.github.com", "spotify.com", "api.spotify.com", "accounts.spotify.com", "songlight.tavvi.app"];
    let hidden = if let Some((_, rest)) = bare.split_once("://") {
        let host = rest.split(['/', ':', '?']).next().unwrap_or_default();
        // The path and what follows may hold a key.
        if known.contains(&host) { Some(host) } else { Some("[address]") }
    } else if bare.split_once('@').is_some_and(|(a, b)| !a.is_empty() && b.contains('.')) {
        Some("[email]")
    } else if is_ip(bare) || is_ip(bare.split('/').next().unwrap_or_default()) {
        Some("[address]")
    } else if bare.split(|c: char| !c.is_ascii_alphanumeric()).any(|p| p.len() >= 20 && p.bytes().any(|b| b.is_ascii_digit()) && p.bytes().any(|b| b.is_ascii_alphabetic())) {
        Some("[code]")
    } else {
        None
    };
    hidden.map_or_else(|| word.into(), |h| format!("{h}{end}"))
}

/// "2026-12-31 21:04:05", in UTC.
fn stamp(t: SystemTime) -> String {
    let s = t.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
    let (day, time) = (s / 86400, s % 86400);
    // Howard Hinnant's civil_from_days.
    let z = day + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}", time / 3600, time / 60 % 60, time % 60)
}

#[cfg(windows)]
fn system() -> String {
    #[link(name = "ntdll")]
    extern "system" {
        fn RtlGetVersion(info: *mut [u32; 69]) -> i32;
    }
    // OSVERSIONINFOW: its size, major, minor, build, platform, then 128 letters of text.
    let mut v = [0u32; 69];
    v[0] = std::mem::size_of_val(&v) as u32;
    // SAFETY: the array has the size and alignment of the structure it stands for.
    if unsafe { RtlGetVersion(&mut v) } != 0 {
        return "Windows".into();
    }
    let name = if v[1] == 10 && v[3] >= 22000 { 11 } else { v[1] };
    format!("Windows {name}, build {}", v[3])
}

#[cfg(not(windows))]
fn system() -> String {
    let os = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let name = os.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).unwrap_or("Linux");
    format!("{}, {}", name.trim_matches('"'), std::env::consts::ARCH)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_things_are_taken_out() {
        let me = vec![(r"C:\Users\Sam".to_string(), "[home]"), ("Sam".to_string(), "[name]")];
        for (from, to) in [
            (r"C:\Users\Sam\Music\Same song.mp3 could not be opened", r"[home]\Music\Same song.mp3 could not be opened"),
            ("Hello SAM, is this Samba?", "Hello [name], is this Samba?"),
            ("Could not reach http://nas.home:8096/x?api_key=abc (no answer)", "Could not reach [address] (no answer)"),
            ("https://api.github.com/repos/a?b=c.", "api.github.com."),
            ("Sending to 192.168.1.50:6454 failed, or fe80::1 or /10.0.0.2", "Sending to [address] failed, or [address] or [address]"),
            ("write to sam.jones@example.co.uk now", "write to [email] now"),
            ("token 9f8e7d6c5b4a39281706f5e4d3c2b1a0", "token [code]"),
            ("Lost the USB adapter on COM3 (error 80070005)", "Lost the USB adapter on COM3 (error 80070005)"),
            ("two\nlines", "two lines"),
            ("index out of bounds at src/dj/mod.rs:120", "index out of bounds at src/dj/mod.rs:120"),
        ] {
            assert_eq!(clean(from, &me), to);
        }
        assert_eq!(without_network("That Wi-Fi didn't let the box join (Connection 'Sam home' failed)"), "That Wi-Fi didn't let the box join (Connection '[name]' failed)");
        assert_eq!(clean(&"é".repeat(900), &me).chars().count(), 400);
    }

    #[test]
    fn dates_are_right() {
        let at = |s| stamp(UNIX_EPOCH + Duration::from_secs(s));
        assert_eq!(at(0), "1970-01-01 00:00:00");
        assert_eq!(at(951_782_400), "2000-02-29 00:00:00");
        assert_eq!(at(1_798_751_045), "2026-12-31 21:04:05");
    }

    #[test]
    fn a_line_reads_back_as_it_was() {
        for (what, times) in [("The device [x] was unplugged", 1), ("Again", 12), ("Odd (2 times", 1)] {
            let e = Entry { at: "2026-12-31 21:04:05".into(), kind: "error".into(), place: "Sound".into(), what: what.into(), times };
            assert_eq!(Entry::read(&e.line()), Some(e));
        }
        assert_eq!(Entry::read("é"), None);
    }

    /// One test, because everything shares the one log.
    #[test]
    fn errors_are_kept_shown_and_sent() {
        clear();
        let shared = Shared::new(Config::default());
        lock(&shared.audio).problem = "No sound device".into();
        lock(&shared.live).output = dmx::Status::Problem("Choose which USB port the adapter is on".into());
        assert_eq!(problems(&shared), [("Sound", "No sound device".to_string())]);
        note("Sound", "No sound device");
        note("Sound", "No sound device");
        let t = text(&Config::default(), " It \n stopped ", "me@example.com");
        assert!(t.contains("[Sound] No sound device (2 times)") && t.contains("What happened: It stopped\nReply to: me@example.com\n"), "{t}");
        assert!(t.contains(concat!("Version: ", env!("CARGO_PKG_VERSION"))));
        for i in 0..400 {
            note("DJ", &format!("{i} {}", "long ".repeat(60)));
        }
        assert_eq!(count(), MOST);
        let t = text(&Config::default(), "", "");
        assert!(t.len() < 20_000 && t.contains(" 399 long") && !t.contains("Reply to"));
        clear();
        assert!(text(&Config::default(), "", "").ends_with("No errors"));

        #[cfg(not(windows))]
        {
            use std::io::{Read, Write};
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let site = format!("http://{}", l.local_addr().unwrap());
            let answers = std::thread::spawn(move || {
                for (status, body) in [("201 Created", r#"{"ok":true,"ref":"LS-10042<b>"}"#), ("429 Too Many", "{}"), ("502 Bad", "x")] {
                    let (mut s, _) = l.accept().unwrap();
                    let mut buf = [0; 4096];
                    let n = s.read(&mut buf).unwrap();
                    let asked = String::from_utf8_lossy(&buf[..n]).to_lowercase();
                    assert!(asked.starts_with("post /report ") && asked.contains("x-app-report: 1"), "{asked}");
                    write!(s, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
                }
            });
            assert_eq!(post(&site, "hello", &|| false), Ok("LS-10042b".into()));
            assert!(post(&site, "hello", &|| false).unwrap_err().contains("hour"));
            assert!(post(&site, "hello", &|| false).unwrap_err().contains("502"));
            answers.join().unwrap();
        }
    }
}
