//! Finds out which song is playing, from the media controls built into Windows.
use crate::model::Rgb;
use crate::model::Follow;
use std::sync::Arc;

#[derive(Clone, Default)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    /// Name of the player it comes from.
    pub player: String,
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
    /// Every player open now.
    pub players: Vec<Player>,
    pub problem: String,
}

/// A music app, or a browser, that Windows knows about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Player {
    /// Windows' own name for the app.
    pub id: String,
    pub name: String,
    pub playing: bool,
    /// Windows thinks this is the one the person is using.
    pub current: bool,
}

pub fn is_spotify(id: &str) -> bool {
    id.to_lowercase().contains("spotify")
}

/// Which player to follow, as a place in the list. `last` is the one followed until now.
pub fn choose(players: &[Player], follow: &Follow, last: &str) -> Option<usize> {
    let find = |f: &dyn Fn(&Player) -> bool| players.iter().position(f);
    let playing = || {
        // Stay with the same player while it plays, so two at once don't make the lights flicker.
        find(&|p| p.playing && p.id == last)
            .or_else(|| find(&|p| p.playing && p.current))
            .or_else(|| find(&|p| p.playing))
            .or_else(|| find(&|p| p.id == last))
            .or_else(|| find(&|p| p.current))
            .or(if players.is_empty() { None } else { Some(0) })
    };
    match follow {
        Follow::SpotifyFirst => find(&|p| is_spotify(&p.id)).or_else(playing),
        Follow::Playing => playing(),
        // Browsers can have several entries, so prefer the one that is playing.
        Follow::Only { id, .. } => find(&|p| p.id == *id && p.playing).or_else(|| find(&|p| p.id == *id)),
    }
}

/// A readable name for an app id such as "Spotify.exe" or "Publisher.App_8wekyb3d8bbwe!App".
pub fn player_name(id: &str) -> String {
    const KNOWN: &[(&str, &str)] = &[
        ("spotify", "Spotify"),
        ("applemusic", "Apple Music"),
        ("itunes", "iTunes"),
        ("tidal", "TIDAL"),
        ("deezer", "Deezer"),
        ("amazonmusic", "Amazon Music"),
        ("amazon music", "Amazon Music"),
        ("youtube", "YouTube Music"),
        ("zunemusic", "Windows Media Player"),
        ("wmplayer", "Windows Media Player"),
        ("mediaplayer", "Media Player"),
        ("vlc", "VLC"),
        ("foobar2000", "foobar2000"),
        ("musicbee", "MusicBee"),
        ("winamp", "Winamp"),
        ("plexamp", "Plexamp"),
        ("chrome", "Google Chrome"),
        ("msedge", "Microsoft Edge"),
        ("microsoftedge", "Microsoft Edge"),
        ("308046b0af4a39cb", "Firefox"),
        ("firefox", "Firefox"),
        ("brave", "Brave"),
        ("opera", "Opera"),
    ];
    let low = id.to_lowercase();
    if let Some((_, name)) = KNOWN.iter().find(|(k, _)| low.contains(k)) {
        return name.to_string();
    }
    let file = id.split('!').next().unwrap_or(id).rsplit(['\\', '/']).next().unwrap_or(id);
    let short = file.trim_end_matches(".exe").split('_').next().unwrap_or(file);
    let short = short.rsplit('.').next().unwrap_or(short);
    if short.is_empty() { "Unknown player".into() } else { short.to_string() }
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

/// Buttons that work on whichever player is being followed.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Control {
    PlayPause,
    Next,
    Previous,
}

/// Opens Spotify itself, at a playlist if one is given. False if it isn't on this PC.
pub fn open_spotify(address: &str) -> bool {
    #[cfg(windows)]
    {
        use windows::core::{w, HSTRING, PCWSTR};
        use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        let r = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(address), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
        r.0 as isize > 32
    }
    #[cfg(not(windows))]
    {
        let _ = address;
        false
    }
}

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
            let follow = lock(&shared.cfg).follow.clone();
            let asked = std::mem::take(&mut *lock(&shared.controls));
            for c in asked {
                reader.control(c);
            }
            let result = reader.poll(&follow);
            {
                let mut m = lock(&shared.music);
                match result {
                    Ok((track, players)) => *m = MusicState { track, players, problem: String::new() },
                    Err(e) => {
                        reader.manager = None;
                        m.track = None;
                        m.players.clear();
                        m.problem = format!("Can't read the current song from Windows ({})", crate::why(&e));
                    }
                }
            }
            // Buttons should feel quick.
            for _ in 0..8 {
                if lock(&shared.controls).is_empty() {
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
        }
    }

    #[derive(Default)]
    struct Reader {
        manager: Option<GlobalSystemMediaTransportControlsSessionManager>,
        track: Track,
        changed: Option<Instant>,
        bytes: Vec<u8>,
        /// The player followed until now.
        last: String,
    }

    impl Reader {
        /// Presses a button on the player being followed.
        fn control(&self, c: Control) -> Option<bool> {
            let sessions = self.manager.as_ref()?.GetSessions().ok()?;
            let s = sessions.into_iter().find(|s| s.SourceAppUserModelId().is_ok_and(|id| id.to_string() == self.last))?;
            let done = match c {
                Control::PlayPause => s.TryTogglePlayPauseAsync(),
                Control::Next => s.TrySkipNextAsync(),
                Control::Previous => s.TrySkipPreviousAsync(),
            };
            done.ok()?.join().ok()
        }

        fn poll(&mut self, follow: &Follow) -> windows::core::Result<(Option<Track>, Vec<Player>)> {
            if self.manager.is_none() {
                self.manager = Some(GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.join()?);
            }
            let manager = self.manager.as_ref().unwrap();
            // An error here only means that nothing is playing.
            let current = manager.GetCurrentSession().and_then(|s| s.SourceAppUserModelId()).unwrap_or_default().to_string();
            let sessions: Vec<_> = manager.GetSessions()?.into_iter().collect();
            let players: Vec<Player> = sessions
                .iter()
                .map(|s| {
                    let id = s.SourceAppUserModelId().unwrap_or_default().to_string();
                    let playing = s
                        .GetPlaybackInfo()
                        .and_then(|p| p.PlaybackStatus())
                        .is_ok_and(|s| s == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing);
                    Player { name: player_name(&id), playing, current: id == current, id }
                })
                .collect();
            let track = choose(&players, follow, &self.last).and_then(|i| {
                self.last = players[i].id.clone();
                self.read(&sessions[i], &players[i])
            });
            Ok((track, players))
        }

        fn read(&mut self, session: &GlobalSystemMediaTransportControlsSession, player: &Player) -> Option<Track> {
            let from_spotify = is_spotify(&player.id);
            // A player that is just closing or starting can fail to answer; try again next time.
            let info = session.TryGetMediaPropertiesAsync().and_then(|a| a.join()).ok()?;
            let title = info.Title().unwrap_or_default().to_string();
            let artist = info.Artist().unwrap_or_default().to_string();
            if title.is_empty() {
                return None;
            }
            if title != self.track.title || artist != self.track.artist {
                self.track.title = title;
                self.track.artist = artist;
                self.track.palette = palette::from_name(&self.track.key());
                self.track.cover = None;
                self.track.cover_id += 1;
                self.changed = Some(Instant::now());
                self.bytes.clear();
            }
            self.track.playing = player.playing;
            self.track.player = player.name.clone();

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
            Some(self.track.clone())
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

#[cfg(test)]
mod tests {
    use super::*;

    fn p(id: &str, playing: bool, current: bool) -> Player {
        Player { id: id.into(), name: player_name(id), playing, current }
    }

    #[test]
    fn follows_the_chosen_player() {
        let all = [p("chrome", true, true), p("Spotify.exe", false, false), p("vlc.exe", true, false)];
        assert_eq!(choose(&all, &Follow::SpotifyFirst, ""), Some(1));
        assert_eq!(choose(&all, &Follow::Playing, ""), Some(0));
        // It stays with VLC while VLC plays, even if Windows prefers Chrome.
        assert_eq!(choose(&all, &Follow::Playing, "vlc.exe"), Some(2));
        let vlc = Follow::Only { id: "vlc.exe".into(), name: "VLC".into() };
        assert_eq!(choose(&all, &vlc, ""), Some(2));
        assert_eq!(choose(&all[..2], &vlc, ""), None);
        // Without Spotify, the default follows whatever is playing.
        assert_eq!(choose(&all[2..], &Follow::SpotifyFirst, ""), Some(0));
        assert_eq!(choose(&[], &Follow::Playing, ""), None);
    }

    #[test]
    fn moves_on_when_a_player_stops() {
        let all = [p("a", false, false), p("b", true, false)];
        assert_eq!(choose(&all, &Follow::Playing, "a"), Some(1));
        let paused = [p("a", false, true), p("b", false, false)];
        assert_eq!(choose(&paused, &Follow::Playing, "b"), Some(1));
    }

    #[test]
    fn player_names_are_readable() {
        for (id, name) in [
            ("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "Spotify"),
            ("AppleInc.AppleMusicWin_nzyj5cx40ttqa!App", "Apple Music"),
            ("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic", "Windows Media Player"),
            ("308046B0AF4A39CB", "Firefox"),
            ("SomePlayer.exe", "SomePlayer"),
            ("Acme.CoolTunes_abc123!App", "CoolTunes"),
            ("", "Unknown player"),
        ] {
            assert_eq!(player_name(id), name);
        }
    }

    #[test]
    fn the_choice_is_saved() {
        let f = Follow::Only { id: "x".into(), name: "X".into() };
        assert_eq!(serde_json::from_str::<Follow>(&serde_json::to_string(&f).unwrap()).unwrap(), f);
        // Settings from 0.1.0 still load.
        let c: crate::model::Config = serde_json::from_str(r#"{"only_spotify":true,"brightness":0.5}"#).unwrap();
        assert_eq!((c.follow, c.brightness), (Follow::SpotifyFirst, 0.5));
    }
}
