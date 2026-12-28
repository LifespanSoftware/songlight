//! The second screen: a picture, GIF or video that loops, and each DJ tag's own while it plays.
#[cfg(feature = "window")]
mod clip;
#[cfg(all(windows, feature = "window"))]
mod video;

use serde::{Deserialize, Serialize};
#[cfg(feature = "window")]
pub use player::*;
#[cfg(feature = "window")]
use std::time::{Duration, Instant};

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub on: bool,
    /// Windows' name for the screen. An ordinary window when empty.
    pub place: Option<String>,
    /// A file in SongLight's own folder, shown when no tag has one of its own.
    pub back: String,
    /// Fill the screen and lose the edges, rather than show the whole picture.
    pub fill: bool,
}

/// Which file a picture was chosen for: a tag's id, or `None` for the one that loops.
pub type Slot = Option<String>;

#[cfg(feature = "window")]
/// A short tag's picture stays at least this long, so people can take it in.
const LEAST: Duration = Duration::from_secs(4);

#[cfg(feature = "window")]
/// Decides what to show as tags come and go.
#[derive(Default)]
struct Turn {
    tag: Option<(String, Instant)>,
}

#[cfg(feature = "window")]
impl Turn {
    /// The file to show now. `picture` finds a tag's own.
    fn pick(&mut self, saying: Option<&str>, picture: impl Fn(&str) -> Option<String>, back: &str, now: Instant) -> Option<String> {
        if let Some(id) = saying.filter(|id| picture(id).is_some()) {
            if self.tag.as_ref().is_none_or(|t| t.0 != id) {
                self.tag = Some((id.into(), now));
            }
        } else if self.tag.as_ref().is_some_and(|t| now.saturating_duration_since(t.1) >= LEAST) {
            self.tag = None;
        }
        self.tag.as_ref().and_then(|t| picture(&t.0)).or_else(|| Some(back.to_string()).filter(|b| !b.is_empty()))
    }
}

#[cfg(feature = "window")]
mod player {
    use super::{clip::Clip, Slot, Turn};
    use crate::{lock, model::Config, Shared};
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    /// One picture, ready to draw.
    pub struct Frame {
        pub size: [usize; 2],
        /// Red, green, blue and 255 for each dot, from the top left.
        pub dots: Vec<u8>,
        /// When to show it, from the start and counting every loop.
        pub at: Duration,
    }

    #[derive(Clone, PartialEq, Debug)]
    pub struct Monitor {
        /// Windows' name for it, such as `\\.\DISPLAY2`.
        pub id: String,
        /// Its place in Windows' list.
        pub index: usize,
        pub size: [i32; 2],
        pub main: bool,
    }

    #[derive(Default)]
    pub struct State {
        /// Counts up with each new frame.
        pub count: u64,
        pub frame: Option<Arc<Frame>>,
        pub problem: String,
        pub monitors: Vec<Monitor>,
        /// Files just copied in, for the window to keep.
        pub added: Vec<(Slot, String)>,
        pub refused: String,
        pub copying: bool,
        /// Tells the window there is something new to draw.
        pub wake: Option<Arc<dyn Fn() + Send + Sync>>,
    }

    #[cfg(windows)]
    pub const KINDS: &str = "*.gif;*.mp4;*.mov;*.m4v;*.wmv;*.avi;*.mkv;*.webm;*.png;*.jpg;*.jpeg";
    /// Bigger files are nearly always whole films.
    const MOST: u64 = 1 << 30;

    fn folder() -> PathBuf {
        Config::path().with_file_name("screen")
    }

    /// Loops whatever should be showing. Does nothing while the second screen is off.
    pub fn run(shared: Arc<Shared>) {
        let cfg = lock(&shared.cfg).clone();
        tidy(&folder(), &cfg);
        let (mut turn, mut playing): (_, Option<(String, Clip, Instant)>) = (Turn::default(), None);
        let (mut bad, mut looked): (Option<String>, Option<Instant>) = (None, None);
        while !shared.stopping() {
            if looked.is_none_or(|l| l.elapsed() > Duration::from_secs(2)) {
                looked = Some(Instant::now());
                let found = monitors();
                lock(&shared.screen).monitors = found;
            }
            let want = wanted(&shared, &mut turn);
            stay_awake(want.is_some());
            let Some(want) = want else {
                (playing, bad) = (None, None);
                show(&shared, None, String::new());
                std::thread::sleep(Duration::from_millis(60));
                continue;
            };
            if bad.as_ref() == Some(&want) {
                std::thread::sleep(Duration::from_millis(60));
                continue;
            }
            if playing.as_ref().is_none_or(|p| p.0 != want) {
                playing = None;
                match Clip::open(&folder().join(&want)) {
                    Ok(c) => (playing, bad) = (Some((want.clone(), c, Instant::now())), None),
                    Err(e) => {
                        show(&shared, None, format!("{want} {e}"));
                        bad = Some(want);
                        continue;
                    }
                }
            }
            let (_, clip, start) = playing.as_mut().unwrap();
            match clip.next() {
                Ok(Some(f)) => {
                    let due = *start + f.at;
                    let now = Instant::now();
                    if now > due + Duration::from_millis(200) {
                        // Too slow to keep up, so carry on from here rather than race.
                        *start += now - due;
                    }
                    // Wait in short steps, so a tag's picture can cut in.
                    let mut cut = false;
                    while Instant::now() < due && !cut && !shared.stopping() {
                        std::thread::sleep((due - Instant::now()).min(Duration::from_millis(50)));
                        cut = wanted(&shared, &mut turn).as_ref() != Some(&want);
                    }
                    if !cut {
                        show(&shared, Some(Arc::new(f)), String::new());
                    }
                }
                // A still picture has only one frame.
                Ok(None) => std::thread::sleep(Duration::from_millis(60)),
                Err(e) => {
                    show(&shared, None, format!("{want} {e}"));
                    (playing, bad) = (None, Some(want));
                }
            }
        }
        stay_awake(false);
    }

    /// The file that should be showing now, if any.
    fn wanted(shared: &Shared, turn: &mut Turn) -> Option<String> {
        let saying = lock(&shared.dj).saying.clone();
        let cfg = lock(&shared.cfg);
        let picture = |id: &str| cfg.dj.tag.pictures.get(id).cloned();
        cfg.screen.on.then(|| turn.pick(saying.as_deref(), picture, &cfg.screen.back, Instant::now())).flatten()
    }

    fn show(shared: &Shared, frame: Option<Arc<Frame>>, problem: String) {
        let mut s = lock(&shared.screen);
        if frame.is_none() && s.frame.is_none() && s.problem == problem {
            return;
        }
        (s.frame, s.problem) = (frame, problem);
        s.count += 1;
        if let Some(wake) = s.wake.clone() {
            drop(s);
            wake();
        }
    }

    /// Checks a file and copies it in, away from the window because videos can be big.
    pub fn add(shared: &Arc<Shared>, slot: Slot, file: PathBuf) {
        let shared = shared.clone();
        lock(&shared.screen).copying = true;
        std::thread::spawn(move || {
            let made = copy_in(&file, &folder());
            let mut s = lock(&shared.screen);
            s.copying = false;
            s.refused.clear();
            match made {
                Ok(name) => s.added.push((slot, name)),
                Err(e) => s.refused = format!("{} {e}", file.file_name().unwrap_or_default().to_string_lossy()),
            }
        });
    }

    fn copy_in(file: &Path, folder: &Path) -> Result<String, String> {
        let size = std::fs::metadata(file).map_err(|_| "could not be opened")?.len();
        if size > MOST {
            return Err("is bigger than 1 GB. Use a shorter clip".into());
        }
        Clip::open(file)?.next()?;
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        // Never write over one that is already there.
        let (stem, kind) = name.rsplit_once('.').unwrap_or((&name, ""));
        let free = (1..).map(|n| if n == 1 { name.clone() } else { format!("{stem} {n}.{kind}") }).find(|n| !folder.join(n).exists()).unwrap();
        std::fs::copy(file, folder.join(&free)).map_err(|e| {
            let _ = std::fs::remove_file(folder.join(&free));
            format!("could not be copied ({e})")
        })?;
        Ok(free)
    }

    /// Deletes copies nothing uses. Done at the start, when none can be open.
    fn tidy(folder: &Path, cfg: &Config) {
        let used: Vec<&String> = cfg.dj.tag.pictures.values().chain([&cfg.screen.back]).filter(|n| !n.is_empty()).collect();
        // With none at all, settings may have been lost, and the copies may still be wanted.
        if used.is_empty() {
            return;
        }
        for f in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            if !used.iter().any(|u| f.file_name() == u.as_str()) {
                let _ = std::fs::remove_file(f.path());
            }
        }
    }

    #[cfg(windows)]
    fn monitors() -> Vec<Monitor> {
        use windows::core::BOOL;
        use windows::Win32::Foundation::{LPARAM, RECT};
        use windows::Win32::Graphics::Gdi::*;
        unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
            let out = &mut *(out.0 as *mut Vec<Monitor>);
            let mut i = MONITORINFOEXW::default();
            i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            let known = GetMonitorInfoW(m, &mut i as *mut _ as *mut MONITORINFO).as_bool();
            let r = i.monitorInfo.rcMonitor;
            let end = i.szDevice.iter().position(|c| *c == 0).unwrap_or(0);
            let id = if known { String::from_utf16_lossy(&i.szDevice[..end]) } else { String::new() };
            // One is main when its MONITORINFOF_PRIMARY flag is set.
            out.push(Monitor { id, index: out.len(), size: [r.right - r.left, r.bottom - r.top], main: i.monitorInfo.dwFlags & 1 != 0 });
            true.into()
        }
        let mut out: Vec<Monitor> = vec![];
        let _ = unsafe { EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut out as *mut _ as isize)) };
        out
    }
    #[cfg(not(windows))]
    fn monitors() -> Vec<Monitor> {
        vec![]
    }

    /// Stops Windows turning the screens off while something is showing.
    #[cfg(windows)]
    fn stay_awake(on: bool) {
        use windows::Win32::System::Power::*;
        unsafe { SetThreadExecutionState(if on { ES_CONTINUOUS | ES_DISPLAY_REQUIRED } else { ES_CONTINUOUS }) };
    }
    #[cfg(not(windows))]
    fn stay_awake(_: bool) {}

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn files_are_checked_copied_and_tidied() {
            let dir = std::env::temp_dir().join(format!("songlight-screen-{}", std::process::id()));
            let kept = dir.join("screen");
            std::fs::create_dir_all(&dir).unwrap();
            let png = dir.join("Logo.png");
            image::RgbaImage::from_pixel(4, 3, image::Rgba([255, 0, 0, 128])).save(&png).unwrap();
            std::fs::write(dir.join("bad.gif"), b"nothing").unwrap();
            assert_eq!(copy_in(&png, &kept).unwrap(), "Logo.png");
            assert_eq!(copy_in(&png, &kept).unwrap(), "Logo 2.png");
            assert!(copy_in(&dir.join("bad.gif"), &kept).is_err() && copy_in(&dir.join("gone.gif"), &kept).is_err());
            let mut c = Clip::open(&kept.join("Logo.png")).unwrap();
            let f = c.next().unwrap().unwrap();
            assert_eq!((f.size, &f.dots[..4]), ([4, 3], &[128, 0, 0, 255][..]), "see-through parts go dark");
            assert!(c.next().unwrap().is_none());

            let left = || std::fs::read_dir(&kept).unwrap().count();
            tidy(&kept, &Config::default());
            assert_eq!(left(), 2, "nothing goes when settings may have been lost");
            let mut cfg = Config::default();
            cfg.dj.tag.pictures.insert("file:a".into(), "Logo 2.png".into());
            tidy(&kept, &cfg);
            assert!(left() == 1 && kept.join("Logo 2.png").exists());
            std::fs::remove_dir_all(dir).unwrap();
        }
    }
}

#[cfg(all(test, feature = "window"))]
mod tests {
    use super::*;

    #[test]
    fn a_tags_picture_cuts_in_and_then_the_loop_comes_back() {
        let mut t = Turn::default();
        let start = Instant::now();
        let mut at = |saying, seconds: f32| {
            let own = |id: &str| (id != "plain").then(|| format!("{id}.gif"));
            t.pick(saying, own, "loop.mp4", start + Duration::from_secs_f32(seconds)).unwrap()
        };
        assert_eq!(at(None, 0.0), "loop.mp4");
        assert_eq!(at(Some("plain"), 1.0), "loop.mp4", "a tag with no picture leaves the loop alone");
        assert_eq!(at(Some("horn"), 2.0), "horn.gif");
        assert_eq!(at(None, 3.0), "horn.gif", "a short one stays a little longer");
        assert_eq!(at(Some("siren"), 3.5), "siren.gif", "another takes over at once");
        assert_eq!(at(Some("siren"), 20.0), "siren.gif", "a long one stays to its end");
        assert_eq!(at(None, 20.1), "loop.mp4");
        assert_eq!(Turn::default().pick(None, |_| None, "", start), None);
    }
}
