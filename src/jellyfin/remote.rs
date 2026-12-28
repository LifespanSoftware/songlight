//! Works the person's Jellyfin players from here: a browser, a TV or a phone.
use super::{all, ask, get, plain_id, token, Fail, Settings};
use crate::{lock, Shared};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Something open that can play Jellyfin's music.
#[derive(Clone, PartialEq, Debug)]
pub struct Player {
    session: String,
    /// Stays the same when the player is closed and opened again.
    pub device: String,
    pub name: String,
    /// 0 to 1, if it can be changed from here.
    pub volume: Option<f32>,
    pub now: Option<Playing>,
    /// `None` when it can't be changed from here.
    pub shuffle: Option<bool>,
    pub repeat: Option<Repeat>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Repeat {
    Off,
    All,
    One,
}

impl Repeat {
    pub fn next(self) -> Repeat {
        [Repeat::All, Repeat::One, Repeat::Off][self as usize]
    }
    pub fn label(self) -> &'static str {
        ["Repeat", "Repeat all", "Repeat song"][self as usize]
    }
    fn id(self) -> &'static str {
        ["RepeatNone", "RepeatAll", "RepeatOne"][self as usize]
    }
}

/// When to play something from the library.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum When {
    Now,
    Next,
    /// After everything already waiting.
    Last,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Playing {
    id: String,
    pub title: String,
    pub artist: String,
    pub paused: bool,
    /// In seconds. Nothing when it isn't known, or it can't be moved.
    pub length: f32,
    at: f32,
    /// When it was at that place. Some players only say now and then.
    seen: Instant,
    pub art: Option<String>,
}

impl Playing {
    /// Seconds into the song now.
    pub fn at(&self, now: Instant) -> f32 {
        let since = if self.paused { 0.0 } else { now.saturating_duration_since(self.seen).as_secs_f32() };
        (self.at + since).min(self.length)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum What {
    Artist,
    Album,
    Playlist,
    Song,
}

impl What {
    pub fn label(self) -> &'static str {
        ["Artist", "Album", "Playlist", "Song"][self as usize]
    }
}

/// Something in the library to play.
#[derive(Clone, PartialEq, Debug)]
pub struct Found {
    pub what: What,
    pub id: String,
    pub name: String,
    pub artist: String,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Do {
    PlayPause,
    Next,
    Previous,
    Stop,
    /// In seconds.
    Seek(f32),
    /// 0 to 1.
    Volume(f32),
    Shuffle(bool),
    Repeat(Repeat),
    /// Plays something from the library.
    Play { id: String, when: When },
}

#[derive(Default)]
pub struct Remote {
    /// Those open now. `None` until Jellyfin has been asked.
    pub players: Option<Vec<Player>>,
    pub problem: String,
    pub cover: Option<(String, Arc<image::RgbaImage>)>,
    /// What was looked for last, and what turned up.
    pub found: Option<(String, Result<Vec<Found>, String>)>,
    find: Option<String>,
    asks: Vec<(String, Do)>,
    /// When the window last showed any of this. Nothing is asked for otherwise.
    watched: Option<Instant>,
}

impl Remote {
    /// The player to work: the one chosen, or one that is playing, or any.
    pub fn choose(&self, device: &str) -> Option<&Player> {
        let all = self.players.as_ref()?;
        let playing = || all.iter().find(|p| p.now.as_ref().is_some_and(|n| !n.paused));
        all.iter().find(|p| p.device == device).or_else(playing).or(all.first())
    }

    pub fn watch(&mut self) {
        self.watched = Some(Instant::now());
    }

    /// Sends something to a player, and shows it as done straight away.
    pub fn tell(&mut self, device: &str, what: Do) {
        let Some(p) = self.players.iter_mut().flatten().find(|p| p.device == device) else { return };
        let at = Instant::now();
        match (&what, &mut p.now) {
            (Do::PlayPause, Some(n)) => (n.at, n.seen, n.paused) = (n.at(at), at, !n.paused),
            (Do::Seek(to), Some(n)) => (n.at, n.seen) = (*to, at),
            (Do::Volume(v), _) => p.volume = Some(*v),
            (Do::Shuffle(on), _) => p.shuffle = Some(*on),
            (Do::Repeat(r), _) => p.repeat = Some(*r),
            _ => {}
        }
        self.asks.push((p.session.clone(), what));
    }

    /// Looks for music. With no words, that is playlists and albums.
    pub fn look(&mut self, words: &str) {
        self.find = Some(words.trim().to_string());
    }

    /// Everything here belongs to one server.
    pub fn forget(&mut self) {
        *self = Remote { watched: self.watched, ..Default::default() };
    }
}

pub fn run(shared: Arc<Shared>) {
    let mut asked: Option<Instant> = None;
    let mut last = String::new();
    // The problem showing is that the server can't be reached.
    let mut away = false;
    while !shared.stopping() {
        std::thread::sleep(Duration::from_millis(60));
        let s = lock(&shared.cfg).dj.jellyfin.clone();
        let who = format!("{}|{}", s.address, s.user_id);
        let (asks, find) = {
            let mut st = lock(&shared.jellyfin);
            if who != last {
                st.remote.forget();
                (last, asked) = (who, None);
            }
            let seen = st.remote.watched.is_some_and(|w| w.elapsed() < Duration::from_secs(2));
            if !s.connected() || !seen {
                continue;
            }
            (std::mem::take(&mut st.remote.asks), st.remote.find.take())
        };
        let Ok(t) = token(&s) else {
            lock(&shared.jellyfin).remote.problem = super::SIGNED_OUT.into();
            continue;
        };
        let stop = || shared.stopping();
        let did = !asks.is_empty();
        let mut failed = String::new();
        for (session, what) in asks {
            if let Err(e) = send(&s, &t, &session, &what, &stop) {
                failed = match e {
                    Fail::Away(e) => e,
                    Fail::Song(_) => "Jellyfin couldn't do that. The player may have closed, or your Jellyfin user may not be allowed to control it".into(),
                };
                break;
            }
        }
        if did {
            asked = None;
            lock(&shared.jellyfin).remote.problem = failed;
            // Players take a moment to say what changed.
            std::thread::sleep(Duration::from_millis(350));
        }
        if let Some(words) = find {
            let r = search(&s, &t, &words, &stop);
            lock(&shared.jellyfin).remote.found = Some((words, r));
        }
        if asked.is_some_and(|a| a.elapsed() < Duration::from_millis(1500)) {
            continue;
        }
        let r = ask(&s, &t, "GET", &format!("/Sessions?controllableByUserId={}", s.user_id), None, &stop);
        asked = Some(Instant::now());
        let art = {
            let mut st = lock(&shared.jellyfin);
            let rem = &mut st.remote;
            // Something was pressed while waiting, so this is already out of date.
            if !rem.asks.is_empty() {
                continue;
            }
            match r {
                Ok(v) => {
                    rem.players = Some(players(&v, rem.players.as_deref().unwrap_or_default(), Instant::now()));
                    // A problem with a button stays up until the next press.
                    if std::mem::take(&mut away) {
                        rem.problem.clear();
                    }
                }
                Err(e) => (rem.players, rem.problem, away) = (Some(vec![]), e, true),
            }
            let art = rem.choose(&s.player).and_then(|p| p.now.as_ref()).and_then(|n| n.art.clone());
            if art.is_none() {
                rem.cover = None;
            }
            art.filter(|a| rem.cover.as_ref().is_none_or(|c| c.0 != *a))
        };
        if let Some(id) = art {
            let b = get(&s, &t, "GET", &format!("/Items/{id}/Images/Primary?maxWidth=300&format=Jpg"), None, 10_000_000, &stop);
            let pic = b.ok().and_then(|b| image::load_from_memory(&b).ok()).map(|p| Arc::new(p.into_rgba8()));
            // A blank stands in for one that can't be read, so it isn't fetched again.
            let pic = pic.unwrap_or_else(|| Arc::new(image::RgbaImage::from_pixel(1, 1, image::Rgba([43, 43, 50, 255]))));
            lock(&shared.jellyfin).remote.cover = Some((id, pic));
        }
    }
}

fn send(s: &Settings, t: &str, session: &str, what: &Do, stop: &dyn Fn() -> bool) -> Result<(), Fail> {
    let (path, body) = request(what);
    get(s, t, "POST", &format!("/Sessions/{session}/{path}"), body, 100_000, stop).map(|_| ())
}

fn request(what: &Do) -> (String, Option<Value>) {
    match what {
        Do::PlayPause => ("Playing/PlayPause".into(), None),
        Do::Next => ("Playing/NextTrack".into(), None),
        Do::Previous => ("Playing/PreviousTrack".into(), None),
        Do::Stop => ("Playing/Stop".into(), None),
        // Jellyfin counts in ten-millionths of a second.
        Do::Seek(at) => (format!("Playing/Seek?seekPositionTicks={}", (at.max(0.0) as f64 * 1e7) as u64), None),
        Do::Volume(v) => ("Command".into(), Some(json!({ "Name": "SetVolume", "Arguments": { "Volume": format!("{:.0}", v.clamp(0.0, 1.0) * 100.0) } }))),
        Do::Shuffle(on) => ("Command".into(), Some(json!({ "Name": "SetShuffleQueue", "Arguments": { "ShuffleMode": if *on { "Shuffle" } else { "Sorted" } } }))),
        Do::Repeat(r) => ("Command".into(), Some(json!({ "Name": "SetRepeatMode", "Arguments": { "RepeatMode": r.id() } }))),
        Do::Play { id, when } => (format!("Playing?playCommand={}&itemIds={id}", ["PlayNow", "PlayNext", "PlayLast"][*when as usize]), None),
    }
}

/// Reads Jellyfin's list. `old` helps to tell how far songs have got.
fn players(v: &Value, old: &[Player], now: Instant) -> Vec<Player> {
    let mut out: Vec<Player> = vec![];
    for s in v.as_array().into_iter().flatten() {
        let has = |list: &str, what: &str| s[list].as_array().is_some_and(|l| l.iter().any(|x| x == what));
        let Some(session) = s["Id"].as_str().filter(|i| plain_id(i)) else { continue };
        if s["SupportsRemoteControl"] != true || !(has("PlayableMediaTypes", "Audio") || s["NowPlayingItem"].is_object()) {
            continue;
        }
        let device = s["DeviceId"].as_str().unwrap_or(session).to_string();
        let was = old.iter().find(|p| p.device == device).and_then(|p| p.now.as_ref());
        let (at, app) = (s["DeviceName"].as_str().unwrap_or("Unknown"), s["Client"].as_str().unwrap_or("Jellyfin"));
        let name = if at == app { at.to_string() } else { format!("{app} on {at}") };
        let volume = s["PlayState"]["VolumeLevel"].as_f64().filter(|_| has("SupportedCommands", "SetVolume")).map(|v| (v / 100.0).clamp(0.0, 1.0) as f32);
        let shuffle = has("SupportedCommands", "SetShuffleQueue").then(|| s["PlayState"]["PlaybackOrder"] == "Shuffle");
        let repeat = [Repeat::All, Repeat::One].into_iter().find(|r| s["PlayState"]["RepeatMode"] == r.id()).unwrap_or(Repeat::Off);
        let repeat = has("SupportedCommands", "SetRepeatMode").then_some(repeat);
        out.push(Player { session: session.into(), device, name, volume, now: playing(s, was, now), shuffle, repeat });
    }
    // Keeps the buttons in the same places.
    out.sort_by(|a, b| (&a.name, &a.device).cmp(&(&b.name, &b.device)));
    out
}

fn playing(s: &Value, was: Option<&Playing>, now: Instant) -> Option<Playing> {
    let (i, state) = (&s["NowPlayingItem"], &s["PlayState"]);
    let seconds = |v: &Value| v.as_u64().unwrap_or(0) as f32 / 1e7;
    let id = i["Id"].as_str()?.to_string();
    let artist = i["Artists"].as_array().map(|a| a.iter().filter_map(|a| a.as_str()).collect::<Vec<_>>().join(", ")).filter(|a| !a.is_empty());
    let artist = artist.or(i["AlbumArtist"].as_str().map(String::from)).or(i["SeriesName"].as_str().map(String::from)).unwrap_or_default();
    let art = i["ImageTags"]["Primary"].as_str().map(|_| id.as_str()).or_else(|| i["AlbumPrimaryImageTag"].as_str().and(i["AlbumId"].as_str()));
    let mut p = Playing {
        title: i["Name"].as_str().unwrap_or("Unknown").into(),
        artist,
        paused: state["IsPaused"] == true,
        length: if state["CanSeek"] == true { seconds(&i["RunTimeTicks"]) } else { 0.0 },
        at: seconds(&state["PositionTicks"]),
        seen: now,
        art: art.filter(|a| plain_id(a)).map(String::from),
        id,
    };
    // Saying the same place again means nothing new was heard, not that it has stopped.
    if let Some(w) = was.filter(|w| w.id == p.id && !w.paused && !p.paused && w.at == p.at) {
        p.seen = w.seen;
    }
    Some(p)
}

fn search(s: &Settings, t: &str, words: &str, stop: &dyn Fn() -> bool) -> Result<Vec<Found>, String> {
    let kinds = if words.is_empty() { "Playlist,MusicAlbum" } else { "MusicArtist,MusicAlbum,Playlist,Audio" };
    let look = if words.is_empty() { String::new() } else { format!("&searchTerm={}", crate::spotify::escape(words)) };
    let most = if words.is_empty() { 1000 } else { 100 };
    let v = all(s, t, &format!("/Items?includeItemTypes={kinds}&recursive=true&sortBy=SortName{look}"), most, stop)?;
    let mut out: Vec<Found> = v.iter().filter_map(found).collect();
    out.sort_by_key(|f| f.what);
    Ok(out)
}

fn found(v: &Value) -> Option<Found> {
    let what = match v["Type"].as_str()? {
        "Audio" => What::Song,
        "MusicAlbum" => What::Album,
        "MusicArtist" => What::Artist,
        "Playlist" if v["MediaType"] != "Video" => What::Playlist,
        _ => return None,
    };
    let artist = v["Artists"][0].as_str().or(v["AlbumArtist"].as_str()).unwrap_or_default().to_string();
    Some(Found { what, id: v["Id"].as_str().filter(|i| plain_id(i))?.into(), name: v["Name"].as_str()?.into(), artist })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(at: u64, paused: bool) -> Value {
        json!([
            { "Id": "ab12", "DeviceId": "tv", "DeviceName": "Lounge", "Client": "Jellyfin TV", "SupportsRemoteControl": true, "PlayableMediaTypes": ["Audio", "Video"],
              "SupportedCommands": ["SetVolume", "SetRepeatMode"], "PlayState": { "RepeatMode": "RepeatOne", "PositionTicks": at, "IsPaused": paused, "VolumeLevel": 40, "CanSeek": true },
              "NowPlayingItem": { "Id": "50f9", "Name": "T", "Artists": ["A", "B"], "RunTimeTicks": 600_000_000, "ImageTags": {}, "AlbumId": "cd34", "AlbumPrimaryImageTag": "x" } },
            { "Id": "cd34", "DeviceId": "pc", "DeviceName": "Chrome", "Client": "Jellyfin Web", "SupportsRemoteControl": true, "PlayableMediaTypes": ["Audio"], "SupportedCommands": [], "PlayState": {} },
            { "Id": "ef56", "DeviceId": "x", "DeviceName": "SongLight", "Client": "SongLight", "SupportsRemoteControl": false, "PlayableMediaTypes": [] },
            { "Id": "../bad", "DeviceId": "y", "SupportsRemoteControl": true, "PlayableMediaTypes": ["Audio"] }
        ])
    }

    #[test]
    fn players_are_read_and_songs_keep_moving_between_answers() {
        let t = Instant::now();
        let after = |s: f32| t + Duration::from_secs_f32(s);
        let a = players(&session(100_000_000, false), &[], t);
        assert_eq!(a.iter().map(|p| &*p.name).collect::<Vec<_>>(), ["Jellyfin TV on Lounge", "Jellyfin Web on Chrome"]);
        assert_eq!((a[0].repeat, a[0].shuffle, a[1].repeat), (Some(Repeat::One), None, None));
        let n = a[0].now.as_ref().unwrap();
        assert_eq!((&*n.artist, n.length, n.art.as_deref(), a[0].volume, a[1].volume), ("A, B", 60.0, Some("cd34"), Some(0.4), None));
        assert!((n.at(after(2.0)) - 12.0).abs() < 0.01 && n.at(after(900.0)) == 60.0);
        // The same place again is old news. A new one, or a pause, is not.
        let at = |v: Value| players(&v, &a, after(5.0))[0].now.as_ref().unwrap().at(after(6.0));
        assert!((at(session(100_000_000, false)) - 16.0).abs() < 0.01);
        assert!((at(session(300_000_000, false)) - 31.0).abs() < 0.01);
        assert!((at(session(100_000_000, true)) - 10.0).abs() < 0.01);
    }

    #[test]
    fn buttons_work_the_right_player_and_show_at_once() {
        let mut r = Remote { players: Some(players(&session(0, false), &[], Instant::now())), ..Default::default() };
        assert_eq!(r.choose("pc").unwrap().device, "pc");
        assert_eq!(r.choose("gone").unwrap().device, "tv", "the one playing stands in");
        r.tell("tv", Do::PlayPause);
        r.tell("tv", Do::Volume(0.7));
        r.tell("gone", Do::Stop);
        let p = r.choose("tv").unwrap();
        assert!(p.now.as_ref().unwrap().paused && p.volume == Some(0.7));
        assert_eq!(r.asks, [("ab12".to_string(), Do::PlayPause), ("ab12".to_string(), Do::Volume(0.7))]);
        assert_eq!(request(&Do::Seek(1.5)).0, "Playing/Seek?seekPositionTicks=15000000");
        assert_eq!(request(&Do::Repeat(Repeat::Off.next())).1.unwrap()["Arguments"]["RepeatMode"], "RepeatAll");
        assert_eq!(request(&Do::Volume(0.7)).1.unwrap()["Arguments"]["Volume"], "70");
        assert_eq!(request(&Do::Play { id: "ab".into(), when: When::Last }).0, "Playing?playCommand=PlayLast&itemIds=ab");
    }

    #[test]
    fn only_music_is_found() {
        assert!(found(&json!({ "Type": "Movie", "Id": "ab", "Name": "F" })).is_none());
        assert!(found(&json!({ "Type": "Playlist", "MediaType": "Video", "Id": "ab", "Name": "F" })).is_none());
        assert!(found(&json!({ "Type": "Audio", "Id": "a/b", "Name": "F" })).is_none());
        let f = found(&json!({ "Type": "MusicAlbum", "Id": "ab", "Name": "Al", "AlbumArtist": "Ar" })).unwrap();
        assert_eq!((f.what, &*f.name, &*f.artist), (What::Album, "Al", "Ar"));
    }
}
