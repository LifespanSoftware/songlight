//! Mixes the person's own music files into one long set, with the lights in step.
pub mod analyse;
pub mod decode;
pub mod mix;
pub mod out;
pub mod plan;
pub mod tag;

use crate::audio::AudioState;
use crate::jellyfin::{self, Fail};
use crate::music::{self, MusicState, Track};
use crate::shows::chance;
use crate::{lock, palette, Shared};
use analyse::Facts;
use mix::{Deck, Heard, Mixer};
use plan::Style;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub from: From,
    /// Where the music is. Empty until someone chooses.
    pub folder: String,
    pub style: Style,
    /// 0 to 1.
    pub volume: f32,
    pub spotify: crate::spotify::Settings,
    pub jellyfin: jellyfin::Settings,
    pub tag: tag::Settings,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { from: From::Folder, folder: String::new(), style: Style::default(), volume: 0.8, spotify: Default::default(), jellyfin: Default::default(), tag: Default::default() }
    }
}

/// Where the music comes from.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum From {
    #[default]
    Folder,
    Jellyfin,
}

impl Settings {
    /// Names what was chosen, and changes when the list of songs would. Empty until something is.
    pub fn source(&self) -> String {
        match self.from {
            From::Folder if self.folder.is_empty() => String::new(),
            From::Folder => format!("folder|{}", self.folder),
            From::Jellyfin => self.jellyfin.source(),
        }
    }
}

/// Where one song is.
#[derive(Clone)]
pub enum Place {
    File(PathBuf),
    Jellyfin(jellyfin::Song),
}

impl Place {
    /// Names the song, wherever it is in the list.
    pub fn key(&self) -> String {
        match self {
            Place::File(p) => p.to_string_lossy().into(),
            Place::Jellyfin(s) => s.id.clone(),
        }
    }
}

/// One song.
#[derive(Clone)]
pub struct Entry {
    pub place: Place,
    pub title: String,
    pub artist: String,
    pub state: Listened,
    /// Taken out while the mix was on. It keeps its place, because others are known by theirs.
    pub gone: bool,
}

#[derive(Clone)]
pub enum Listened {
    NotYet,
    Ready(Arc<Facts>),
    /// Why it can't be used.
    No(String),
}

impl Entry {
    pub fn facts(&self) -> Option<&Arc<Facts>> {
        if let Listened::Ready(f) = &self.state { Some(f) } else { None }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Ask {
    Start,
    /// Pauses, or carries on.
    Pause,
    Skip,
    Stop,
    /// Look in the folder again.
    Look,
    /// Play the tag with this id now, or stop it if it's playing. The first if there's no id.
    Say(Option<String>),
    /// Play the song with this key next.
    Next(String),
}

/// Everything the window shows.
#[derive(Default)]
pub struct Dj {
    pub songs: Vec<Entry>,
    /// Goes up with every folder, so late answers about the last one are dropped.
    folder: u64,
    pub asks: Vec<Ask>,
    /// Someone pressed Start and has not pressed Stop.
    pub on: bool,
    pub paused: bool,
    pub problem: String,
    /// Waiting for the list of songs.
    pub finding: bool,
    /// The server can't be reached just now.
    pub away: String,
    /// Songs played, oldest first.
    pub played: Vec<usize>,
    pub next: Option<usize>,
    /// Keys of songs someone asked for, soonest first.
    pub wanted: Vec<String>,
    /// The next song is one of those.
    next_wanted: bool,
    /// The soonest of `wanted` should go before even that.
    sooner: bool,
    pub blending: Option<f32>,
    pub now: Option<usize>,
    /// The tag that is playing.
    pub saying: Option<String>,
    /// A folder just chosen in Windows' own window.
    pub picked: Option<String>,
    until: Option<f64>,
    tracks: BTreeMap<usize, Track>,
    lights: Lights,
}

/// What the DJ is doing, in words.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct View {
    /// Some music has been chosen.
    pub chosen: bool,
    pub on: bool,
    pub paused: bool,
    pub playing: bool,
    pub can_start: bool,
    /// Spotify is playing, so nothing else may.
    pub blocked: bool,
    pub about: String,
    pub warn: bool,
    /// Title and artist of the next song.
    pub next: Option<(String, String)>,
    pub doing: String,
    /// The tags can be played now.
    pub can_say: bool,
    /// Every tag that is ready, by id, name and colour, and the one playing.
    pub tags: Vec<(String, String, crate::model::Rgb)>,
    pub saying: Option<String>,
}

impl Dj {
    pub fn view(&self, cfg: &Settings, spotify: bool, tags: Vec<(String, String, crate::model::Rgb)>) -> View {
        let ((heard, all), ready) = (self.progress(), self.ready());
        let (about, warn) = if cfg.source().is_empty() {
            ("Choose your music on the PC first, on SongLight's DJ page".into(), false)
        } else if !self.problem.is_empty() {
            (self.problem.clone(), true)
        } else if spotify {
            (if self.on { "Spotify is playing at the same time. Pause it there" } else { "Pause Spotify first" }.into(), true)
        } else if !self.away.is_empty() {
            (format!("{}. Trying again", self.away), true)
        } else if self.finding {
            ("Getting the list of songs".into(), false)
        } else if all == 0 {
            (if cfg.from == From::Folder { "No music files were found in that folder" } else { "There are no songs in that" }.into(), true)
        } else if heard < all {
            let start = if ready >= 2 && !self.on { ". You can start now, and more songs join as they're ready" } else { "" };
            (format!("Listening to your songs: {heard} of {all} done{start}"), false)
        } else if ready < 2 && self.on {
            ("Add more songs to keep the mix going".into(), false)
        } else if ready < 2 {
            ("At least two songs are needed".into(), true)
        } else {
            (format!("{ready} songs ready"), false)
        };
        let doing = match (self.on, self.now, self.blending) {
            (false, None, _) => String::new(),
            (true, None, _) => "Getting the first song ready".into(),
            (false, ..) => "Fading out".into(),
            _ if self.paused => "Paused".into(),
            (_, _, Some(p)) => format!("Blending, {:.0}%", p * 100.0),
            _ => self.until_blend().map_or(String::new(), |s| format!("Next blend in {}:{:02}", s / 60, s % 60)),
        };
        View {
            chosen: !cfg.source().is_empty(),
            on: self.on,
            paused: self.paused,
            playing: self.now.is_some(),
            blocked: spotify,
            can_start: !self.on && ready >= 2 && !spotify,
            about,
            warn,
            next: self.next.filter(|n| Some(*n) != self.now).and_then(|i| self.songs.get(i)).map(|s| (s.title.clone(), s.artist.clone())),
            doing,
            can_say: !tags.is_empty() && (self.on || !spotify),
            tags,
            saying: self.saying.clone(),
        }
    }

    /// How many songs have been listened to, and how many there are.
    pub fn progress(&self) -> (usize, usize) {
        let here = || self.songs.iter().filter(|s| !s.gone);
        (here().filter(|s| !matches!(s.state, Listened::NotYet)).count(), here().count())
    }
    pub fn ready(&self) -> usize {
        self.songs.iter().filter(|s| !s.gone && s.facts().is_some()).count()
    }
    fn place_of(&self, key: &str) -> Option<usize> {
        self.songs.iter().position(|s| !s.gone && s.place.key() == key)
    }

    /// Changes the list without losing anyone's place in it.
    fn change(&mut self, songs: Vec<Entry>) {
        let mut new: BTreeMap<String, usize> = songs.iter().enumerate().map(|(i, s)| (s.place.key(), i)).collect();
        for s in &mut self.songs {
            s.gone = new.remove(&s.place.key()).is_none();
        }
        let fresh: std::collections::BTreeSet<usize> = new.into_values().collect();
        self.songs.extend(songs.into_iter().enumerate().filter(|(i, _)| fresh.contains(i)).map(|(_, s)| s));
    }

    /// Seconds before the next blend starts.
    pub fn until_blend(&self) -> Option<u32> {
        self.until.map(|s| s as u32)
    }

    /// The song and beat for the lights, straight from the mix.
    pub fn follow(&mut self, mut music: MusicState, audio: AudioState) -> (MusicState, AudioState) {
        let heard = self.lights.heard.filter(|_| self.now.is_some());
        let Some((h, track)) = heard.and_then(|h| Some((h, self.tracks.get(&h.id)?.clone()))) else { return (music, audio) };
        let Some(facts) = self.songs.get(h.id).and_then(|s| s.facts()).cloned() else { return (music, audio) };
        music.track = Some(Track { playing: !self.paused, ..track });
        music.problem.clear();
        // Counters only ever go up, or the lights would see a beat or drop that isn't there.
        let a = &mut self.lights.audio;
        (a.beats, a.drops) = (a.beats.max(audio.beats), a.drops.max(audio.drops));
        (music, self.lights.at(Instant::now(), h, &facts))
    }
}

/// Turns the place in the song into what the lights need.
#[derive(Default)]
struct Lights {
    heard: Option<Heard>,
    audio: AudioState,
    /// Song and beat last seen.
    last: (usize, i64),
    beat_at: Option<Instant>,
}

/// Beats of build-up before a drop.
const BUILD: f64 = 16.0;

impl Lights {
    fn at(&mut self, when: Instant, h: Heard, f: &Facts) -> AudioState {
        // The sound for `h` may not have reached the speakers yet.
        let ahead = if when >= h.at { (when - h.at).as_secs_f64().min(1.0) } else { -(h.at - when).as_secs_f64() };
        let beat = h.beat + ahead * h.beats_per_second;
        let whole = beat.floor() as i64;
        let a = &mut self.audio;
        if self.last != (h.id, whole) {
            let forward = self.last.0 != h.id || whole > self.last.1;
            let (level, bass) = f.levels.get(whole.max(0) as usize).copied().unwrap_or_default();
            // Lights never flash more than three times a second.
            let rested = self.beat_at.is_none_or(|t| when.saturating_duration_since(t) >= Duration::from_secs_f32(crate::audio::MIN_GAP + 0.01));
            if forward && rested && level > 12 {
                a.beats += 1;
                self.beat_at = Some(when);
                if f.drops.contains(&(whole.max(0) as u32)) {
                    a.drops += 1;
                }
            }
            if forward {
                self.last = (h.id, whole);
            }
            // Bass is most of what makes a part feel busy.
            let near = whole.max(0) as usize;
            let part = &f.levels[near.min(f.levels.len())..(near + 8).min(f.levels.len())];
            let loud = part.iter().map(|l| l.0 as f32 / 200.0).sum::<f32>() / part.len().max(1) as f32;
            let want = if bass || part.iter().filter(|l| l.1).count() > 4 { 0.45 + 0.45 * loud.min(1.1) } else { 0.32 * loud };
            a.energy += (want.clamp(0.0, 1.0) - a.energy) * 0.3;
            a.level = level as f32 / 255.0;
        }
        let build = f.drops.iter().map(|d| *d as f64 - beat).find(|d| (0.0..=BUILD).contains(d)).map_or(0.0, |d| 1.0 - d / BUILD);
        let loud = f.levels.get(whole.max(0) as usize).map_or(0.0, |l| l.0 as f32 / 200.0);
        AudioState {
            working: true,
            problem: String::new(),
            level: (loud * (0.55 + 0.45 * (-(beat.fract() as f32) * 4.0).exp())).clamp(0.0, 1.0),
            bpm: Some(h.beats_per_second as f32 * 60.0),
            build: build as f32,
            ..a.clone()
        }
    }
}

/// Music files in a folder and the folders inside it.
fn find_music(folder: &Path) -> Vec<PathBuf> {
    const MOST: usize = 5000;
    let mut found = vec![];
    let mut folders = vec![(folder.to_path_buf(), 0)];
    while let Some((dir, deep)) = folders.pop() {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = e.path();
            // Links are left alone, because they can go round in circles.
            match e.file_type() {
                Ok(t) if t.is_dir() && deep < 8 => folders.push((path, deep + 1)),
                Ok(t) if t.is_file() => {
                    let kind = path.extension().and_then(|x| x.to_str()).unwrap_or_default().to_lowercase();
                    if decode::KINDS.contains(&kind.as_str()) && !e.file_name().to_string_lossy().starts_with('.') {
                        found.push(path);
                    }
                }
                _ => {}
            }
            if found.len() >= MOST {
                break;
            }
        }
    }
    found.sort();
    found.truncate(MOST);
    found
}

/// What was learnt about each file, kept so it is only listened to once.
#[derive(Default, Serialize, Deserialize)]
struct Memory {
    /// Goes up when the way of listening changes.
    version: u32,
    songs: BTreeMap<String, (String, String, Facts)>,
}

const VERSION: u32 = 1;

impl Memory {
    fn path() -> PathBuf {
        crate::model::Config::path().with_file_name("songs.json")
    }
    fn load(path: &Path) -> Memory {
        let m: Option<Memory> = std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok());
        m.filter(|m| m.version == VERSION).unwrap_or(Memory { version: VERSION, ..Default::default() })
    }
    fn save(&self, path: &Path) {
        let part = path.with_extension("part");
        let _ = path.parent().map(std::fs::create_dir_all);
        if let Ok(text) = serde_json::to_vec(self) {
            let _ = std::fs::write(&part, text).and_then(|_| std::fs::rename(&part, path));
        }
    }
    /// Changes when the file does.
    fn key(place: &Place) -> String {
        let path = match place {
            Place::File(p) => p,
            Place::Jellyfin(s) => return format!("jellyfin|{}|{}", s.id, s.version),
        };
        let m = std::fs::metadata(path).ok();
        let time = m.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        format!("{}|{}|{time}", path.display(), m.map_or(0, |m| m.len()))
    }
}

/// Reads a song without letting an odd one take the app down.
fn read(shared: &Shared, place: &Place, stop: &dyn Fn() -> bool) -> Result<(decode::Song, decode::Tags), Fail> {
    let safely = |f: &mut dyn FnMut() -> Result<(decode::Song, decode::Tags), String>| {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
        r.unwrap_or_else(|_| Err("could not be read".into())).map_err(Fail::Song)
    };
    match place {
        Place::File(path) => safely(&mut || decode::read(path, stop)),
        Place::Jellyfin(s) => {
            let server = lock(&shared.cfg).dj.jellyfin.clone();
            let (bytes, kind) = jellyfin::fetch(&server, s, stop)?;
            let mut bytes = Some(bytes);
            let (song, mut tags) = safely(&mut || decode::read_from(Box::new(std::io::Cursor::new(bytes.take().unwrap_or_default())), &kind, stop))?;
            // The server knows best, and its songs may have no tags.
            (tags.title, tags.artist) = (s.title.clone(), s.artist.clone());
            Ok((song, tags))
        }
    }
}

/// Makes the list of songs for whatever was chosen.
fn find(cfg: &Settings, stop: &dyn Fn() -> bool) -> Result<Vec<Entry>, String> {
    if cfg.source().is_empty() {
        return Ok(vec![]);
    }
    let new = |title: String, artist: String, place| Entry { place, title, artist, state: Listened::NotYet, gone: false };
    Ok(match cfg.from {
        From::Folder => {
            let name = |p: &Path| p.file_stem().unwrap_or_default().to_string_lossy().into();
            find_music(Path::new(&cfg.folder)).into_iter().map(|p| new(name(&p), String::new(), Place::File(p))).collect()
        }
        From::Jellyfin => jellyfin::songs(&cfg.jellyfin, stop)?.into_iter().map(|s| new(s.title.clone(), s.artist.clone(), Place::Jellyfin(s))).collect(),
    })
}

/// Listens to every new song in the folder, one at a time.
pub fn listen(shared: Arc<Shared>) {
    listen_with(shared, &Memory::path())
}

fn listen_with(shared: Arc<Shared>, kept: &Path) {
    let mut memory = Memory::load(kept);
    let mut unsaved = 0;
    while !shared.stopping() {
        let job = {
            let d = lock(&shared.dj);
            let new = |i: &usize| !d.songs[*i].gone && matches!(d.songs[*i].state, Listened::NotYet);
            // Songs someone is waiting for go first.
            let wanted = d.wanted.iter().filter_map(|k| d.place_of(k)).find(new);
            wanted.or_else(|| (0..d.songs.len()).find(new)).map(|i| (d.folder, i, d.songs[i].place.clone()))
        };
        let Some((folder, i, place)) = job else {
            if unsaved > 0 {
                memory.save(kept);
                unsaved = 0;
            }
            std::thread::sleep(Duration::from_millis(200));
            continue;
        };
        let key = Memory::key(&place);
        let mut learnt = None;
        let answer = if let Some((title, artist, facts)) = memory.songs.get(&key).cloned() {
            (Some((title, artist)), Listened::Ready(Arc::new(facts)))
        } else {
            let stop = || shared.stopping() || lock(&shared.dj).folder != folder;
            let r = read(&shared, &place, &stop).and_then(|(song, tags)| {
                let f = std::panic::catch_unwind(|| analyse::analyse(&song)).unwrap_or_else(|_| Err("could not be understood".into())).map_err(Fail::Song)?;
                Ok((tags, f))
            });
            match r {
                Ok((t, f)) => {
                    learnt = Some((key, (t.title.clone(), t.artist.clone(), f.clone())));
                    (Some((t.title, t.artist)), Listened::Ready(Arc::new(f)))
                }
                Err(Fail::Song(e)) => (None, Listened::No(e)),
                Err(Fail::Away(e)) => {
                    // The songs are fine, so wait for the server and carry on.
                    if !stop() {
                        lock(&shared.dj).away = e;
                    }
                    let t = Instant::now();
                    while !stop() && t.elapsed() < Duration::from_secs(10) {
                        std::thread::sleep(Duration::from_millis(100));
                    }
                    continue;
                }
            }
        };
        let mut d = lock(&shared.dj);
        if d.folder == folder && !shared.stopping() {
            if learnt.is_some() {
                d.away.clear();
            }
            let s = &mut d.songs[i];
            s.state = answer.1;
            if let (Some(names), Place::File(_)) = (answer.0, &s.place) {
                (s.title, s.artist) = names;
            }
        }
        drop(d);
        if let Some((k, v)) = learnt {
            memory.songs.insert(k, v);
            unsaved += 1;
            if unsaved >= 20 {
                memory.save(kept);
                unsaved = 0;
            }
        }
    }
    if unsaved > 0 {
        memory.save(kept);
    }
}

/// Runs the set: chooses songs, gets them ready and keeps the speakers going.
pub fn run(shared: Arc<Shared>) {
    let mixer = Arc::new(Mutex::new(Mixer::default()));
    let mut speakers: Option<out::Speakers> = None;
    let mut retry: Option<Instant> = None;
    let mut source: Option<String> = None;
    let mut wait: Option<Instant> = None;
    let mut began = Instant::now();
    let (mut seed, mut skip) = (0u64, false);
    let mut bad = 0;
    let mut others = tag::Changes::default();
    // A new list on its way, and when to try again if it doesn't come.
    let mut coming: Option<std::sync::mpsc::Receiver<Result<Vec<Entry>, String>>> = None;
    let mut again: Option<Instant> = None;
    while !shared.stopping() {
        std::thread::sleep(Duration::from_millis(20));
        // In this order, because the window changes the songs before it asks for one of them.
        let asks = std::mem::take(&mut lock(&shared.dj).asks);
        let cfg = lock(&shared.cfg).dj.clone();
        let changed = source.as_ref() != Some(&cfg.source()) || again.is_some_and(|t| t.elapsed() > Duration::from_secs(5));
        if changed && lock(&shared.dj).on && !asks.contains(&Ask::Look) {
            // Keep playing while the new list is fetched.
            let (to, from) = std::sync::mpsc::channel();
            let (shared, cfg) = (shared.clone(), cfg.clone());
            (source, coming, again) = (Some(cfg.source()), Some(from), None);
            std::thread::spawn(move || {
                let stop = || shared.stopping() || lock(&shared.cfg).dj.source() != cfg.source();
                let _ = to.send(find(&cfg, &stop));
            });
        } else if changed || asks.contains(&Ask::Look) {
            (coming, again) = (None, None);
            // Start afresh, because nothing is playing or someone asked to.
            *lock(&mixer) = Mixer::default();
            let fresh = |d: &Dj, songs, finding| Dj { songs, finding, folder: d.folder + 1, wanted: vec![], lights: Lights { audio: d.lights.audio.clone(), ..Default::default() }, ..Default::default() };
            {
                let mut d = lock(&shared.dj);
                *d = fresh(&d, vec![], true);
            }
            let changed = || shared.stopping() || lock(&shared.cfg).dj.source() != cfg.source();
            let found = find(&cfg, &changed);
            let mut d = lock(&shared.dj);
            // Anything pressed since still counts, now that the songs are here.
            let since = std::mem::take(&mut d.asks);
            *d = fresh(&d, vec![], false);
            d.asks = asks.into_iter().chain(since).filter(|a| *a != Ask::Look).collect();
            match found {
                Ok(songs) => d.songs = songs,
                Err(e) => d.problem = e,
            }
            source = Some(cfg.source());
            speakers = None;
            continue;
        }
        if let Some(found) = coming.as_ref().and_then(|c| c.try_recv().ok()) {
            coming = None;
            let mut d = lock(&shared.dj);
            match found {
                Ok(songs) => {
                    d.change(songs);
                    d.away.clear();
                }
                Err(e) => {
                    d.away = e;
                    again = Some(Instant::now());
                }
            }
        }
        for ask in asks {
            let mut d = lock(&shared.dj);
            match ask {
                Ask::Start if !d.on => {
                    (d.on, d.played, d.next, d.next_wanted) = (true, vec![], None, false);
                    d.paused = false;
                    d.problem.clear();
                    *lock(&mixer) = Mixer::default();
                    seed = UNIX_EPOCH.elapsed().map_or(1, |t| t.as_nanos() as u64);
                    (began, skip, bad, retry) = (Instant::now(), false, 0, None);
                }
                Ask::Pause if d.on => {
                    d.paused = !d.paused;
                    lock(&mixer).paused = d.paused;
                }
                Ask::Stop => {
                    (d.on, d.paused) = (false, false);
                    d.wanted.clear();
                    lock(&mixer).stop();
                }
                Ask::Skip => {
                    skip = true;
                    d.paused = false;
                    lock(&mixer).paused = false;
                }
                Ask::Next(key) => {
                    d.wanted.retain(|k| *k != key);
                    d.wanted.insert(0, key);
                    d.sooner = true;
                }
                Ask::Say(which) => {
                    drop(d);
                    let tag = lock(&shared.tag).sounds.iter().find(|s| which.as_ref().is_none_or(|w| *w == s.id)).cloned();
                    if let Some(tag) = tag.filter(|_| shared.dj_view(&cfg).can_say) {
                        lock(&mixer).say(tag);
                    }
                }
                _ => {}
            }
        }

        let on = lock(&shared.dj).on;
        let tags: Vec<_> = lock(&shared.tag).sounds.iter().filter(|s| cfg.tag.on && s.recorded == cfg.tag.recorded).cloned().collect();
        let (busy, saying) = {
            let mut m = lock(&mixer);
            (m.tags, m.every) = (tags, cfg.tag.every);
            lock(&shared.dj).saying = m.saying().map(String::from);
            (m.playing().is_some(), m.is_saying())
        };
        // Songs changing in another player on this PC count too.
        let song = lock(&shared.music).track.as_ref().filter(|t| t.playing && !on && !busy).map(|t| t.key());
        if others.due(song, cfg.tag.every, Instant::now()) && shared.dj_view(&cfg).can_say {
            lock(&mixer).say_next();
        }
        if !on && !busy && !saying {
            speakers = None;
        } else if speakers.as_ref().is_none_or(|s| s.lost()) && retry.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
            speakers = None;
            retry = Some(Instant::now());
            match out::open(&mixer) {
                Ok(s) => {
                    speakers = Some(s);
                    lock(&shared.dj).problem.clear();
                }
                Err(e) => {
                    lock(&shared.dj).problem = e;
                    lock(&mixer).unsay();
                }
            }
        }

        // Keep the window and lights up to date.
        let owed = {
            let mut d = lock(&shared.dj);
            if coming.is_none() && again.is_none() {
                // Forget any that can't be played, or that is playing now.
                let ok = |k: &String| d.place_of(k).is_some_and(|i| Some(i) != d.now && !matches!(d.songs[i].state, Listened::No(_)));
                let keep: Vec<String> = d.wanted.iter().filter(|k| ok(k)).cloned().collect();
                d.wanted = keep;
            }
            // One that is waiting in the mix already needs no more doing.
            if let Some(n) = d.next.filter(|_| lock(&mixer).has_next()) {
                let key = d.songs[n].place.key();
                if d.wanted.first() == Some(&key) {
                    d.wanted.remove(0);
                    (d.next_wanted, d.sooner) = (true, false);
                }
            }
            // Something better than the song that was going to be next.
            let first = d.wanted.first().and_then(|k| d.place_of(k)).filter(|i| d.songs[*i].facts().is_some());
            if let Some(n) = d.next.filter(|n| Some(*n) != d.now) {
                if (first.is_some_and(|f| f != n) && (d.sooner || !d.next_wanted) || d.songs[n].gone) && lock(&mixer).take_back() {
                    if d.played.last() == Some(&n) {
                        d.played.pop();
                    }
                    if std::mem::take(&mut d.next_wanted) && !d.songs[n].gone {
                        let key = d.songs[n].place.key();
                        let at = d.wanted.len().min(1);
                        d.wanted.insert(at, key);
                    }
                    d.next = None;
                }
            }
            !d.wanted.is_empty() && (d.sooner || !d.next_wanted)
        };
        let (heard, has_next, until, left, finished) = {
            let mut m = lock(&mixer);
            m.volume = cfg.volume.clamp(0.0, 1.0);
            let finished = m.take_finished();
            if skip && !owed && m.skip() {
                skip = false;
            }
            (m.heard.filter(|_| m.playing().is_some()), m.has_next(), m.until_blend(), m.left(), finished)
        };
        // Freeing a whole song takes a moment, so it happens away from the speakers.
        drop(finished);
        {
            let mut d = lock(&shared.dj);
            d.now = heard.map(|h| h.id);
            d.blending = heard.and_then(|h| h.blend).map(|b| b.1);
            d.lights.heard = heard;
            d.until = until;
            if !has_next && busy {
                (d.next, d.next_wanted) = (None, false);
            }
        }
        if !on || has_next || speakers.is_none() || wait.is_some_and(|t| t.elapsed() < Duration::from_secs(5)) {
            continue;
        }

        // The old list has nothing to do with what was just chosen, if there is time to wait.
        let hurry = left.is_none_or(|s| s < 25.0);
        if coming.is_some() && !(hurry && busy) {
            continue;
        }

        // Get the next song ready.
        wait = None;
        let (i, place, facts, d_folder) = {
            let mut d = lock(&shared.dj);
            let wanted = d.wanted.first().and_then(|k| d.place_of(k));
            let heard = wanted.filter(|i| d.songs[*i].facts().is_some());
            // It's still being listened to.
            if wanted.is_some() && heard.is_none() && !(hurry && busy) {
                continue;
            }
            let songs: Vec<_> = d.songs.iter().map(|s| s.facts().filter(|_| !s.gone).map(|f| plan::Choice { facts: f, artist: &s.artist })).collect();
            let minutes = began.elapsed().as_secs_f32() / 60.0;
            let turn = d.played.len() as u64;
            let picked = heard.or_else(|| plan::next(&songs, &d.played, cfg.style, minutes, |i| chance(seed ^ turn, i as u64)));
            let Some(i) = picked else {
                let waiting = d.songs.iter().any(|s| !s.gone && matches!(s.state, Listened::NotYet));
                if !busy && !waiting {
                    d.on = false;
                    d.problem = if d.played.is_empty() { "There are no songs here that can be mixed".into() } else { String::new() };
                }
                continue;
            };
            (d.next, d.next_wanted) = (Some(i), heard.is_some());
            (i, d.songs[i].place.clone(), d.songs[i].facts().unwrap().clone(), d.folder)
        };
        let stop = || {
            let d = lock(&shared.dj);
            shared.stopping() || !d.on || lock(&shared.cfg).dj.source() != cfg.source() || d.asks.iter().any(|a| matches!(a, Ask::Stop | Ask::Look | Ask::Next(_)))
        };
        match read(&shared, &place, &stop) {
            Ok((song, mut tags)) => {
                bad = 0;
                if let (None, Place::Jellyfin(s)) = (&tags.cover, &place) {
                    tags.cover = jellyfin::cover(&cfg.jellyfin, s, &stop);
                }
                let track = track_for(i, tags);
                let mut d = lock(&shared.dj);
                if d.folder != d_folder || !d.on {
                    continue;
                }
                let keep: Vec<usize> = d.now.into_iter().chain([i]).collect();
                d.tracks.retain(|k, _| keep.contains(k));
                d.tracks.insert(i, track);
                d.away.clear();
                d.played.push(i);
                let key = d.songs[i].place.key();
                d.wanted.retain(|k| *k != key);
                d.sooner = false;
                let mut m = lock(&mixer);
                m.queue(Deck::new(i, Arc::new(song), facts), cfg.style.blend(), false);
            }
            Err(Fail::Away(e)) if !stop() => {
                lock(&shared.dj).away = e;
                wait = Some(Instant::now());
            }
            Err(Fail::Song(e)) if !stop() => {
                // Deleted or changed since it was listened to.
                let mut d = lock(&shared.dj);
                d.songs[i].state = Listened::No(e);
                d.next = None;
                bad += 1;
                if bad > 20 {
                    d.on = false;
                    d.problem = "These songs can't be read any more. Look for songs again".into();
                }
            }
            Err(_) => {}
        }
    }
    lock(&mixer).stop();
    std::thread::sleep(Duration::from_millis(200));
}

/// What to choose in Windows' own chooser.
#[cfg(windows)]
pub enum Pick {
    /// Turns up in `Dj::picked`.
    Folder,
    Recordings,
    /// For the second screen.
    Picture(crate::screen::Slot),
}

#[cfg(windows)]
pub fn pick(shared: &Arc<Shared>, what: Pick) {
    use windows::Win32::System::Com::*;
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::UI::Shell::{Common::COMDLG_FILTERSPEC, *};
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    let shared = shared.clone();
    // Kept as a number, because window handles can't be sent between threads.
    let owner = unsafe { GetForegroundWindow() }.0 as isize;
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let choose = || -> windows::core::Result<Vec<String>> {
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            let kind = match what {
                Pick::Folder => FOS_PICKFOLDERS,
                Pick::Recordings => FOS_FILEMUSTEXIST | FOS_ALLOWMULTISELECT,
                Pick::Picture(_) => FOS_FILEMUSTEXIST,
            };
            d.SetOptions(d.GetOptions()? | kind | FOS_FORCEFILESYSTEM)?;
            let picture = HSTRING::from(crate::screen::KINDS);
            match what {
                Pick::Folder => {}
                Pick::Recordings => d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("Sound"), pszSpec: w!("*.mp3;*.wav;*.m4a;*.flac;*.aac;*.ogg") }])?,
                Pick::Picture(_) => d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("GIFs, videos and pictures"), pszSpec: PCWSTR(picture.as_ptr()) }])?,
            }
            d.Show(Some(windows::Win32::Foundation::HWND(owner as *mut _)))?;
            let found = d.GetResults()?;
            let mut out = vec![];
            for i in 0..found.GetCount()? {
                let name = found.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
                let text = name.to_string();
                CoTaskMemFree(Some(name.0 as *const _));
                out.push(text?);
            }
            Ok(out)
        };
        // An error here is nearly always the person pressing Cancel.
        if let Ok(paths) = choose() {
            let mut paths = paths.into_iter().map(PathBuf::from);
            match what {
                Pick::Folder => lock(&shared.dj).picked = paths.next().map(|p| p.to_string_lossy().into_owned()),
                Pick::Recordings => tag::add(&shared, paths.collect()),
                Pick::Picture(slot) => paths.next().into_iter().for_each(|p| crate::screen::add(&shared, slot.clone(), p)),
            }
        }
        CoUninitialize();
    });
}

fn track_for(id: usize, tags: decode::Tags) -> Track {
    let art = tags.cover.as_deref().and_then(|b| music::read_cover(b, false));
    let mut t = Track { title: tags.title, artist: tags.artist, playing: true, player: "SongLight DJ".into(), ..Default::default() };
    t.palette = art.as_ref().and_then(|a| a.1.clone()).unwrap_or_else(|| palette::from_name(&t.key()));
    t.cover = art.map(|a| Arc::new(a.0));
    // Far from the numbers other players use.
    t.cover_id = (1 << 40) + id as u64;
    t
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use decode::Song;

    /// A made-up dance track: intro, bass, a break, a drop and an outro. Changes come every 16 beats.
    pub fn made_up(bpm: f64, first: f64, rate: u32, root: f32) -> Song {
        let beats = 224;
        let per = 60.0 / bpm;
        let total = ((first + beats as f64 * per + 1.0) * rate as f64) as usize;
        let mut noise = 1u32;
        let frames = (0..total)
            .map(|i| {
                let t = i as f64 / rate as f64 - first;
                noise = noise.wrapping_mul(1664525).wrapping_add(1013904223);
                let n = (noise >> 16) as f32 / 32768.0 - 1.0;
                let b = t / per;
                if b < 0.0 || b >= beats as f64 {
                    return [0, 0];
                }
                let since = (b.fract() * per) as f32;
                let part = b as usize / 16;
                let (kick, bass) = (part != 6 && part != 7, (2..12).contains(&part) && part != 6 && part != 7);
                let tone = |f: f32| (t as f32 * f * std::f32::consts::TAU).sin();
                let mut v = 0.0;
                if kick {
                    v += 0.5 * (-since * 18.0).exp() * (std::f32::consts::TAU * (50.0 * since - 12.0 * (-since * 30.0).exp())).sin();
                }
                if bass {
                    v += 0.22 * tone(root / 2.0);
                }
                let half = ((b + 0.5).fract() * per) as f32;
                v += 0.1 * n * (-half * 60.0).exp();
                for m in [1.0, 1.1892, 1.4983] {
                    v += 0.05 * tone(root * 2.0 * m);
                }
                [(v * 30000.0) as i16; 2]
            })
            .collect();
        Song { rate, frames }
    }

    #[test]
    fn the_beat_is_found_exactly() {
        for (bpm, first, rate) in [(128.0, 0.31, 44100), (122.5, 0.05, 48000), (174.0, 0.2, 44100), (98.0, 1.2, 44100)] {
            let song = made_up(bpm, first, rate, 110.0);
            let f = analyse::analyse(&song).unwrap();
            println!("{bpm} {first}: {} {} steady {} key {} begins {} ends {} bass {}..{} drops {:?} gain {}", f.bpm, f.first, f.steady, f.key_name(), f.begins, f.ends, f.bass_in, f.bass_out, f.drops, f.gain);
            let ratio = [1.0, 0.5, 2.0].into_iter().find(|k| (f.bpm / bpm / k - 1.0).abs() < 0.0008);
            assert!(ratio.is_some(), "{bpm} read as {}", f.bpm);
            assert!(f.steady);
            if ratio != Some(1.0) {
                continue;
            }
            // Within a hundredth of a second, both early and late in the song.
            for k in [0.0, 200.0] {
                let real = first + k * 60.0 / bpm;
                let off = f.beat(real) - f.beat(real).round();
                assert!((off * 60.0 / bpm).abs() < 0.012, "{bpm}: beat {k} is {off} out");
            }
            // The first beat of the song starts a phrase.
            assert_eq!(f.beat(first).round() as i64 % 16, 0, "{bpm}");
            assert_eq!(f.drops.len(), 1, "{bpm}: {:?}", f.drops);
            assert!((f.time(f.drops[0] as f64) - (first + 128.0 * 60.0 / bpm)).abs() < 0.05);
            assert_eq!(f.key_name(), "A minor");
        }
    }

    /// Plays a mix and returns the sound.
    fn play(m: &mut Mixer, seconds: f64) -> Vec<[f32; 2]> {
        let mut out = vec![];
        for _ in 0..(seconds * 100.0) as usize {
            let mut part = vec![[0.0; 2]; 441];
            m.render(&mut part, 44100, Instant::now());
            out.extend(part);
        }
        out
    }

    fn deck(id: usize, song: &Arc<Song>) -> Deck {
        Deck::new(id, song.clone(), Arc::new(analyse::analyse(song).unwrap()))
    }

    #[test]
    fn the_list_can_change_without_losing_places() {
        let entry = |id: &str| Entry { place: Place::File(id.into()), title: id.into(), artist: String::new(), state: Listened::NotYet, gone: false };
        let list = |ids: &[&str]| ids.iter().map(|i| entry(i)).collect::<Vec<_>>();
        let mut d = Dj { songs: list(&["a", "b"]), ..Default::default() };
        d.songs[1].state = Listened::No("x".into());
        d.change(list(&["c", "b"]));
        let seen = |d: &Dj| d.songs.iter().map(|s| (s.title.clone(), s.gone)).collect::<Vec<_>>();
        let want = |v: &[(&str, bool)]| v.iter().map(|(t, g)| (t.to_string(), *g)).collect::<Vec<_>>();
        assert_eq!(seen(&d), want(&[("a", true), ("b", false), ("c", false)]));
        assert_eq!((d.progress(), d.place_of("a"), d.place_of("c")), ((1, 2), None, Some(2)));
        d.change(list(&["a"]));
        assert_eq!(seen(&d), want(&[("a", false), ("b", true), ("c", true)]));
    }

    #[test]
    fn two_songs_blend_in_step_and_never_crackle() {
        let (a, b) = (Arc::new(made_up(128.0, 0.31, 44100, 110.0)), Arc::new(made_up(124.0, 0.7, 48000, 130.8)));
        let mut m = Mixer::default();
        m.volume = 1.0;
        m.queue(deck(0, &a), 32, false);
        let mut out = play(&mut m, 5.0);
        m.queue(deck(1, &b), 32, false);
        let (mut worst, mut in_blend, mut last) = (0.0f64, 0, 0);
        while m.playing().is_some() && out.len() < 44100 * 300 {
            out.extend(play(&mut m, 0.01));
            let h = m.heard.unwrap();
            assert!(h.id >= last, "never goes back");
            last = h.id;
            if let Some((old, new)) = m.pair() {
                in_blend += 1;
                assert!((old.speed - 1.0).abs() < 1e-9 && (new.speed - 128.0 / 124.0).abs() < 1e-9);
                let gap = (old.beat() - new.beat()).rem_euclid(1.0);
                worst = worst.max(gap.min(1.0 - gap));
                assert!((old.beat() / 4.0 - new.beat() / 4.0 + 0.01).rem_euclid(1.0) < 0.02, "bars line up too");
            }
        }
        assert!(worst < 0.001, "beats drift {worst} apart");
        // 32 beats at 128 a minute is 15 seconds.
        assert!((1450..1550).contains(&in_blend), "{in_blend}");
        assert!(out.iter().all(|f| f[0].abs() <= 1.0));
        let jump = out.windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0.0, f32::max);
        println!("largest jump {jump}, {} seconds", out.len() / 44100);
        assert!(jump < 0.45, "a click: {jump}");
        // No silent gap anywhere in the middle.
        for (n, s) in out[44100..out.len() - 6 * 44100].chunks(22050).enumerate() {
            assert!(s.iter().any(|f| f[0].abs() > 0.02), "silent at {}", n as f32 / 2.0 + 1.0);
        }
        assert_eq!(m.take_finished().len(), 2);
    }

    #[test]
    fn skip_and_stop_work_quickly_and_odd_speeds_just_fade() {
        let (a, b) = (Arc::new(made_up(128.0, 0.31, 44100, 110.0)), Arc::new(made_up(105.0, 0.2, 44100, 110.0)));
        let mut m = Mixer::default();
        assert!(!m.skip(), "nothing to skip to");
        m.queue(deck(0, &a), 32, false);
        play(&mut m, 10.0);
        assert!(!m.take_back(), "nothing is waiting");
        m.queue(deck(2, &b), 32, false);
        assert!(m.take_back() && !m.has_next() && m.left().is_some_and(|s| s > 60.0));
        m.queue(deck(1, &b), 32, false);
        assert!(m.skip());
        m.paused = true;
        play(&mut m, 1.0);
        let held = m.heard.unwrap();
        assert!(play(&mut m, 2.0).iter().all(|f| f[0] == 0.0), "silent while paused");
        assert_eq!((m.heard.unwrap().beat, held.beats_per_second), (held.beat, 0.0), "and keeps its place");
        m.paused = false;
        play(&mut m, 8.0);
        assert_eq!(m.heard.unwrap().id, 1, "the new song has taken over");
        assert_eq!(m.playing().unwrap().speed, 1.0, "too far apart to match");
        m.stop();
        let out = play(&mut m, 4.0);
        assert!(m.playing().is_none());
        assert!(out.last().unwrap()[0].abs() < 1e-6);
    }

    #[test]
    fn the_tag_is_said_on_a_bar_every_other_blend() {
        let song = Arc::new(made_up(128.0, 0.31, 44100, 110.0));
        let mut m = Mixer::default();
        let tag = |id: &str, s: usize| tag::Sound { id: id.into(), name: id.into(), recorded: true, song: Arc::new(Song { rate: 22050, frames: vec![[8000; 2]; 22050 * s] }) };
        let (two, one) = (tag("two", 2), tag("one", 1));
        m.tags = vec![two.clone(), one.clone()];
        // With no music it is said at once, for trying it out.
        m.say_next();
        assert_eq!(m.saying(), Some("two"));
        let out = play(&mut m, 3.0);
        let heard = out.iter().filter(|f| f[0] > 0.1).count() as f32 / 44100.0;
        assert!((1.95..2.05).contains(&heard) && !m.is_saying(), "{heard}");
        // Pressing another takes over from it, and pressing the same one again stops it.
        m.say(two.clone());
        play(&mut m, 0.5);
        m.say(one.clone());
        assert_eq!(m.saying(), Some("one"));
        let heard = play(&mut m, 3.0).iter().filter(|f| f[0] > 0.1).count() as f32 / 44100.0;
        assert!((0.95..1.05).contains(&heard), "only the other one, {heard}");
        m.say(two.clone());
        play(&mut m, 0.5);
        m.say(two.clone());
        let out = play(&mut m, 1.0);
        assert!(m.saying().is_none() && !m.is_saying() && out.iter().filter(|f| f[0] > 0.01).count() < 1000);
        assert!(out.windows(2).all(|w| (w[0][0] - w[1][0]).abs() < 0.01), "fades, so it doesn't click");

        m.queue(deck(0, &song), 32, false);
        let mut said = vec![];
        for turn in 1..4 {
            play(&mut m, 4.0);
            m.queue(deck(turn, &song), 32, false);
            m.skip();
            let (mut begun, mut started) = (false, false);
            for _ in 0..1400 {
                let was = m.saying_at();
                let part = play(&mut m, 0.01);
                assert!(part.iter().all(|f| f[0].abs() <= 1.0));
                begun |= m.pair().is_some();
                if was.is_none() && m.saying_at().is_some() {
                    assert!(begun, "only once a blend is under way");
                    let beat = m.playing().unwrap().beat().rem_euclid(4.0);
                    assert!(beat < 0.05, "starts {beat} beats into a bar");
                    started = true;
                }
            }
            said.push(started);
        }
        assert_eq!(said, [true, false, true]);

        // A pressed one waits only for the next beat, and plays while the music is paused.
        m.unsay();
        play(&mut m, 0.2);
        m.say(two.clone());
        let waited = (0..200).find(|_| {
            play(&mut m, 0.01);
            m.saying_at().is_some()
        });
        assert!(waited.is_some_and(|w| w < 50), "a beat is under half a second here, {waited:?}");
        assert!(m.playing().unwrap().beat().rem_euclid(1.0) < 0.03);
        m.paused = true;
        play(&mut m, 1.0);
        assert!(m.saying().is_none(), "pausing ends it");
        m.say(one.clone());
        let heard = play(&mut m, 2.0).iter().filter(|f| f[0] > 0.1).count() as f32 / 44100.0;
        assert!((0.95..1.05).contains(&heard), "{heard}");
        m.paused = false;
        m.say(two);
        m.stop();
        play(&mut m, 4.0);
        assert!(!m.is_saying(), "stopping ends it");
    }

    #[test]
    fn lights_follow_the_mix_and_know_a_drop_is_coming() {
        let facts = analyse::analyse(&made_up(128.0, 0.31, 44100, 110.0)).unwrap();
        let (mut l, start) = (Lights::default(), Instant::now());
        let (mut builds, mut dropped, mut quickest, mut last) = (vec![], vec![], f32::MAX, (0, -1.0f32));
        for i in 0..100 * 40 {
            let t = i as f32 / 40.0;
            let h = Heard { id: 0, beat: facts.beat(t as f64), beats_per_second: 128.0 / 60.0, at: start + Duration::from_secs_f32(t), blend: None };
            let a = l.at(h.at, h, &facts);
            if a.beats > last.0 {
                quickest = quickest.min(t - last.1);
                last = (a.beats, t);
            }
            if a.build > 0.0 {
                builds.push(h.beat);
            }
            if a.drops as usize > dropped.len() {
                dropped.push(h.beat);
            }
        }
        assert!((205..=213).contains(&last.0), "{} beats", last.0);
        assert!(quickest >= crate::audio::MIN_GAP, "{quickest}");
        assert_eq!(dropped.len(), 1);
        assert!((dropped[0] - 128.0).abs() < 0.1);
        assert!(builds[0] > 111.9 && *builds.last().unwrap() < 128.0);
    }

    #[test]
    fn a_song_that_changes_speed_is_not_beat_matched() {
        // Slows by a twentieth from start to finish, like a band without a click.
        let even = made_up(120.0, 0.2, 44100, 110.0);
        let n = even.frames.len() as f64;
        let frames = (0..even.frames.len()).map(|i| even.frames[((i as f64) * (0.95 + 0.05 * i as f64 / n)) as usize]).collect();
        let f = analyse::analyse(&Song { rate: 44100, frames }).unwrap();
        assert!(!f.steady, "{}", f.bpm);
    }

    #[test]
    fn a_whole_set_from_a_folder() {
        let dir = std::env::temp_dir().join(format!("songlight-dj-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("more")).unwrap();
        for (name, bpm) in [("One - First.wav", 126.0), ("more/Two - Second.wav", 128.0), ("Three - Third.wav", 127.0), ("Four - Fourth.wav", 125.0)] {
            let song = made_up(bpm, 0.2, 22050, 110.0);
            let data: Vec<u8> = song.frames.iter().flat_map(|f| f[0].to_le_bytes()).collect();
            let mut b = b"RIFF".to_vec();
            b.extend((36 + data.len() as u32).to_le_bytes());
            b.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
            b.extend(22050u32.to_le_bytes());
            b.extend(44100u32.to_le_bytes());
            b.extend(b"\x02\0\x10\0data");
            b.extend((data.len() as u32).to_le_bytes());
            b.extend(data);
            std::fs::write(dir.join(name), b).unwrap();
        }
        std::fs::write(dir.join("broken.mp3"), b"not music").unwrap();
        let mut cfg = crate::model::Config::default();
        cfg.dj.folder = dir.to_string_lossy().into();
        let shared = Shared::new(cfg);
        let (a, b, kept) = (shared.clone(), shared.clone(), dir.join("songs.json"));
        let threads = [std::thread::spawn(move || listen_with(a, &kept)), std::thread::spawn(move || run(b))];
        let wait = |what: &str, ok: &dyn Fn(&Dj) -> bool| {
            let t = Instant::now();
            while !ok(&lock(&shared.dj)) {
                assert!(t.elapsed() < Duration::from_secs(40), "waited too long for {what}");
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        wait("listening", &|d| d.progress() == (5, 5));
        assert_eq!(lock(&shared.dj).ready(), 4);
        lock(&shared.dj).asks.push(Ask::Start);
        wait("the first song", &|d| d.now.is_some() && d.until_blend().is_some());
        let first = lock(&shared.dj).now;
        let (m, a) = shared.now();
        assert!(["First", "Second", "Third", "Fourth"].contains(&m.track.unwrap().title.as_str()));
        assert!(a.bpm.is_some_and(|b| (124.0..129.0).contains(&b)));
        // Two songs asked for, one after the other. The last goes first, then the other.
        let others: Vec<(usize, String)> = lock(&shared.dj).songs.iter().enumerate().filter(|(i, s)| Some(*i) != first && s.facts().is_some()).map(|(i, s)| (i, s.place.key())).collect();
        for (i, key) in &others[..2] {
            lock(&shared.dj).asks.push(Ask::Next(key.clone()));
            wait("the one asked for", &|d| d.next == Some(*i) && d.until_blend().is_some());
        }
        lock(&shared.dj).asks.push(Ask::Skip);
        wait("the last one asked for", &|d| d.now == Some(others[1].0));
        wait("the first one asked for", &|d| d.next == Some(others[0].0) && d.until_blend().is_some());
        // Other music takes over from it, and the song that is playing carries on.
        let more = dir.join("more").to_string_lossy().to_string();
        lock(&shared.cfg).dj.folder = more;
        wait("the new list", &|d| d.progress().1 == 1 && d.now == Some(others[1].0) && d.next != Some(others[0].0));
        lock(&shared.dj).asks.push(Ask::Stop);
        wait("the end", &|d| d.now.is_none() && !d.on);
        shared.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        for t in threads {
            t.join().unwrap();
        }
        assert_eq!(Memory::load(&dir.join("songs.json")).songs.len(), 4, "not listened to again next time");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
