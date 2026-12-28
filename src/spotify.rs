//! Makes a playlist in the person's own Spotify account. Spotify plays it: its rules
//! don't let other apps mix its music. Nothing here is kept except the client ID, and
//! signing in only allows changing playlists.
use crate::dj::plan::Style;
use crate::web::{self, Request};
use crate::{lock, Shared};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Typed into Spotify's page. Spotify lets the port differ when signing in.
pub const REDIRECT: &str = "http://127.0.0.1:8000/callback";
pub const DASHBOARD: &str = "https://developer.spotify.com/dashboard";
const SCOPE: &str = "playlist-modify-private";

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Names the person's own Spotify app. Not a secret.
    pub client_id: String,
    pub hours: f32,
    /// Optional, with commas between.
    pub artists: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { client_id: String::new(), hours: 2.0, artists: String::new() }
    }
}

pub fn valid_id(id: &str) -> bool {
    id.trim().len() == 32 && id.trim().bytes().all(|b| b.is_ascii_hexdigit())
}

#[derive(Clone, Default, PartialEq, Debug)]
pub enum Phase {
    #[default]
    Idle,
    /// Waiting for the person to agree in their browser.
    SignIn,
    Searching,
    /// The playlist's name, how many songs it has, and its address.
    Made(String, usize, String),
    Failed(String),
}

#[derive(Default)]
pub struct State {
    pub phase: Phase,
    /// A page for the window to open.
    pub open: Option<String>,
    cancel: bool,
    /// Lasts an hour. Never written down.
    token: Option<(String, Instant)>,
}

impl State {
    pub fn busy(&self) -> bool {
        matches!(self.phase, Phase::SignIn | Phase::Searching)
    }
    pub fn cancel(&mut self) {
        self.cancel = true;
    }
}

/// Starts making a playlist in the background.
pub fn make(shared: &Arc<Shared>, style: Style, s: &Settings) {
    {
        let mut st = lock(&shared.spotify);
        if st.busy() {
            return;
        }
        (st.phase, st.cancel) = (Phase::SignIn, false);
    }
    let (shared, s) = (shared.clone(), s.clone());
    std::thread::spawn(move || {
        let phase = match attempt(&shared, style, &s) {
            Ok((name, count, url)) => Phase::Made(name, count, url),
            Err(e) if e.is_empty() => Phase::Idle,
            Err(e) => Phase::Failed(e),
        };
        lock(&shared.spotify).phase = phase;
    });
}

fn attempt(shared: &Shared, style: Style, s: &Settings) -> Result<(String, usize, String), String> {
    let kept = lock(&shared.spotify).token.clone().filter(|t| t.1 > Instant::now());
    let token = match kept {
        Some((t, _)) => t,
        None => {
            let (t, seconds) = sign_in(shared, s.client_id.trim())?;
            lock(&shared.spotify).token = Some((t.clone(), Instant::now() + Duration::from_secs(seconds.saturating_sub(60))));
            t
        }
    };
    lock(&shared.spotify).phase = Phase::Searching;
    let r = build(style, s, &mut |method, path, body| {
        if stopped(shared) {
            return Err(String::new());
        }
        api(shared, &token, method, path, body)
    });
    if r.as_ref().is_err_and(|e| e == EXPIRED) {
        lock(&shared.spotify).token = None;
    }
    r
}

const EXPIRED: &str = "Spotify has signed you out. Press Make playlist again";

fn stopped(shared: &Shared) -> bool {
    shared.stopping() || lock(&shared.spotify).cancel
}

fn random<const N: usize>() -> [u8; N] {
    let mut b = [0; N];
    getrandom::fill(&mut b).expect("Windows can always make random numbers");
    b
}

/// Makes text safe to put in a web address.
pub fn escape(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn unescape(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), vec![], 0);
    while i < b.len() {
        let hex = b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        match (b[i], hex) {
            (b'%', Some(v)) => {
                out.push(v);
                i += 2;
            }
            (b'+', _) => out.push(b' '),
            (c, _) => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into()
}

/// Signs in through the person's own browser, so SongLight never sees their password.
fn sign_in(shared: &Shared, client_id: &str) -> Result<(String, u64), String> {
    if !valid_id(client_id) {
        return Err("That client ID isn't right. It has 32 letters and numbers".into());
    }
    let door = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|e| format!("Could not wait for Spotify's answer ({e})"))?;
    door.set_nonblocking(true).map_err(|e| e.to_string())?;
    let port = door.local_addr().map_err(|e| e.to_string())?.port();
    let redirect = REDIRECT.replace("8000", &port.to_string());
    let (verifier, state) = (URL_SAFE_NO_PAD.encode(random::<48>()), URL_SAFE_NO_PAD.encode(random::<16>()));
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    lock(&shared.spotify).open = Some(format!(
        "https://accounts.spotify.com/authorize?client_id={client_id}&response_type=code&redirect_uri={}&state={state}&scope={SCOPE}&code_challenge_method=S256&code_challenge={challenge}",
        escape(&redirect)
    ));
    let start = Instant::now();
    let code = loop {
        if stopped(shared) {
            return Err(String::new());
        }
        if start.elapsed() > Duration::from_secs(300) {
            return Err("Spotify's sign-in page wasn't finished in time".into());
        }
        match door.accept() {
            Ok((s, _)) => {
                if let Some(answer) = answer(s, &state) {
                    break answer?;
                }
            }
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    };
    let form = format!(
        "grant_type=authorization_code&code={}&redirect_uri={}&client_id={client_id}&code_verifier={verifier}",
        escape(&code),
        escape(&redirect)
    );
    let (status, v) = ask(shared, "POST", "https://accounts.spotify.com/api/token", &["Content-Type: application/x-www-form-urlencoded".into()], form.as_bytes())?;
    match v["access_token"].as_str() {
        Some(t) if status == 200 => Ok((t.into(), v["expires_in"].as_u64().unwrap_or(3600))),
        _ => Err(format!("Spotify would not sign you in (error {status}). Check the client ID and redirect address")),
    }
}

/// Reads the browser's visit back from Spotify. `None` when it is something else.
fn answer(mut s: TcpStream, state: &str) -> Option<Result<String, String>> {
    let _ = s.set_nonblocking(false);
    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    let mut b = vec![];
    let mut part = [0; 2048];
    while !b.windows(2).any(|w| w == b"\r\n") && b.len() < 16_384 {
        match s.read(&mut part) {
            Ok(n) if n > 0 => b.extend_from_slice(&part[..n]),
            _ => break,
        }
    }
    let result = read_visit(&String::from_utf8_lossy(&b), state);
    let (status, text) = match &result {
        Some(Ok(_)) => ("200 OK", "SongLight is connected to Spotify. You can close this page."),
        Some(Err(_)) => ("200 OK", "SongLight was not connected. You can close this page."),
        None => ("404 Not Found", "Nothing here."),
    };
    let page = format!("<!doctype html><meta charset=utf-8><title>SongLight</title><body style=\"font:18px sans-serif;margin:3em\"><p>{text}");
    let _ = write!(s, "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}", page.len());
    result
}

fn read_visit(request: &str, state: &str) -> Option<Result<String, String>> {
    let query = request.strip_prefix("GET /callback?")?.split_whitespace().next()?;
    let get = |k: &str| query.split('&').find_map(|p| p.strip_prefix(k)?.strip_prefix('=')).map(unescape);
    // Anything without our own random word did not come from this sign-in.
    if get("state").as_deref() != Some(state) {
        return None;
    }
    match get("code") {
        Some(c) if !c.is_empty() => Some(Ok(c)),
        _ => Some(Err("Spotify wasn't given permission, so no playlist was made".into())),
    }
}

fn ask(shared: &Shared, method: &str, url: &str, headers: &[String], body: &[u8]) -> Result<(u32, Value), String> {
    let mut out = vec![];
    let r = Request { method, url, headers, body, limit: 5_000_000, who: "Spotify", allow_plain: false };
    let status = web::fetch(&r, &mut out, &|| stopped(shared))?;
    Ok((status, serde_json::from_slice(&out).unwrap_or_default()))
}

fn api(shared: &Shared, token: &str, method: &str, path: &str, body: Option<Value>) -> Result<Value, String> {
    let mut headers = vec![format!("Authorization: Bearer {token}")];
    if body.is_some() {
        headers.push("Content-Type: application/json".into());
    }
    let text = body.map(|b| b.to_string()).unwrap_or_default();
    for turn in 0..3 {
        let (status, v) = ask(shared, method, &format!("https://api.spotify.com/v1/{path}"), &headers, text.as_bytes())?;
        let used_up = v.to_string().contains("QUOTA_EXCEEDED");
        match status {
            200..=299 => return Ok(v),
            401 => return Err(EXPIRED.into()),
            403 => return Err("Spotify refused. The account that made the client ID needs Premium, and yours must be that account or added to it".into()),
            429 if used_up => return Err("Spotify's daily limit for your client ID is used up. Try again tomorrow".into()),
            // Asked too quickly.
            429 | 500..=599 if turn < 2 => (0..50).take_while(|_| !stopped(shared)).for_each(|_| std::thread::sleep(Duration::from_millis(100))),
            s => return Err(format!("Spotify answered with error {s}")),
        }
    }
    unreachable!()
}

/// What to look for, from the start of the night to its peak.
fn searches(style: Style) -> &'static [&'static str] {
    match style {
        Style::Clubbing => &["deep house", "house", "tech house", "progressive house", "edm", "techno", "trance"],
        Style::Party => &["dance pop", "disco", "funk", "house", "pop dance", "edm"],
        Style::Chill => &["chillout", "downtempo", "lo-fi", "ambient pop", "neo soul"],
    }
}

struct Found {
    uri: String,
    key: String,
    artist: String,
    ms: u64,
}

fn read_songs(v: &Value) -> Vec<Found> {
    let items = v["tracks"]["items"].as_array().cloned().unwrap_or_default();
    items
        .iter()
        .filter_map(|t| {
            let (uri, name, artist) = (t["uri"].as_str()?, t["name"].as_str()?, t["artists"][0]["name"].as_str()?);
            let ms = t["duration_ms"].as_u64()?;
            // Leaves out short clips and whole mixes.
            if !uri.starts_with("spotify:track:") || !(100_000..=540_000).contains(&ms) || t["is_playable"] == json!(false) {
                return None;
            }
            // The same song comes in several versions.
            let short = name.split([',', '(', '[']).next().unwrap_or(name).split(" - ").next().unwrap_or(name);
            Some(Found { uri: uri.into(), key: format!("{artist}|{}", short.trim()).to_lowercase(), artist: artist.to_lowercase(), ms })
        })
        .collect()
}

type Api<'a> = &'a mut dyn FnMut(&str, &str, Option<Value>) -> Result<Value, String>;

/// Finds songs for each part of the night, then puts them in a new private playlist.
fn build(style: Style, s: &Settings, api: Api) -> Result<(String, usize, String), String> {
    let hours = s.hours.clamp(0.5, 6.0);
    let want = (hours * 3_600_000.0) as u64;
    let artists: Vec<String> = s.artists.split(',').map(|a| a.replace('"', "").trim().to_string()).filter(|a| !a.is_empty()).take(8).collect();
    let kinds = searches(style);
    let share = want / kinds.len() as u64;
    let mut songs: Vec<Found> = vec![];
    let mut total = 0u64;
    let mut liked: Vec<Found> = vec![];
    for a in &artists {
        let q = format!("artist:\"{}\"", a.chars().take(80).collect::<String>());
        liked.extend(read_songs(&api("GET", &format!("search?type=track&limit=10&q={}", escape(&q)), None)?).into_iter().take(6));
    }
    let each = liked.len().div_ceil(kinds.len());
    let mut liked = liked.into_iter();
    for (n, kind) in kinds.iter().enumerate() {
        let goal = share * (n as u64 + 1);
        let mut take = |found: Vec<Found>, songs: &mut Vec<Found>| {
            for f in found {
                let same = songs.iter().filter(|o| o.artist == f.artist).count();
                let most = if artists.iter().any(|a| a.to_lowercase() == f.artist) { 6 } else { 2 };
                if total < goal && same < most && !songs.iter().any(|o| o.key == f.key) {
                    total += f.ms;
                    songs.push(f);
                }
            }
        };
        take(liked.by_ref().take(each).collect(), &mut songs);
        // Somewhere different each time, so two playlists aren't the same.
        let from = random::<1>()[0] as usize % 6 * 10;
        for page in 0..6 {
            if page > 0 && songs.iter().map(|f| f.ms).sum::<u64>() >= goal {
                break;
            }
            let q = format!("genre:\"{kind}\"");
            let look = |q: &str, from: usize| format!("search?type=track&limit=10&offset={from}&q={}", escape(q));
            let mut found = read_songs(&api("GET", &look(&q, from + page * 10), None)?);
            if found.is_empty() {
                // Not every kind of music has Spotify's own label.
                found = read_songs(&api("GET", &look(kind, page * 10), None)?);
            }
            if found.is_empty() {
                break;
            }
            take(found, &mut songs);
        }
    }
    if songs.is_empty() {
        return Err("Spotify found no songs. Try again, or leave out the artists".into());
    }
    let name = format!("SongLight {}", style.label());
    let about = json!({ "name": name, "public": false, "description": "Made by SongLight" });
    let list = api("POST", "me/playlists", Some(about))?;
    let id = list["id"].as_str().filter(|i| i.bytes().all(|b| b.is_ascii_alphanumeric())).ok_or("Spotify's answer made no sense")?.to_string();
    for part in songs.chunks(100) {
        let uris: Vec<&str> = part.iter().map(|f| f.uri.as_str()).collect();
        api("POST", &format!("playlists/{id}/items"), Some(json!({ "uris": uris })))?;
    }
    Ok((name, songs.len(), format!("https://open.spotify.com/playlist/{id}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_own_sign_in_is_believed() {
        let visit = |q: &str| read_visit(&format!("GET /callback?{q} HTTP/1.1\r\nHost: x\r\n\r\n"), "abc");
        assert_eq!(visit("code=a%2Fb&state=abc"), Some(Ok("a/b".into())));
        assert_eq!(visit("code=a&state=wrong"), None);
        assert_eq!(visit("code=a"), None);
        assert!(matches!(visit("error=access_denied&state=abc"), Some(Err(_))));
        assert_eq!(read_visit("GET /favicon.ico HTTP/1.1\r\n", "abc"), None);
        assert_eq!(unescape(&escape("Beyoncé & \"x\"+%")), "Beyoncé & \"x\"+%");
        assert!(valid_id(&"0a".repeat(16)) && !valid_id("abc") && !valid_id(&"g".repeat(32)));
    }

    #[test]
    fn a_playlist_is_long_enough_and_has_no_repeats() {
        let mut calls: Vec<(String, String, Option<Value>)> = vec![];
        let mut n = 0;
        let r = build(Style::Clubbing, &Settings { artists: "One, \"Two\"".into(), ..Default::default() }, &mut |m, p, b| {
            calls.push((m.into(), p.into(), b));
            if m == "POST" {
                return Ok(json!({ "id": "list1" }));
            }
            let items: Vec<Value> = (0..10)
                .map(|i| {
                    n += 1;
                    // Every fifth is a song already seen, and one is far too long.
                    let k = if i % 5 == 4 { 1 } else { n };
                    let ms = if i == 3 { 3_600_000 } else { 200_000 };
                    json!({ "uri": format!("spotify:track:{k}"), "name": format!("Song {k} - Remix"), "artists": [{ "name": format!("A{k}") }], "duration_ms": ms })
                })
                .collect();
            Ok(json!({ "tracks": { "items": items } }))
        })
        .unwrap();
        assert_eq!(r.0, "SongLight Clubbing");
        assert!((36..=43).contains(&r.1), "two hours is about 36 songs: {}", r.1);
        assert_eq!(r.2, "https://open.spotify.com/playlist/list1");
        assert!(calls[1].1.contains("artist%3A%22Two%22"), "{}", calls[1].1);
        assert!(calls.len() < 20, "{} calls", calls.len());
        let made = &calls[calls.len() - 2];
        assert_eq!((made.1.as_str(), made.2.as_ref().unwrap()["public"].clone()), ("me/playlists", json!(false)));
        let added = calls.last().unwrap();
        assert_eq!(added.1, "playlists/list1/items");
        let uris = added.2.as_ref().unwrap()["uris"].as_array().unwrap().clone();
        let mut once = uris.clone();
        once.sort_by_key(|u| u.to_string());
        once.dedup();
        assert_eq!(once.len(), uris.len());
    }

    #[test]
    fn the_browser_gets_a_page_back() {
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let to = door.local_addr().unwrap();
        let t = std::thread::spawn(move || {
            let mut s = TcpStream::connect(to).unwrap();
            s.write_all(b"GET /callback?code=xyz&state=abc HTTP/1.1\r\n\r\n").unwrap();
            let mut page = String::new();
            let _ = s.read_to_string(&mut page);
            page
        });
        let (s, _) = door.accept().unwrap();
        assert_eq!(answer(s, "abc"), Some(Ok("xyz".into())));
        assert!(t.join().unwrap().contains("You can close this page"));
    }
}
