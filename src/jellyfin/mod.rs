//! Plays music from the person's own Jellyfin server. They approve SongLight in Jellyfin
//! with a short code, so their password is never typed here.
pub mod remote;

use crate::web::{self, Request};
use crate::{lock, Shared};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub address: String,
    pub server: String,
    pub user: String,
    user_id: String,
    device: String,
    /// Lets this PC in. Windows locks it to the person's own account.
    key: String,
    pub chosen: Option<Chosen>,
    /// The player to control, by its device.
    pub player: String,
    /// Decides which songs are taken from a big library.
    pub pick: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Kind {
    Everything,
    Playlist,
    Album,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Chosen {
    pub kind: Kind,
    pub id: String,
    pub name: String,
}

impl Chosen {
    pub fn everything() -> Chosen {
        Chosen { kind: Kind::Everything, id: String::new(), name: "Whole library".into() }
    }
}

/// Songs taken from a whole library, because each has to be fetched and listened to.
pub const SOME: usize = 200;
const MOST: usize = 1000;

impl Settings {
    pub fn connected(&self) -> bool {
        !self.key.is_empty()
    }
    /// Changes when the list of songs would.
    pub fn source(&self) -> String {
        let c = self.chosen.as_ref().filter(|_| self.connected());
        c.map_or(String::new(), |c| format!("{}|{}|{:?}|{}|{}", self.address, self.user_id, c.kind, c.id, self.pick))
    }
}

/// A song on the server.
#[derive(Clone, Debug, PartialEq)]
pub struct Song {
    pub id: String,
    pub title: String,
    pub artist: String,
    /// Changes when the file does.
    pub version: String,
    /// The original file can be read here. Otherwise Jellyfin turns it into a FLAC.
    pub original: Option<String>,
    /// Whose picture to show.
    pub art: Option<String>,
}

/// Why something couldn't be fetched.
#[derive(Clone, Debug, PartialEq)]
pub enum Fail {
    /// The server can't be reached or won't let this PC in, so try again later.
    Away(String),
    /// Only this song is a problem.
    Song(String),
}

#[derive(Clone, Default, PartialEq, Debug)]
pub enum Phase {
    #[default]
    Idle,
    Finding,
    /// The code to type into Jellyfin.
    Code(String),
    Failed(String),
}

#[derive(Default)]
pub struct State {
    pub phase: Phase,
    /// A finished connection, for the window to save.
    pub found: Option<Settings>,
    /// Playlists and albums, once asked for.
    pub lists: Option<Result<Vec<Chosen>, String>>,
    pub looking: bool,
    pub remote: remote::Remote,
    cancel: bool,
}

impl State {
    pub fn busy(&self) -> bool {
        matches!(self.phase, Phase::Finding | Phase::Code(_))
    }
    pub fn cancel(&mut self) {
        self.cancel = true;
    }
}

/// Whether an address is on the home network, where unencrypted connections are usual.
fn at_home(host: &str) -> bool {
    if let Ok(ip) = host.parse::<Ipv4Addr>() {
        // Tailscale and similar private networks use 100.64 to 100.127.
        return ip.is_private() || ip.is_loopback() || ip.is_link_local() || (ip.octets()[0] == 100 && ip.octets()[1] & 0xc0 == 64);
    }
    !host.contains('.') || [".local", ".lan", ".home", ".home.arpa", ".internal", ".localdomain", ".ts.net"].iter().any(|e| host.ends_with(e))
}

/// Tidies a typed address, filling in what people usually leave out.
pub fn tidy(typed: &str) -> Result<String, String> {
    let bad = || "That doesn't look like a server address. It's usually something like 192.168.1.20:8096".to_string();
    let t = typed.trim().split("/web").next().unwrap_or_default().trim_end_matches('/').to_lowercase();
    let (scheme, rest) = match t.split_once("://") {
        Some((s @ ("http" | "https"), r)) => (Some(s), r),
        Some(_) => return Err(bad()),
        None => (None, t.as_str()),
    };
    let (place, path) = rest.split_once('/').map_or((rest, String::new()), |(a, b)| (a, format!("/{b}")));
    let (host, port) = place.split_once(':').map_or((place, None), |(h, p)| (h, Some(p)));
    let plain = |s: &str| s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_./".contains(&b));
    if host.is_empty() || !plain(host) || !plain(&path) || port.is_some_and(|p| p.parse::<u16>().is_err()) {
        return Err(bad());
    }
    let home = at_home(host);
    let scheme = scheme.unwrap_or(if home { "http" } else { "https" });
    if scheme == "http" && !home {
        return Err("Over the internet, the address must start with https:// so nobody can listen in".into());
    }
    let port = match port {
        Some(p) => format!(":{p}"),
        None if scheme == "http" && path.is_empty() => ":8096".into(),
        None => String::new(),
    };
    Ok(format!("{scheme}://{host}{port}{path}"))
}

const SIGNED_OUT: &str = "Jellyfin has signed this PC out. Disconnect, then connect again";

fn get(s: &Settings, token: &str, method: &str, path: &str, body: Option<Value>, limit: u64, stop: &dyn Fn() -> bool) -> Result<Vec<u8>, Fail> {
    let mut who = format!("Authorization: MediaBrowser Client=\"SongLight\", Device=\"Windows PC\", DeviceId=\"{}\", Version=\"{}\"", s.device, env!("CARGO_PKG_VERSION"));
    if !token.is_empty() {
        who += &format!(", Token=\"{token}\"");
    }
    let mut headers = vec![who];
    if body.is_some() {
        headers.push("Content-Type: application/json".into());
    }
    let text = body.map(|b| b.to_string()).unwrap_or_default();
    let url = format!("{}{path}", s.address);
    let r = Request { method, url: &url, headers: &headers, body: text.as_bytes(), limit, who: "Jellyfin", allow_plain: true };
    let mut out = vec![];
    match web::fetch(&r, &mut out, stop).map_err(Fail::Away)? {
        200..=299 => Ok(out),
        300..=399 => Err(Fail::Away("That address passes on to another one. Try it with https:// at the front".into())),
        401 => Err(Fail::Away(SIGNED_OUT.into())),
        403 => Err(Fail::Song("isn't allowed for your Jellyfin user".into())),
        404 => Err(Fail::Song("is no longer on the server".into())),
        502..=504 => Err(Fail::Away("Jellyfin is still starting, or too busy".into())),
        n => Err(Fail::Song(format!("could not be sent by Jellyfin (error {n})"))),
    }
}

fn ask(s: &Settings, token: &str, method: &str, path: &str, body: Option<Value>, stop: &dyn Fn() -> bool) -> Result<Value, String> {
    let b = get(s, token, method, path, body, 50_000_000, stop).map_err(|f| match f {
        Fail::Away(e) => e,
        Fail::Song(e) => format!("Jellyfin didn't understand: it {e}"),
    })?;
    if b.is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_slice(&b).map_err(|_| "Something answered at that address, but it isn't Jellyfin".into())
}

fn stopped(shared: &Shared) -> bool {
    shared.stopping() || lock(&shared.jellyfin).cancel
}

/// Starts connecting in the background. The result turns up in `State::found`.
pub fn connect(shared: &Arc<Shared>, address: &str) {
    {
        let mut st = lock(&shared.jellyfin);
        if st.busy() {
            return;
        }
        (st.phase, st.cancel) = (Phase::Finding, false);
    }
    let (shared, address) = (shared.clone(), address.to_string());
    std::thread::spawn(move || {
        let r = sign_in(&shared, &address);
        let mut st = lock(&shared.jellyfin);
        st.phase = match r {
            Ok(s) => {
                st.found = Some(s);
                st.lists = None;
                Phase::Idle
            }
            Err(_) if st.cancel => Phase::Idle,
            Err(e) => Phase::Failed(e),
        };
    });
}

fn sign_in(shared: &Shared, typed: &str) -> Result<Settings, String> {
    let stop = || stopped(shared);
    let mut id = [0u8; 16];
    getrandom::fill(&mut id).map_err(|e| e.to_string())?;
    let mut s = Settings { address: tidy(typed)?, device: id.iter().map(|b| format!("{b:02x}")).collect(), pick: 1, ..Default::default() };
    let info = ask(&s, "", "GET", "/System/Info/Public", None, &stop)?;
    if !info["ProductName"].as_str().is_some_and(|p| p.contains("Jellyfin")) {
        return Err("Something answered at that address, but it isn't Jellyfin".into());
    }
    s.server = info["ServerName"].as_str().unwrap_or("Jellyfin").into();
    if ask(&s, "", "GET", "/QuickConnect/Enabled", None, &stop)? != json!(true) {
        return Err("Quick Connect is turned off on this server. Its owner can turn it on in Jellyfin's Dashboard, under General".into());
    }
    let r = ask(&s, "", "POST", "/QuickConnect/Initiate", None, &stop)?;
    let (Some(secret), Some(code)) = (r["Secret"].as_str(), r["Code"].as_str()) else { return Err("Jellyfin gave no code. Try again".into()) };
    if !secret.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err("Jellyfin's answer made no sense".into());
    }
    lock(&shared.jellyfin).phase = Phase::Code(code.into());
    let start = Instant::now();
    loop {
        for _ in 0..20 {
            if stop() {
                return Err(String::new());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        if start.elapsed() > Duration::from_secs(600) {
            return Err("The code wasn't used in time. Try again".into());
        }
        if ask(&s, "", "GET", &format!("/QuickConnect/Connect?secret={secret}"), None, &stop)?["Authenticated"] == json!(true) {
            break;
        }
    }
    let r = ask(&s, "", "POST", "/Users/AuthenticateWithQuickConnect", Some(json!({ "Secret": secret })), &stop)?;
    let (Some(token), Some(user)) = (r["AccessToken"].as_str(), r["User"]["Id"].as_str()) else { return Err("Jellyfin didn't let this PC in".into()) };
    if !plain_id(user) || !plain_id(token) {
        return Err("Jellyfin's answer made no sense".into());
    }
    s.user_id = user.into();
    s.user = r["User"]["Name"].as_str().unwrap_or_default().into();
    s.key = STANDARD.encode(hide(token.as_bytes())?);
    Ok(s)
}

/// Tells the server to forget this PC.
pub fn disconnect(s: &Settings) {
    let s = s.clone();
    std::thread::spawn(move || {
        if let Ok(t) = token(&s) {
            let _ = get(&s, &t, "POST", "/Sessions/Logout", None, 10_000, &|| false);
        }
    });
}

fn plain_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn token(s: &Settings) -> Result<String, String> {
    let open = || String::from_utf8(show(&STANDARD.decode(&s.key).ok()?)?).ok();
    open().filter(|t| plain_id(t)).ok_or_else(|| SIGNED_OUT.into())
}

/// Finds playlists and albums in the background.
pub fn look(shared: &Arc<Shared>, s: &Settings) {
    if std::mem::replace(&mut lock(&shared.jellyfin).looking, true) {
        return;
    }
    let (shared, s) = (shared.clone(), s.clone());
    std::thread::spawn(move || {
        let r = lists(&s, &|| shared.stopping());
        let mut st = lock(&shared.jellyfin);
        (st.lists, st.looking) = (Some(r), false);
    });
}

fn all(s: &Settings, token: &str, path: &str, most: usize, stop: &dyn Fn() -> bool) -> Result<Vec<Value>, String> {
    let mut out = vec![];
    while out.len() < most {
        let mut v = ask(s, token, "GET", &format!("{path}&userId={}&enableUserData=false&startIndex={}&limit=500", s.user_id, out.len()), None, stop)?;
        let Value::Array(part) = v["Items"].take() else { break };
        let n = part.len();
        out.extend(part);
        if n < 500 {
            break;
        }
    }
    out.truncate(most);
    Ok(out)
}

fn lists(s: &Settings, stop: &dyn Fn() -> bool) -> Result<Vec<Chosen>, String> {
    let t = token(s)?;
    let mut out = vec![Chosen::everything()];
    for (kind, name) in [(Kind::Playlist, "Playlist"), (Kind::Album, "MusicAlbum")] {
        let found = all(s, &t, &format!("/Items?includeItemTypes={name}&recursive=true&sortBy=SortName"), 10_000, stop)?;
        out.extend(found.iter().filter_map(|v| {
            // Playlists of films are no use here.
            if kind == Kind::Playlist && v["MediaType"].as_str().is_some_and(|m| m == "Video") {
                return None;
            }
            let id = v["Id"].as_str().filter(|i| plain_id(i))?;
            let mut name = v["Name"].as_str()?.to_string();
            if let Some(a) = v["AlbumArtist"].as_str().filter(|a| !a.is_empty()) {
                name += &format!(", {a}");
            }
            Some(Chosen { kind, id: id.into(), name })
        }));
    }
    Ok(out)
}

/// The songs in whatever was chosen.
pub fn songs(s: &Settings, stop: &dyn Fn() -> bool) -> Result<Vec<Song>, String> {
    let Some(c) = &s.chosen else { return Ok(vec![]) };
    let t = token(s)?;
    let detail = "fields=MediaSources";
    let found = match c.kind {
        Kind::Playlist => all(s, &t, &format!("/Playlists/{}/Items?{detail}", c.id), MOST, stop)?,
        Kind::Album => all(s, &t, &format!("/Items?parentId={}&includeItemTypes=Audio&recursive=true&{detail}", c.id), MOST, stop)?,
        Kind::Everything => {
            let every = all(s, &t, "/Items?includeItemTypes=Audio&recursive=true&sortBy=SortName", 50_000, stop)?;
            let mut ids: Vec<&str> = every.iter().filter(|v| fits(v)).filter_map(|v| v["Id"].as_str().filter(|i| plain_id(i))).collect();
            ids.sort_by_key(|id| order(id, s.pick));
            ids.truncate(SOME);
            let mut out = vec![];
            for part in ids.chunks(50) {
                out.extend(all(s, &t, &format!("/Items?ids={}&{detail}", part.join(",")), 50, stop)?);
            }
            out
        }
    };
    let mut out: Vec<Song> = vec![];
    for song in found.iter().filter(|v| fits(v)).filter_map(read_song) {
        // A playlist can hold the same song twice.
        if !out.iter().any(|o| o.id == song.id) {
            out.push(song);
        }
    }
    Ok(out)
}

/// The same songs come out for the same `pick`, so they are only listened to once.
fn order(id: &str, pick: u32) -> u64 {
    // FNV-1a, which gives the same answer in every version.
    pick.to_le_bytes().iter().copied().chain(id.bytes()).fold(0xcbf29ce484222325, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

/// Leaves out jingles, whole mixes and anything that isn't music.
fn fits(v: &Value) -> bool {
    let seconds = v["RunTimeTicks"].as_u64().unwrap_or(0) / 10_000_000;
    v["Type"] == "Audio" && (seconds == 0 || (20..=900).contains(&seconds))
}

fn read_song(v: &Value) -> Option<Song> {
    let id = v["Id"].as_str().filter(|i| plain_id(i))?.to_string();
    let file = &v["MediaSources"][0];
    let kind = file["Container"].as_str().unwrap_or_default().split(',').next().unwrap_or_default().to_lowercase();
    let codec = file["MediaStreams"].as_array().and_then(|m| m.iter().find(|m| m["Type"] == "Audio")).and_then(|m| m["Codec"].as_str()).unwrap_or_default().to_lowercase();
    let known = ["mp3", "flac", "vorbis", "aac", "alac"].contains(&codec.as_str()) || codec.starts_with("pcm_");
    let holder = ["mp3", "flac", "ogg", "wav", "m4a", "mp4", "aac"].contains(&kind.as_str());
    let album_art = || v["AlbumPrimaryImageTag"].as_str().and(v["AlbumId"].as_str());
    let art = v["ImageTags"]["Primary"].as_str().map(|_| id.as_str()).or_else(album_art).filter(|i| plain_id(i));
    Some(Song {
        title: v["Name"].as_str().unwrap_or("Unknown song").into(),
        artist: v["Artists"][0].as_str().or(v["AlbumArtist"].as_str()).unwrap_or_default().into(),
        version: file["ETag"].as_str().unwrap_or_default().into(),
        original: (known && holder).then_some(kind),
        art: art.map(String::from),
        id,
    })
}

/// Fetches a whole song, and says what kind of file it is.
pub fn fetch(s: &Settings, song: &Song, stop: &dyn Fn() -> bool) -> Result<(Vec<u8>, String), Fail> {
    let t = token(s).map_err(Fail::Away)?;
    let (path, kind) = match &song.original {
        Some(k) => (format!("/Audio/{}/stream?static=true", song.id), k.clone()),
        // Not MP3: Jellyfin sends those before it knows how long they are, so they seem cut short.
        None => (format!("/Audio/{}/stream.flac?audioCodec=flac&deviceId={}", song.id, s.device), "flac".into()),
    };
    let b = get(s, &t, "GET", &path, None, 700_000_000, stop)?;
    Ok((b, kind))
}

pub fn cover(s: &Settings, song: &Song, stop: &dyn Fn() -> bool) -> Option<Vec<u8>> {
    let id = song.art.as_ref()?;
    get(s, &token(s).ok()?, "GET", &format!("/Items/{id}/Images/Primary?maxWidth=600&format=Jpg"), None, 10_000_000, stop).ok()
}

/// Locks the key to this Windows account, so a copied settings file is no use elsewhere.
#[cfg(windows)]
fn hide(plain: &[u8]) -> Result<Vec<u8>, String> {
    dpapi(plain, true).ok_or_else(|| "Windows could not lock away the key".into())
}

#[cfg(windows)]
fn show(hidden: &[u8]) -> Option<Vec<u8>> {
    dpapi(hidden, false)
}

#[cfg(windows)]
fn dpapi(data: &[u8], hide: bool) -> Option<Vec<u8>> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::*;
    let from = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut to = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if hide {
            CryptProtectData(&from, PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut to).ok()?;
        } else {
            CryptUnprotectData(&from, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut to).ok()?;
        }
        let out = std::slice::from_raw_parts(to.pbData, to.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(to.pbData as *mut _)));
        Some(out)
    }
}

// Only for development, where there is nothing to lock it with.
#[cfg(not(windows))]
fn hide(plain: &[u8]) -> Result<Vec<u8>, String> {
    Ok(plain.to_vec())
}

#[cfg(not(windows))]
fn show(hidden: &[u8]) -> Option<Vec<u8>> {
    Some(hidden.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_filled_in_and_kept_safe() {
        for (typed, want) in [
            ("192.168.1.20", "http://192.168.1.20:8096"),
            (" 192.168.1.20:9000/ ", "http://192.168.1.20:9000"),
            ("http://nas:8096/web/#/home.html", "http://nas:8096"),
            ("jellyfin.local", "http://jellyfin.local:8096"),
            ("HTTPS://Music.example.com/jellyfin/", "https://music.example.com/jellyfin"),
            ("music.example.com", "https://music.example.com"),
            ("100.100.1.2", "http://100.100.1.2:8096"),
        ] {
            assert_eq!(tidy(typed).as_deref(), Ok(want), "{typed}");
        }
        assert!(tidy("http://music.example.com").unwrap_err().contains("https"));
        assert!(tidy("http://8.8.8.8").is_err());
        for bad in ["", "ftp://nas", "nas:port", "a b", "user:pw@nas", "http://", "nas?x=1"] {
            assert!(tidy(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn songs_are_read_and_odd_kinds_converted() {
        let song = |container: &str, codec: &str| {
            read_song(&json!({ "Id": "ab12", "Name": "T", "Type": "Audio", "Artists": ["A", "B"], "AlbumId": "cd34", "AlbumPrimaryImageTag": "x", "ImageTags": {},
                "MediaSources": [{ "Container": container, "ETag": "e", "MediaStreams": [{ "Type": "EmbeddedImage", "Codec": "mjpeg" }, { "Type": "Audio", "Codec": codec }] }] }))
            .unwrap()
        };
        let s = song("mp3", "mp3");
        assert_eq!((s.title.as_str(), s.artist.as_str(), s.original.as_deref(), s.art.as_deref()), ("T", "A", Some("mp3"), Some("cd34")));
        assert_eq!(song("mov,mp4,m4a", "aac").original, None);
        assert_eq!(song("m4a", "alac").original.as_deref(), Some("m4a"));
        assert_eq!(song("ogg", "opus").original, None);
        assert_eq!(song("wma", "wmav2").original, None);
        assert!(read_song(&json!({ "Id": "../secret", "Name": "T" })).is_none());
        assert!(fits(&json!({ "Type": "Audio", "RunTimeTicks": 2_000_000_000u64 })) && !fits(&json!({ "Type": "Audio", "RunTimeTicks": 50_000_000_000u64 })));
        assert!(!fits(&json!({ "Type": "Movie" })));
    }

    #[test]
    fn the_same_pick_gives_the_same_songs() {
        let ids: Vec<String> = (0..1000).map(|i| format!("{i:032x}")).collect();
        let take = |pick| {
            let mut v = ids.clone();
            v.sort_by_key(|i| order(i, pick));
            v.truncate(SOME);
            v
        };
        assert_eq!(take(1), take(1));
        let shared = take(1).iter().filter(|i| take(2).contains(i)).count();
        assert!(shared < 80, "{shared} the same");
    }

    #[test]
    fn the_key_is_not_plain_text() {
        let s = Settings { key: STANDARD.encode(hide(b"abc123").unwrap()), ..Default::default() };
        assert_eq!(token(&s).as_deref(), Ok("abc123"));
        assert!(!serde_json::to_string(&s).unwrap().contains("abc123"));
        assert!(token(&Settings { key: "nonsense!".into(), ..Default::default() }).is_err());
    }
}
