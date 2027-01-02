pub mod audio;
pub mod devices;
pub mod dj;
pub mod dmx;
pub mod engine;
pub mod guard;
pub mod host;
pub mod jellyfin;
pub mod late;
pub mod model;
pub mod music;
pub mod own;
pub mod palette;
pub mod remote;
pub mod report;
pub mod screen;
pub mod shows;
pub mod spotify;
pub mod tiles;
pub mod update;
pub mod web;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// State shared between the window and the background threads.
pub struct Shared {
    pub cfg: Mutex<model::Config>,
    pub music: Mutex<music::MusicState>,
    pub audio: Mutex<audio::AudioState>,
    pub live: Mutex<Live>,
    pub blackout: AtomicBool,
    pub stop: AtomicBool,
    pub update: Mutex<update::State>,
    pub remote: Mutex<remote::Remote>,
    pub devices: Mutex<devices::Found>,
    pub dj: Mutex<dj::Dj>,
    pub tag: Mutex<dj::tag::State>,
    #[cfg(feature = "window")]
    pub screen: Mutex<screen::State>,
    /// Buttons pressed for the music player.
    pub controls: Mutex<Vec<music::Control>>,
    pub spotify: Mutex<spotify::State>,
    pub host: Mutex<host::State>,
    pub jellyfin: Mutex<jellyfin::State>,
    pub report: Mutex<report::Phase>,
    /// Light being identified, and when that started.
    pub test: Mutex<Option<(usize, Instant)>>,
}

#[derive(Default, Clone)]
pub struct Live {
    pub looks: Vec<engine::Look>,
    pub effect: Option<model::Effect>,
    pub output: dmx::Status,
}

/// Lock that keeps working even if another thread panicked while holding it.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Shared {
    pub fn new(cfg: model::Config) -> Arc<Self> {
        Arc::new(Shared {
            cfg: Mutex::new(cfg),
            music: Default::default(),
            audio: Default::default(),
            live: Default::default(),
            blackout: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            update: Default::default(),
            remote: Default::default(),
            devices: Default::default(),
            dj: Default::default(),
            tag: Default::default(),
            #[cfg(feature = "window")]
            screen: Default::default(),
            controls: Default::default(),
            spotify: Default::default(),
            host: Default::default(),
            jellyfin: Default::default(),
            report: Default::default(),
            test: Mutex::new(None),
        })
    }
    /// Presses play, pause or skip on the DJ if it's on, otherwise on the music player.
    pub fn control(&self, c: music::Control) {
        let mut d = lock(&self.dj);
        if d.on {
            match c {
                music::Control::PlayPause => d.asks.push(dj::Ask::Pause),
                music::Control::Next => d.asks.push(dj::Ask::Skip),
                music::Control::Previous => {}
            }
        } else {
            lock(&self.controls).push(c);
        }
    }

    /// What the DJ is doing, for the window and phones.
    pub fn dj_view(&self, cfg: &dj::Settings) -> dj::View {
        // Spotify's rules don't allow its music to overlap with anything else.
        let spotify = lock(&self.music).track.as_ref().is_some_and(|t| t.playing && t.player == "Spotify");
        let tags = lock(&self.tag).sounds.iter().map(|s| (s.id.clone(), s.name.clone(), cfg.tag.colour(&s.id))).collect();
        lock(&self.dj).view(cfg, spotify, tags)
    }

    /// The beat comes from a phone's microphone, which hears the speakers just as people do.
    pub fn heard_in_the_room(&self) -> bool {
        lock(&self.dj).now.is_none() && lock(&self.remote).hears()
    }

    /// The song and sound the lights follow now, from the DJ, a phone or this PC.
    pub fn now(&self) -> (music::MusicState, audio::AudioState) {
        let (m, a) = (lock(&self.music).clone(), lock(&self.audio).clone());
        let (m, a) = lock(&self.remote).choose(m, a);
        lock(&self.dj).follow(m, a)
    }
    pub fn stopping(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

/// Works out the lights and sends them, about 40 times a second.
pub fn run_output(shared: Arc<Shared>) {
    let mut engine = engine::Engine::default();
    let mut sender = dmx::Sender::default();
    let mut late = late::Late::default();
    let frame = Duration::from_millis(25);
    let mut last = Instant::now();
    while !shared.stopping() {
        let start = Instant::now();
        let dt = (start - last).as_secs_f32().min(0.25);
        last = start;
        let cfg = lock(&shared.cfg).clone();
        let (music, audio) = shared.now();
        let wait = if shared.heard_in_the_room() { 0 } else { cfg.delay };
        let (track, audio) = late.pass(start, (music.track, audio), wait);
        let test = {
            let mut t = lock(&shared.test);
            if t.is_some_and(|(_, at)| at.elapsed() > Duration::from_millis(1500)) {
                *t = None;
            }
            t.map(|(i, _)| i)
        };
        let blackout = shared.blackout.load(Ordering::Relaxed);
        let looks = engine.step(dt, &cfg, track.as_ref(), &audio, blackout, test);
        let from_pc = lock(&shared.host).from_pc();
        let status = sender.send(&cfg.output, &from_pc.unwrap_or_else(|| engine::render_aimed(&cfg.lights, &looks, engine.aim())));
        *lock(&shared.live) = Live { looks, effect: engine.current_effect(), output: status };
        if let Some(rest) = frame.checked_sub(start.elapsed()) {
            std::thread::sleep(rest);
        }
    }
    // Leave the lights off rather than frozen on the last colour.
    let output = lock(&shared.cfg).output.clone();
    for _ in 0..3 {
        sender.send(&output, &[0; 512]);
        std::thread::sleep(frame);
    }
}

/// A Windows error in words, or its code when Windows has no words for it.
#[cfg(windows)]
pub(crate) fn why(e: &windows::core::Error) -> String {
    let text = e.message();
    if text.trim().is_empty() { format!("error {:08X}", e.code().0) } else { text }
}
