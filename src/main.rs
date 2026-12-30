#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ui;

use eframe::egui;
use songlight::{model::Config, Shared};
use std::sync::atomic::Ordering;

fn main() {
    songlight::report::catch_crashes();
    let shared = Shared::new(Config::load());
    let output = {
        let s = shared.clone();
        std::thread::spawn(move || songlight::run_output(s))
    };
    {
        let s = shared.clone();
        std::thread::spawn(move || songlight::remote::run(s));
    }
    {
        let s = shared.clone();
        std::thread::spawn(move || songlight::devices::run(s));
        let s = shared.clone();
        std::thread::spawn(move || songlight::dj::listen(s));
        let s = shared.clone();
        std::thread::spawn(move || songlight::dj::tag::run(s));
        let s = shared.clone();
        std::thread::spawn(move || songlight::dj::run(s));
        let s = shared.clone();
        std::thread::spawn(move || songlight::screen::run(s));
        let s = shared.clone();
        std::thread::spawn(move || songlight::jellyfin::remote::run(s));
        let s = shared.clone();
        std::thread::spawn(move || songlight::jellyfin::library::run(s));
    }
    {
        let s = shared.clone();
        std::thread::spawn(move || songlight::report::watch(s));
    }
    #[cfg(windows)]
    {
        let s = shared.clone();
        std::thread::spawn(move || songlight::audio::run(s));
        let s = shared.clone();
        std::thread::spawn(move || songlight::music::run(s));
        let s = shared.clone();
        std::thread::spawn(move || songlight::update::run(s));
    }
    #[cfg(not(windows))]
    ui::demo(shared.clone());

    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap_or_default();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("SongLight")
            .with_inner_size([1060.0, 760.0])
            .with_min_inner_size([820.0, 620.0])
            .with_icon(icon),
        ..Default::default()
    };
    let s = shared.clone();
    let result = eframe::run_native("SongLight", options, Box::new(move |cc| Ok(Box::new(ui::App::new(cc, s)))));

    shared.stop.store(true, Ordering::Relaxed);
    let _ = output.join();
    #[cfg(windows)]
    songlight::update::install(&shared);
    if let Err(e) = result {
        songlight::report::note("Window", &e.to_string());
        ui::fatal(&format!("SongLight could not open its window.\n\n{e}\n\nUpdating the graphics driver usually fixes this."));
    }
}
