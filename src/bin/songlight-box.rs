//! SongLight Box: see src/host/mod.rs.
use songlight::{host, model::Config, Shared};
use std::sync::atomic::{AtomicBool, Ordering};

static STOP: AtomicBool = AtomicBool::new(false);

#[cfg(unix)]
fn stop_politely() {
    extern "C" fn stop(_: libc::c_int) {
        STOP.store(true, Ordering::Relaxed);
    }
    for s in [libc::SIGTERM, libc::SIGINT] {
        // SAFETY: the handler only sets a flag.
        unsafe { libc::signal(s, stop as extern "C" fn(libc::c_int) as libc::sighandler_t) };
    }
}
#[cfg(not(unix))]
fn stop_politely() {}

fn main() {
    // Where the installer keeps the settings, for commands typed by hand.
    if std::env::var_os("APPDATA").is_none() && std::path::Path::new("/var/lib/SongLight").is_dir() {
        std::env::set_var("APPDATA", "/var/lib");
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (port, own_wifi) = match args[..] {
        [] => (80, false),
        ["--wifi"] => (80, true),
        ["--port", p] if p.parse::<u16>().is_ok() => (p.parse().unwrap(), false),
        ["version"] => return println!("{}", env!("CARGO_PKG_VERSION")),
        ["licences"] => return print!("{}", include_str!("../../THIRD_PARTY_LICENSES.txt")),
        ["reset-pin"] => match std::fs::write(host::reset_file(), "") {
            Ok(()) => return println!("Done. Open the setup page to choose a new PIN."),
            Err(e) => return eprintln!("Could not remove the PIN ({e})"),
        },
        _ => return eprintln!("Usage: songlight-box [--port 80 | --wifi | reset-pin | version | licences]"),
    };
    songlight::report::catch_crashes();
    stop_politely();
    let shared = Shared::new(Config::load());
    println!("SongLight Box {} has started", env!("CARGO_PKG_VERSION"));
    {
        let s = shared.clone();
        std::thread::spawn(move || {
            while !STOP.load(Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            s.stop.store(true, Ordering::Relaxed);
        });
    }
    host::run(shared, port, own_wifi);
}
