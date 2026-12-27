pub mod audio;
pub mod devices;
pub mod dmx;
pub mod engine;
pub mod model;
pub mod music;
pub mod palette;
pub mod remote;
pub mod shows;
pub mod update;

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
            test: Mutex::new(None),
        })
    }
    /// The song and sound the lights follow now, from this PC or a phone.
    pub fn now(&self) -> (music::MusicState, audio::AudioState) {
        let (m, a) = (lock(&self.music).clone(), lock(&self.audio).clone());
        lock(&self.remote).choose(m, a)
    }
    pub fn stopping(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

/// Works out the lights and sends them, about 40 times a second.
pub fn run_output(shared: Arc<Shared>) {
    let mut engine = engine::Engine::default();
    let mut sender = dmx::Sender::default();
    let frame = Duration::from_millis(25);
    let mut last = Instant::now();
    while !shared.stopping() {
        let start = Instant::now();
        let dt = (start - last).as_secs_f32().min(0.25);
        last = start;
        let cfg = lock(&shared.cfg).clone();
        let (music, audio) = shared.now();
        let test = {
            let mut t = lock(&shared.test);
            if t.is_some_and(|(_, at)| at.elapsed() > Duration::from_millis(1500)) {
                *t = None;
            }
            t.map(|(i, _)| i)
        };
        let blackout = shared.blackout.load(Ordering::Relaxed);
        let looks = engine.step(dt, &cfg, music.track.as_ref(), &audio, blackout, test);
        let status = sender.send(&cfg.output, &engine::render(&cfg.lights, &looks));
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
