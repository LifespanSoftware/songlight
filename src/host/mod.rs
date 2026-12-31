//! SongLight Box: runs the lights on a small computer with no screen, such as a Raspberry
//! Pi. People set it up from a web page, then use the phone app. While SongLight on a PC
//! sends it Art-Net, the PC runs the lights.
pub mod web;
pub mod wifi;

use crate::model::{Config, OutputKind};
use crate::{lock, remote, Shared};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

const ARTNET: u16 = 6454;
/// Art-Net programs repeat themselves at least every four seconds, even when nothing changes.
const QUIET: Duration = Duration::from_secs(5);

#[derive(Default)]
pub struct State {
    /// This is a box, not the app on a PC.
    pub on: bool,
    /// Where its setup page is.
    pub web_port: u16,
    /// What a PC last sent, and when.
    heard: Option<(Instant, [u8; 512])>,
    pub wifi: wifi::State,
    /// Somebody last used the setup page.
    pub used: Option<Instant>,
}

impl State {
    /// What a PC wants the lights to do now, if one is running them.
    pub fn from_pc(&self) -> Option<[u8; 512]> {
        self.heard.filter(|h| h.0.elapsed() < QUIET).map(|h| h.1)
    }
}

/// Runs everything until told to stop.
pub fn run(shared: Arc<Shared>, web_port: u16, own_wifi: bool) {
    {
        let mut h = lock(&shared.host);
        (h.on, h.web_port) = (true, web_port);
        lock(&shared.cfg).phones.on = true;
    }
    let output = {
        let s = shared.clone();
        std::thread::spawn(move || crate::run_output(s))
    };
    let start = |f: fn(Arc<Shared>)| {
        let s = shared.clone();
        std::thread::spawn(move || f(s));
    };
    start(remote::run);
    start(crate::devices::run);
    start(|s| listen(s, ARTNET));
    start(web::run);
    start(crate::report::watch);
    if own_wifi {
        start(wifi::run);
    }
    let mut saved = lock(&shared.cfg).clone();
    while !shared.stopping() {
        std::thread::sleep(Duration::from_millis(500));
        use_adapter(&shared);
        // Someone forgot the PIN.
        if std::fs::remove_file(reset_file()).is_ok() {
            lock(&shared.cfg).lock = Default::default();
            println!("The PIN was removed. The next person to open the setup page chooses a new one.");
        }
        let cfg = lock(&shared.cfg).clone();
        if cfg != saved {
            match cfg.save() {
                Ok(()) => saved = cfg,
                Err(e) => {
                    let e = format!("Settings could not be saved ({e})");
                    eprintln!("{e}");
                    crate::report::note("Settings", &e);
                }
            }
        }
    }
    let _ = output.join();
}

pub fn reset_file() -> PathBuf {
    Config::path().with_file_name("reset-pin")
}

/// With only one DMX adapter plugged in there is nothing to ask, so it's used by itself.
fn use_adapter(shared: &Shared) {
    let now = lock(&shared.cfg).output.clone();
    let mut d = lock(&shared.devices);
    if let Some(mut a) = d.take_answer() {
        a.universe = now.universe;
        println!("Using the adapter on {}", a.port);
        lock(&shared.cfg).output = a;
        return;
    }
    let here = matches!(now.kind, OutputKind::OpenDmx | OutputKind::DmxPro) && d.ports.iter().any(|p| p.id == now.port);
    let likely: Vec<_> = d.ports.iter().filter(|p| p.likely).map(|p| p.id.clone()).collect();
    if let ([one], false, None) = (&likely[..], here, d.checking()) {
        d.choose(one);
    }
}

/// Plays what SongLight on a PC sends, and says who this is when it searches.
fn listen(shared: Arc<Shared>, port: u16) {
    let mut told = false;
    while !shared.stopping() {
        match UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port)) {
            Ok(sock) => {
                let _ = sock.set_read_timeout(Some(Duration::from_millis(300)));
                let mut buf = [0u8; 1500];
                while !shared.stopping() {
                    if let Ok((n, from)) = sock.recv_from(&mut buf) {
                        hear(&shared, &sock, &buf[..n], from);
                    }
                }
            }
            Err(e) if !told => {
                eprintln!("A PC can't run these lights, because something else is using Art-Net here ({e})");
                crate::report::note("Art-Net", &format!("A PC can't run these lights ({e})"));
                told = true;
            }
            Err(_) => {}
        }
        std::thread::sleep(Duration::from_secs(5));
    }
}

fn hear(shared: &Shared, sock: &UdpSocket, p: &[u8], from: SocketAddr) {
    if !remote::nearby(&from) || !p.starts_with(b"Art-Net\0") || p.len() < 12 {
        return;
    }
    let universe = lock(&shared.cfg).output.universe & 0x7FFF;
    match u16::from_le_bytes([p[8], p[9]]) {
        0x2000 => {
            let _ = sock.send_to(&reply(universe, address_facing(from)), from);
        }
        0x5000 if p.len() > 18 && u16::from_le_bytes([p[14], p[15]]) == universe => {
            let len = (u16::from_be_bytes([p[16], p[17]]) as usize).min(p.len() - 18).min(512);
            let mut data = [0; 512];
            data[..len].copy_from_slice(&p[18..18 + len]);
            let mut h = lock(&shared.host);
            let was = h.from_pc().is_some();
            h.heard = Some((Instant::now(), data));
            drop(h);
            if !was {
                println!("A PC is running the lights");
                // When it leaves they stay dark, as people expect, until someone uses the phone.
                shared.blackout.store(true, Ordering::Relaxed);
            }
        }
        _ => {}
    }
}

/// This box's address as `to` sees it.
fn address_facing(to: SocketAddr) -> Ipv4Addr {
    let find = || {
        let s = UdpSocket::bind("0.0.0.0:0").ok()?;
        s.connect(to).ok()?;
        s.local_addr().ok()
    };
    match find().map(|a| a.ip()) {
        Some(IpAddr::V4(ip)) => ip,
        _ => Ipv4Addr::UNSPECIFIED,
    }
}

/// An Art-Net box's description of itself, with one socket that sends DMX out.
fn reply(universe: u16, ip: Ipv4Addr) -> [u8; 239] {
    let mut p = [0; 239];
    let mut put = |at: usize, b: &[u8]| p[at..at + b.len()].copy_from_slice(b);
    let name = remote::pc_name();
    let fit = |most: usize| name.bytes().filter(|b| b.is_ascii_graphic() || *b == b' ').take(most).collect::<Vec<_>>();
    put(0, b"Art-Net\0\x00\x21");
    put(10, &ip.octets());
    put(14, &ARTNET.to_le_bytes());
    put(18, &[(universe >> 8) as u8 & 0x7F, (universe >> 4) as u8 & 0x0F]);
    put(26, &fit(17));
    put(44, &fit(63));
    put(108, b"#0001 [0000] Ready");
    put(173, &[1, 0x80]);
    put(182, &[0x80]);
    put(190, &[universe as u8 & 0x0F]);
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::tests::plug_in;

    #[test]
    fn a_pc_finds_it_and_runs_its_lights() {
        let shared = Shared::new(Config::default());
        lock(&shared.cfg).output.universe = 0x123;
        let s = shared.clone();
        std::thread::spawn(move || listen(s, 47931));
        std::thread::sleep(Duration::from_millis(200));
        let to: SocketAddr = "127.0.0.1:47931".parse().unwrap();

        let mut found = vec![];
        crate::devices::search_on("127.0.0.1:0".parse().unwrap(), to, Duration::from_millis(400), |b| found.push(b)).unwrap();
        assert_eq!((found[0].host.as_str(), found[0].universe), ("127.0.0.1", 0x123));

        let pc = UdpSocket::bind("127.0.0.1:0").unwrap();
        let mut data = [0; 512];
        (data[0], data[511]) = (200, 7);
        pc.send_to(&crate::dmx::artnet_packet(&data, 9, 1), to).unwrap();
        pc.send_to(b"Art-Net\0\x00\x50", to).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert!(lock(&shared.host).from_pc().is_none(), "meant for another box, or cut short");
        pc.send_to(&crate::dmx::artnet_packet(&data, 0x123, 1), to).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(lock(&shared.host).from_pc(), Some(data));
        assert!(shared.blackout.load(Ordering::Relaxed), "dark once the PC leaves");
        lock(&shared.host).heard = Some((Instant::now() - Duration::from_secs(6), data));
        assert!(lock(&shared.host).from_pc().is_none());
        shared.stop.store(true, Ordering::Relaxed);
    }

    #[test]
    fn the_only_adapter_is_used_without_asking() {
        let shared = Shared::new(Config::default());
        plug_in(&shared, &["/dev/ttyUSB0", "/dev/ttyUSB1"]);
        use_adapter(&shared);
        assert_eq!(lock(&shared.devices).checking(), None, "two, so somebody has to choose");
        plug_in(&shared, &["/dev/ttyUSB1"]);
        use_adapter(&shared);
        assert_eq!(lock(&shared.devices).checking(), Some("/dev/ttyUSB1"));
        // Already chosen and still there.
        let shared = Shared::new(Config::default());
        lock(&shared.cfg).output = crate::model::Output { kind: OutputKind::OpenDmx, port: "/dev/ttyUSB0".into(), ..Default::default() };
        plug_in(&shared, &["/dev/ttyUSB0"]);
        use_adapter(&shared);
        assert_eq!(lock(&shared.devices).checking(), None);
        // Pulled out, and back under another name.
        plug_in(&shared, &["/dev/ttyUSB1"]);
        use_adapter(&shared);
        assert_eq!(lock(&shared.devices).checking(), Some("/dev/ttyUSB1"));
    }
}
