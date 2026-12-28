//! The DJ's tags: sentences and sound files played over the music, by a button or now and then.
use super::decode::{self, Song};
use crate::{lock, model::Rgb, Shared};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Play one by itself as songs change. The buttons work either way.
    pub on: bool,
    /// By itself, play the recordings rather than the sentences.
    pub recorded: bool,
    /// Older versions had only one, called `words`.
    #[serde(alias = "words", deserialize_with = "one_or_more")]
    pub sentences: Vec<String>,
    /// Windows' name for the voice. Its usual one when empty.
    pub voice: String,
    /// Names of files in SongLight's own folder, played in turn.
    pub recordings: Vec<String>,
    /// The colour of each one's button, by id.
    pub colours: BTreeMap<String, Rgb>,
    /// The file each one shows on the second screen, by id.
    pub pictures: BTreeMap<String, String>,
    /// Said at every blend, every second one, and so on.
    pub every: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { on: false, recorded: false, sentences: vec!["You're in the mix with SongLight".into()], voice: String::new(), recordings: vec![], colours: BTreeMap::new(), pictures: BTreeMap::new(), every: 2 }
    }
}

impl Settings {
    /// There is nothing to play.
    pub fn is_empty(&self) -> bool {
        self.recordings.is_empty() && self.sentences.iter().all(|w| w.trim().is_empty())
    }

    fn ids(&self) -> impl Iterator<Item = String> + '_ {
        self.sentences.iter().map(|w| sentence_id(w)).chain(self.recordings.iter().map(|f| file_id(f)))
    }

    /// The id and name of each button.
    pub fn buttons(&self) -> Vec<(String, &str)> {
        let sentences = self.sentences.iter().map(|w| w.trim()).filter(|w| !w.is_empty()).map(|w| (sentence_id(w), w));
        sentences.chain(self.recordings.iter().map(|f| (file_id(f), short(f)))).collect()
    }

    /// The colour chosen for this one, or else one by its place in the list.
    pub fn colour(&self, id: &str) -> Rgb {
        let place = || self.ids().position(|i| i == id).unwrap_or(0) % COLOURS.len();
        self.colours.get(id).copied().unwrap_or_else(|| COLOURS[place()].1)
    }

    /// Gives new tags the colour used least, so buttons stay easy to tell apart, and
    /// forgets the colours and pictures of ones that are gone.
    pub fn colour_new(&mut self) {
        let ids: Vec<String> = self.ids().collect();
        self.colours.retain(|id, _| ids.contains(id));
        self.pictures.retain(|id, _| ids.contains(id));
        for id in ids {
            if !self.colours.contains_key(&id) {
                let used = |c: Rgb| self.colours.values().filter(|v| **v == c).count();
                let c = COLOURS.iter().map(|c| c.1).min_by_key(|c| used(*c)).unwrap();
                self.colours.insert(id, c);
            }
        }
    }

    /// Changes a sentence and keeps its colour and picture.
    pub fn rename(&mut self, i: usize, words: String) {
        let old = sentence_id(&self.sentences[i]);
        let (colour, picture) = (self.colour(&old), self.pictures.get(&old).cloned());
        self.sentences[i] = words;
        let id = sentence_id(&self.sentences[i]);
        if let Some(p) = picture {
            self.pictures.insert(id.clone(), p);
        }
        self.colours.insert(id, colour);
    }

    /// Whether other sounds would be needed.
    fn differs(&self, o: &Settings) -> bool {
        (&self.sentences, &self.voice, &self.recordings) != (&o.sentences, &o.voice, &o.recordings)
    }
}

fn one_or_more<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Either {
        One(String),
        More(Vec<String>),
    }
    Ok(match Either::deserialize(d)? {
        Either::One(s) => vec![s],
        Either::More(v) => v,
    })
}

/// A tag that is ready to play.
#[derive(Clone)]
pub struct Sound {
    pub id: String,
    /// What its button says.
    pub name: String,
    pub recorded: bool,
    pub song: Arc<Song>,
}

pub fn sentence_id(words: &str) -> String {
    format!("words:{}", words.trim())
}
pub fn file_id(name: &str) -> String {
    format!("file:{name}")
}
/// A file's name without its ending.
pub fn short(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |n| n.0)
}

/// Colours for the buttons. All are bright enough for dark letters.
pub const COLOURS: [(&str, Rgb); 8] = [
    ("Red", [255, 107, 107]),
    ("Blue", [96, 165, 250]),
    ("Yellow", [250, 204, 21]),
    ("Green", [74, 222, 128]),
    ("Pink", [244, 114, 182]),
    ("Turquoise", [45, 212, 191]),
    ("Orange", [251, 146, 60]),
    ("Purple", [181, 148, 255]),
];

/// Notices when another player moves on to its next song.
#[derive(Default)]
pub struct Changes {
    /// The song that has been playing, and one that may be about to replace it.
    now: Option<String>,
    maybe: Option<(String, Instant)>,
    count: u32,
}

impl Changes {
    /// True when a tag is due: on the first change, then every so many. Players often show
    /// half of a song's details first, so a new song has to stay for two seconds.
    pub fn due(&mut self, song: Option<String>, every: u32, at: Instant) -> bool {
        let Some(song) = song else {
            self.maybe = None;
            return false;
        };
        if self.now.as_ref() == Some(&song) {
            self.maybe = None;
            return false;
        }
        match &self.maybe {
            Some((s, since)) if *s == song => {
                if at.saturating_duration_since(*since) < Duration::from_secs(2) {
                    return false;
                }
            }
            _ => {
                self.maybe = Some((song, at));
                return false;
            }
        }
        self.maybe = None;
        if self.now.replace(song).is_none() {
            // Music starting is not a change.
            return false;
        }
        self.count += 1;
        (self.count - 1) % every.max(1) == 0
    }
}

/// Letters in the words. Longer ones get in the way of the music.
pub const MOST: usize = 120;
/// Seconds a recording can last.
const LONGEST: u64 = 30;
/// Recordings that can be kept, and sentences.
pub const FILES: usize = 20;
pub const SENTENCES: usize = 12;

#[derive(Default)]
pub struct State {
    /// Ready to play.
    pub sounds: Vec<Sound>,
    pub problem: String,
    /// Voices this PC has.
    pub voices: Vec<String>,
    /// Recordings just copied in, for the window to keep.
    pub added: Vec<String>,
    /// Why some could not be.
    pub refused: String,
}

/// Gets the tags ready whenever they change.
pub fn run(shared: Arc<Shared>) {
    let voices = speech::voices();
    lock(&shared.tag).voices = voices;
    let (mut seen, mut done): (_, Option<Settings>) = (None, None);
    while !shared.stopping() {
        std::thread::sleep(Duration::from_millis(400));
        let now = lock(&shared.cfg).dj.tag.clone();
        let settled = seen.replace(now.clone()) == Some(now.clone());
        // Wait for a pause in typing.
        if !settled || done.as_ref().is_some_and(|d| !d.differs(&now)) {
            continue;
        }
        // Keep the ones that are the same, so only new ones take any time.
        let same_voice = done.as_ref().is_some_and(|d| d.voice == now.voice);
        let have: Vec<Sound> = lock(&shared.tag).sounds.iter().filter(|s| s.recorded || same_voice).cloned().collect();
        let (sounds, problem) = make(&now, &folder(), &have);
        let mut t = lock(&shared.tag);
        (t.sounds, t.problem) = (sounds, problem);
        done = Some(now);
    }
}

fn folder() -> PathBuf {
    crate::model::Config::path().with_file_name("tags")
}

/// Everything that can be played, and the first thing that went wrong.
fn make(s: &Settings, folder: &Path, have: &[Sound]) -> (Vec<Sound>, String) {
    let sentences = s.sentences.iter().map(|w| w.trim()).filter(|w| !w.is_empty());
    let sentences = sentences.map(|w| (sentence_id(w), w.to_string(), false));
    let files = s.recordings.iter().map(|f| (file_id(f), f.clone(), true));
    let (mut out, mut problem): (Vec<Sound>, _) = (vec![], String::new());
    for (id, text, recorded) in sentences.chain(files) {
        if out.iter().any(|o| o.id == id) {
            continue;
        }
        if let Some(old) = have.iter().find(|h| h.id == id) {
            out.push(old.clone());
            continue;
        }
        let made = if recorded { recording(&folder.join(&text)).map_err(|e| format!("{text} {e}")) } else { spoken(&text, &s.voice) };
        match made {
            Ok(song) => out.push(Sound { id, name: if recorded { short(&text).into() } else { text }, recorded, song: Arc::new(song) }),
            Err(e) if problem.is_empty() => problem = e,
            Err(_) => {}
        }
    }
    (out, problem)
}

fn spoken(words: &str, voice: &str) -> Result<Song, String> {
    let words: String = words.chars().take(MOST).collect();
    let wav = speech::say(&words, voice)?;
    let (song, _) = decode::sound(Box::new(std::io::Cursor::new(wav)), "wav", 60, "is too long", &|| false).map_err(|e| format!("The voice {e}"))?;
    finish(song, true)
}

fn recording(path: &Path) -> Result<Song, String> {
    let read = || {
        let kind = path.extension().and_then(|e| e.to_str()).unwrap_or_default();
        let f = std::fs::File::open(path).map_err(|e| format!("could not be opened ({e})"))?;
        let (song, _) = decode::sound(Box::new(f), kind, LONGEST, "is longer than 30 seconds", &|| false)?;
        finish(song, false)
    };
    // An odd file must not stop the rest.
    std::panic::catch_unwind(read).unwrap_or_else(|_| Err("could not be read".into()))
}

/// Copies recordings in, so they still work when the originals move. The names turn up in `State::added`.
pub fn add(shared: &Arc<Shared>, files: Vec<PathBuf>) {
    let shared = shared.clone();
    std::thread::spawn(move || {
        let have = lock(&shared.cfg).dj.tag.recordings.len();
        let (added, refused) = copy_in(&files, &folder(), FILES.saturating_sub(have));
        let mut t = lock(&shared.tag);
        t.added.extend(added);
        t.refused = refused;
    });
}

fn copy_in(files: &[PathBuf], folder: &Path, room: usize) -> (Vec<String>, String) {
    let (mut added, mut refused) = (vec![], vec![]);
    for f in files {
        let name = f.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if added.len() >= room {
            refused.push(format!("Only {FILES} recordings can be kept"));
            break;
        }
        let copy = || {
            recording(f)?;
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
            // Never write over one that is already there.
            let (stem, kind) = name.rsplit_once('.').unwrap_or((&name, "wav"));
            let free = (1..).map(|n| if n == 1 { name.clone() } else { format!("{stem} {n}.{kind}") }).find(|n| !folder.join(n).exists()).unwrap();
            std::fs::copy(f, folder.join(&free)).map_err(|e| format!("could not be copied ({e})"))?;
            Ok::<_, String>(free)
        };
        match copy() {
            Ok(n) => added.push(n),
            Err(e) => refused.push(format!("{name} {e}")),
        }
    }
    (added, refused.join(". "))
}

/// Deletes SongLight's copy. The original is left alone.
pub fn remove(name: &str) {
    // Settings can be edited by hand, so make sure this is only a name.
    if Path::new(name).file_name() == Some(name.as_ref()) {
        let _ = std::fs::remove_file(folder().join(name));
    }
}

/// Cuts the silence, evens the loudness, and gives a plain voice some echo.
fn finish(mut s: Song, echo: bool) -> Result<Song, String> {
    let loud = |f: &[i16; 2]| f[0].unsigned_abs().max(f[1].unsigned_abs());
    let peak = s.frames.iter().map(loud).max().unwrap_or(0);
    if peak < 100 {
        return Err("has no sound in it".into());
    }
    let heard = |f: &[i16; 2]| loud(f) > peak / 50;
    let from = s.frames.iter().position(heard).unwrap_or(0);
    let to = s.frames.iter().rposition(heard).unwrap_or(0);
    let voice: Vec<[f32; 2]> = s.frames[from..=to].iter().map(|f| f.map(|v| v as f32)).collect();
    let gap = (s.rate as f32 * 0.24) as usize;
    let repeats: &[f32] = if echo { &[1.0, 0.32, 0.14, 0.06] } else { &[1.0] };
    let mut out = vec![[0.0f32; 2]; voice.len() + gap * (repeats.len() - 1)];
    for (i, level) in repeats.iter().enumerate() {
        for (o, v) in out[i * gap..].iter_mut().zip(&voice) {
            *o = [o[0] + v[0] * level, o[1] + v[1] * level];
        }
    }
    let top = out.iter().flatten().fold(1.0f32, |a, v| a.max(v.abs()));
    s.frames = out.iter().map(|f| f.map(|v| (v / top * 29000.0) as i16)).collect();
    Ok(s)
}

/// Windows' own voices. The words never leave this PC.
#[cfg(windows)]
mod speech {
    use windows::Media::SpeechSynthesis::{SpeechSynthesizer, VoiceInformation};
    use windows::Storage::Streams::DataReader;

    fn all() -> Vec<VoiceInformation> {
        SpeechSynthesizer::AllVoices().map(|v| v.into_iter().collect()).unwrap_or_default()
    }

    pub fn voices() -> Vec<String> {
        all().iter().filter_map(|v| v.DisplayName().ok()).map(|n| n.to_string()).collect()
    }

    pub fn say(words: &str, voice: &str) -> Result<Vec<u8>, String> {
        let speak = || -> windows::core::Result<Vec<u8>> {
            let s = SpeechSynthesizer::new()?;
            // A voice that has been removed gives way to the usual one.
            if let Some(v) = all().iter().find(|v| v.DisplayName().is_ok_and(|n| n.to_string() == voice)) {
                s.SetVoice(v)?;
            }
            let stream = s.SynthesizeTextToStreamAsync(&words.into())?.join()?;
            let size = stream.Size()? as u32;
            let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
            reader.LoadAsync(size)?.join()?;
            let mut bytes = vec![0; size as usize];
            reader.ReadBytes(&mut bytes)?;
            Ok(bytes)
        };
        speak().map_err(|e| format!("Windows could not say it ({})", crate::why(&e)))
    }
}

#[cfg(not(windows))]
mod speech {
    pub fn voices() -> Vec<String> {
        vec![]
    }
    pub fn say(_: &str, _: &str) -> Result<Vec<u8>, String> {
        Err("Only Windows can say it".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_goes_and_the_echo_fades() {
        let mut frames = vec![[0i16; 2]; 5000];
        frames.extend(vec![[8000, 8000]; 1000]);
        frames.extend(vec![[0; 2]; 5000]);
        let song = |f: &Vec<[i16; 2]>| Song { rate: 10000, frames: f.clone() };
        let plain = finish(song(&frames), false).unwrap();
        assert_eq!((plain.frames.len(), plain.frames[0][0]), (1000, 29000));
        let echo = finish(song(&frames), true).unwrap().frames;
        assert_eq!(echo.len(), 1000 + 3 * 2400);
        assert!(echo[500][0] > 28000 && echo[1500][0] == 0 && (5000..12000).contains(&echo[2900][0]) && echo[7700][0] < 2000);
        assert!(finish(Song { rate: 10000, frames: vec![[0; 2]; 100] }, true).is_err());
    }

    #[test]
    fn recordings_are_copied_in_and_bad_ones_refused() {
        let dir = std::env::temp_dir().join(format!("songlight-tag-{}", std::process::id()));
        let kept = dir.join("tags");
        std::fs::create_dir_all(&dir).unwrap();
        let wav = |name: &str, seconds: u32| {
            let data = [0u8, 64, 0, 192].repeat((4000 * seconds) as usize);
            let mut b = b"RIFF".to_vec();
            b.extend((36 + data.len() as u32).to_le_bytes());
            b.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data");
            b.extend((data.len() as u32).to_le_bytes());
            b.extend(data);
            std::fs::write(dir.join(name), b).unwrap();
            dir.join(name)
        };
        let (a, long) = (wav("Tag.wav", 2), wav("Long.wav", 40));
        std::fs::write(dir.join("bad.mp3"), b"nothing").unwrap();
        let (added, refused) = copy_in(&[a.clone(), a.clone(), long, dir.join("bad.mp3")], &kept, 9);
        assert_eq!(added, ["Tag.wav", "Tag 2.wav"]);
        assert!(refused.contains("Long.wav is longer than 30 seconds") && refused.contains("bad.mp3 "), "{refused}");
        assert_eq!(copy_in(&[a.clone(), a], &kept, 1).0.len(), 1);

        let s = Settings { sentences: vec![" ".into()], recordings: vec!["gone.wav".into(), "Tag.wav".into()], ..Default::default() };
        let (sounds, problem) = make(&s, &kept, &[]);
        assert_eq!(sounds.iter().map(|s| (&*s.id, &*s.name)).collect::<Vec<_>>(), [("file:Tag.wav", "Tag")], "one missing file does not stop the others");
        // Ones already made are kept as they are.
        let again = make(&Settings { recordings: vec!["Tag 2.wav".into(), "Tag.wav".into()], ..s }, &kept, &sounds).0;
        assert!(again.len() == 2 && Arc::ptr_eq(&again[1].song, &sounds[0].song));
        assert!(problem.starts_with("gone.wav could not be opened"), "{problem}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn songs_changing_in_another_player_are_noticed_once() {
        let (mut c, start) = (Changes::default(), Instant::now());
        // Each song for ten seconds, looking ten times a second.
        let heard = |c: &mut Changes, from: u64, song: Option<&str>| {
            (0..100).filter(|i| c.due(song.map(String::from), 2, start + Duration::from_millis(from * 1000 + i * 100))).count()
        };
        assert_eq!(heard(&mut c, 0, Some("A")), 0, "music starting is not a change");
        assert!(!c.due(Some("half of B".into()), 2, start + Duration::from_secs(10)));
        assert_eq!(heard(&mut c, 11, Some("B")), 1);
        assert_eq!(heard(&mut c, 21, None), 0);
        assert_eq!(heard(&mut c, 31, Some("B")), 0, "carrying on after a pause");
        assert_eq!(heard(&mut c, 41, Some("C")), 0, "every second song");
        assert_eq!(heard(&mut c, 51, Some("D")), 1);
    }

    #[test]
    fn every_tag_has_its_own_colour_and_keeps_it() {
        let mut t = Settings { sentences: vec!["One".into(), "Two".into()], recordings: vec!["Horn.wav".into()], ..Default::default() };
        t.colour_new();
        let of = |t: &Settings| [sentence_id("Two"), file_id("Horn.wav")].map(|i| t.colour(&i));
        let was = of(&t);
        assert!(was[0] != was[1] && t.colours.len() == 3);
        t.sentences.remove(0);
        t.recordings.extend((0..5).map(|i| format!("{i}.wav")));
        t.colour_new();
        assert_eq!(of(&t), was, "others coming and going changes nothing");
        let mut all: Vec<_> = t.colours.values().collect();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), 7);
        t.rename(0, "Two again".into());
        t.colour_new();
        assert_eq!(t.colour(&sentence_id("Two again")), was[0]);
    }

    #[test]
    fn a_single_sentence_from_an_older_version_is_kept() {
        let old: Settings = serde_json::from_str(r#"{"on":true,"words":"DJ Sam"}"#).unwrap();
        assert!(old.on && old.sentences == ["DJ Sam"]);
        let again: Settings = serde_json::from_str(&serde_json::to_string(&old).unwrap()).unwrap();
        assert_eq!(again, old);
        assert_eq!(serde_json::from_str::<Settings>("{}").unwrap(), Settings::default());
    }

    #[cfg(windows)]
    #[test]
    fn windows_can_say_it() {
        // Nothing is played, only made. Some editions of Windows have no voices.
        if !speech::voices().is_empty() {
            let s = spoken("DJ Sam in the mix", "").unwrap();
            assert!((1.0..15.0).contains(&(s.frames.len() as f32 / s.rate as f32)));
        }
    }
}
