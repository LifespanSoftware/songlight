//! The DJ's tag: a few words said over the mix now and then.
use super::decode::{self, Song};
use crate::{lock, Shared};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub on: bool,
    /// Use the recordings instead of saying the words.
    pub recorded: bool,
    pub words: String,
    /// Windows' name for the voice. Its usual one when empty.
    pub voice: String,
    /// Names of files in SongLight's own folder, played in turn.
    pub recordings: Vec<String>,
    /// Said at every blend, every second one, and so on.
    pub every: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { on: false, recorded: false, words: "You're in the mix with SongLight".into(), voice: String::new(), recordings: vec![], every: 2 }
    }
}

impl Settings {
    /// Whether this would sound different.
    fn differs(&self, o: &Settings) -> bool {
        (self.on, self.recorded) != (o.on, o.recorded)
            || self.on && if self.recorded { self.recordings != o.recordings } else { (self.voice.as_str(), self.words.trim()) != (&o.voice, o.words.trim()) }
    }
}

/// Letters in the words. Longer ones get in the way of the music.
pub const MOST: usize = 120;
/// Seconds a recording can last.
const LONGEST: u64 = 30;
/// Recordings that can be kept.
pub const FILES: usize = 20;

#[derive(Default)]
pub struct State {
    /// Ready to play, with the name of the file each came from.
    pub sounds: Vec<(String, Arc<Song>)>,
    pub problem: String,
    /// Voices this PC has.
    pub voices: Vec<String>,
    /// Recordings just copied in, for the window to keep.
    pub added: Vec<String>,
    /// Why some could not be.
    pub refused: String,
}

/// Gets the tag ready whenever it changes.
pub fn run(shared: Arc<Shared>) {
    let voices = speech::voices();
    lock(&shared.tag).voices = voices;
    let (mut seen, mut done) = (None, None);
    while !shared.stopping() {
        std::thread::sleep(Duration::from_millis(400));
        let now = lock(&shared.cfg).dj.tag.clone();
        let settled = seen.replace(now.clone()) == Some(now.clone());
        // Wait for a pause in typing.
        if !settled || done.as_ref().is_some_and(|d: &Settings| !d.differs(&now)) {
            continue;
        }
        let (sounds, problem) = make(&now, &folder());
        let mut t = lock(&shared.tag);
        (t.sounds, t.problem) = (sounds, problem);
        done = Some(now);
    }
}

fn folder() -> PathBuf {
    crate::model::Config::path().with_file_name("tags")
}

/// Everything that can be played, and the first thing that went wrong.
fn make(s: &Settings, folder: &Path) -> (Vec<(String, Arc<Song>)>, String) {
    let mut out = (vec![], String::new());
    if s.on && s.recorded {
        for name in &s.recordings {
            match recording(&folder.join(name)) {
                Ok(song) => out.0.push((name.clone(), Arc::new(song))),
                Err(e) if out.1.is_empty() => out.1 = format!("{name} {e}"),
                Err(_) => {}
            }
        }
    } else if s.on && !s.words.trim().is_empty() {
        match spoken(s.words.trim(), &s.voice) {
            Ok(song) => out.0.push((String::new(), Arc::new(song))),
            Err(e) => out.1 = e,
        }
    }
    out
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

        let s = Settings { on: true, recorded: true, recordings: vec!["gone.wav".into(), "Tag.wav".into()], ..Default::default() };
        let (sounds, problem) = make(&s, &kept);
        assert_eq!(sounds.len(), 1, "one missing file does not stop the others");
        assert!(problem.starts_with("gone.wav could not be opened"), "{problem}");
        std::fs::remove_dir_all(dir).unwrap();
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
