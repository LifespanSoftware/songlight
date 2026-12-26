//! Finds out which song is playing, from the media controls built into Windows.
use crate::model::Rgb;
use std::sync::Arc;

#[derive(Clone, Default)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub from_spotify: bool,
    pub palette: Vec<Rgb>,
    pub cover: Option<Arc<image::RgbaImage>>,
    /// Goes up whenever the cover changes, so the window knows to redraw it.
    pub cover_id: u64,
}

impl Track {
    pub fn key(&self) -> String {
        format!("{}|{}", self.artist, self.title)
    }
}

#[derive(Clone, Default)]
pub struct MusicState {
    pub track: Option<Track>,
    pub problem: String,
}

/// Decodes cover art and works out the song's colours.
pub fn read_cover(bytes: &[u8], from_spotify: bool) -> Option<(image::RgbaImage, Option<Vec<Rgb>>)> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let img = crate::palette::crop_cover(img, from_spotify);
    let small = image::imageops::thumbnail(&img, 160, 160);
    let colours = crate::palette::from_pixels(small.pixels().map(|p| p.0));
    Some((small, colours))
}

#[cfg(windows)]
pub use win::run;

#[cfg(windows)]
mod win {
    use super::*;
    use crate::{lock, palette, Shared};
    use std::time::{Duration, Instant};
    use windows::Media::Control::*;
    use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

    pub fn run(shared: Arc<Shared>) {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let mut reader = Reader::default();
        while !shared.stopping() {
            let only = lock(&shared.cfg).only_spotify;
            let result = reader.poll(only);
            {
                let mut m = lock(&shared.music);
                match result {
                    Ok(t) => *m = MusicState { track: t, problem: String::new() },
                    Err(e) => {
                        reader.manager = None;
                        m.track = None;
                        m.problem = format!("Can't read the current song from Windows ({})", crate::why(&e));
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(400));
        }
    }

    #[derive(Default)]
    struct Reader {
        manager: Option<GlobalSystemMediaTransportControlsSessionManager>,
        track: Track,
        changed: Option<Instant>,
        bytes: Vec<u8>,
    }

    impl Reader {
        fn poll(&mut self, only_spotify: bool) -> windows::core::Result<Option<Track>> {
            if self.manager.is_none() {
                self.manager = Some(GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.join()?);
            }
            let manager = self.manager.as_ref().unwrap();
            let is_spotify = |s: &GlobalSystemMediaTransportControlsSession| {
                s.SourceAppUserModelId().is_ok_and(|id| id.to_string().to_lowercase().contains("spotify"))
            };
            let spotify = manager.GetSessions()?.into_iter().find(|s| is_spotify(s));
            let from_spotify = spotify.is_some();
            let session = match spotify {
                Some(s) => s,
                None if only_spotify => return Ok(None),
                // An error here only means that nothing is playing.
                None => match manager.GetCurrentSession() {
                    Ok(s) => s,
                    Err(_) => return Ok(None),
                },
            };
            // A player that is just closing or starting can fail to answer; try again next time.
            let Ok(info) = session.TryGetMediaPropertiesAsync().and_then(|a| a.join()) else { return Ok(None) };
            let title = info.Title().unwrap_or_default().to_string();
            let artist = info.Artist().unwrap_or_default().to_string();
            if title.is_empty() {
                return Ok(None);
            }
            let playing = session
                .GetPlaybackInfo()
                .and_then(|p| p.PlaybackStatus())
                .is_ok_and(|s| s == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing);

            if title != self.track.title || artist != self.track.artist {
                self.track.title = title;
                self.track.artist = artist;
                self.track.palette = palette::from_name(&self.track.key());
                self.track.cover = None;
                self.track.cover_id += 1;
                self.changed = Some(Instant::now());
                self.bytes.clear();
            }
            self.track.playing = playing;
            self.track.from_spotify = from_spotify;

            // The picture often arrives a moment after the title, so keep looking for a while.
            if self.changed.is_some_and(|t| t.elapsed() < Duration::from_secs(8)) {
                if let Some(bytes) = info.Thumbnail().ok().and_then(|t| read_stream(&t).ok()) {
                    if !bytes.is_empty() && bytes != self.bytes {
                        if let Some((img, colours)) = read_cover(&bytes, from_spotify) {
                            self.track.cover = Some(Arc::new(img));
                            self.track.cover_id += 1;
                            self.track.palette = colours.unwrap_or_else(|| palette::from_name(&self.track.key()));
                        }
                        self.bytes = bytes;
                    }
                }
            }
            Ok(Some(self.track.clone()))
        }
    }

    fn read_stream(r: &IRandomAccessStreamReference) -> windows::core::Result<Vec<u8>> {
        let stream = r.OpenReadAsync()?.join()?;
        let size = stream.Size()?.min(20_000_000) as u32;
        let reader = DataReader::CreateDataReader(&stream)?;
        let got = reader.LoadAsync(size)?.join()?;
        let mut buf = vec![0; got as usize];
        reader.ReadBytes(&mut buf)?;
        let _ = reader.Close();
        Ok(buf)
    }
}
