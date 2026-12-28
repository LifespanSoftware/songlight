//! Runs the lights and the phone connector with no window, for testing the Android app.
//! Prints the state once a second.
use songlight::{lock, model::Config, Shared};
use std::{thread, time::Duration};

fn main() {
    let mut cfg = Config::default();
    cfg.phones.on = true;
    let shared = Shared::new(cfg);
    if std::env::var_os("BOX").is_some() {
        let mut h = lock(&shared.host);
        (h.on, h.web_port) = (true, 8080);
    }
    let s = shared.clone();
    thread::spawn(move || songlight::run_output(s));
    let s = shared.clone();
    thread::spawn(move || songlight::remote::run(s));
    thread::sleep(Duration::from_secs(1));
    lock(&shared.remote).new_code();
    println!("CODE {}", lock(&shared.remote).code.as_ref().unwrap().digits);
    let mut last = String::new();
    loop {
        let cfg = lock(&shared.cfg).clone();
        let (music, audio) = shared.now();
        let phones: Vec<_> = cfg.phones.paired.iter().map(|p| (&p.name, lock(&shared.remote).is_connected(&p.id))).collect();
        let song = music.track.map(|t| format!("{} / {} / {} / playing {} / cover {} / {:?}", t.title, t.artist, t.player, t.playing, t.cover.is_some(), t.palette));
        let now = format!("phones {phones:?} mode {:?} effect {:?} show {} brightness {:.2} colours {:?} blackout {:?} song {song:?} hearing {} beats {} bpm {:?}",
            cfg.mode, cfg.effect, cfg.show, cfg.brightness, cfg.lights.iter().map(|l| l.colour).collect::<Vec<_>>(), shared.blackout, audio.working, audio.beats, audio.bpm.map(|b| b.round()));
        if now != last {
            println!("{now}");
            last = now;
        }
        thread::sleep(Duration::from_millis(500));
    }
}
