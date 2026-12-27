//! The DJ's tag: a few words said over the mix now and then.
use super::decode::{self, Song};
use crate::{lock, Shared};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub on: bool,
    /// Use the recording instead of saying the words.
    pub recorded: bool,
    pub words: String,
    /// Windows' name for the voice. Its usual one when empty.
    pub voice: String,
    pub recording: String,
    /// Said at every blend, every second one, and so on.
    pub every: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { on: false, recorded: false, words: "You're in the mix with SongLight".into(), voice: String::new(), recording: String::new(), every: 2 }
    }
}

impl Settings {
    /// Changes when the sound would.
    fn sound(&self) -> Option<[&str; 2]> {
        self.on.then_some(if self.recorded { ["", &self.recording] } else { [&self.voice, self.words.trim()] })
    }
}

/// Letters in the words. Longer ones get in the way of the music.
pub const MOST: usize = 120;
/// Seconds a recording can last.
const LONGEST: u64 = 20;

#[derive(Default)]
pub struct State {
    /// Ready to play.
    pub sound: Option<Arc<Song>>,
    pub problem: String,
    /// Voices this PC has.
    pub voices: Vec<String>,
    /// A recording just chosen in Windows' own window.
    pub picked: Option<String>,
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
        if !settled || done.as_ref().is_some_and(|d: &Settings| d.sound() == now.sound()) {
            continue;
        }
        let r = std::panic::catch_unwind(|| make(&now)).unwrap_or_else(|_| Err("That can't be played".into()));
        let mut t = lock(&shared.tag);
        (t.sound, t.problem) = match r {
            Ok(s) => (s.map(Arc::new), String::new()),
            Err(e) => (None, e),
        };
        done = Some(now);
    }
}

fn make(s: &Settings) -> Result<Option<Song>, String> {
    match s.sound() {
        None | Some([_, ""]) => Ok(None),
        Some([_, file]) if s.recorded => {
            let path = Path::new(file);
            let kind = path.extension().and_then(|e| e.to_str()).unwrap_or_default();
            let f = std::fs::File::open(path).map_err(|e| format!("The recording could not be opened ({e})"))?;
            let long = "is too long";
            let (song, _) = decode::sound(Box::new(f), kind, LONGEST, long, &|| false)
                .map_err(|e| if e == long { format!("The recording is longer than {LONGEST} seconds") } else { format!("The recording {e}") })?;
            finish(song, false).map(Some)
        }
        Some([voice, words]) => {
            let words: String = words.chars().take(MOST).collect();
            let wav = speech::say(&words, voice)?;
            let (song, _) = decode::sound(Box::new(std::io::Cursor::new(wav)), "wav", 60, "is too long", &|| false).map_err(|e| format!("The voice {e}"))?;
            finish(song, true).map(Some)
        }
    }
}

/// Cuts the silence, evens the loudness, and gives a plain voice some echo.
fn finish(mut s: Song, echo: bool) -> Result<Song, String> {
    let loud = |f: &[i16; 2]| f[0].unsigned_abs().max(f[1].unsigned_abs());
    let peak = s.frames.iter().map(loud).max().unwrap_or(0);
    if peak < 100 {
        return Err("There is no sound in it".into());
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

    #[cfg(windows)]
    #[test]
    fn windows_can_say_it() {
        // Nothing is played, only made. Some editions of Windows have no voices.
        if !speech::voices().is_empty() {
            let s = make(&Settings { on: true, ..Default::default() }).unwrap().unwrap();
            assert!((1.0..15.0).contains(&(s.frames.len() as f32 / s.rate as f32)));
        }
    }
}
