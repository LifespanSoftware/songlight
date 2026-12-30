//! Lets phones on the same network control the lights, once paired with a code.
pub mod crypto;

use crate::audio::{AudioState, Detector};
use crate::model::{Config, Effect, Mode, Rgb};
use crate::dj::{plan::Style, Ask};
use crate::late;
use crate::music::{Control, MusicState, Track};
use crate::{dmx, lock, shows, Shared};
use crypto::{hex, unhex, Channel};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const PORT: u16 = 47811;
const CODE_LASTS: Duration = Duration::from_secs(300);
const TRIES: u32 = 5;
const LARGEST: usize = 256 * 1024;
const QUIET: Duration = Duration::from_secs(8);
/// A phone's beat is used for this long after it last sent one.
const HEARD: Duration = Duration::from_secs(2);
static CONNECTIONS: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Phone {
    pub id: String,
    pub name: String,
    key: String,
}

#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Phones {
    pub on: bool,
    /// How phones recognise this PC again.
    pub pc_id: String,
    pub paired: Vec<Phone>,
}

#[derive(Clone)]
pub struct Code {
    pub digits: String,
    until: Instant,
    tries: u32,
}

impl Code {
    pub fn seconds_left(&self) -> u64 {
        self.until.saturating_duration_since(Instant::now()).as_secs()
    }
}

#[derive(Default)]
pub struct Remote {
    pub code: Option<Code>,
    /// Why there is no code any more.
    pub note: String,
    pub problem: String,
    /// Connections open for each paired phone.
    connected: HashMap<String, usize>,
    song: Option<(String, Track)>,
    beat: Option<(String, Instant, AudioState)>,
}

impl Remote {
    pub fn new_code(&mut self) {
        // Reject the uneven top of the range, so every code is equally likely.
        let n = loop {
            let n = u32::from_be_bytes(crypto::random());
            if n < 4_294_000_000 {
                break n % 1_000_000;
            }
        };
        self.code = Some(Code { digits: format!("{n:06}"), until: Instant::now() + CODE_LASTS, tries: 0 });
        self.note.clear();
    }

    pub fn is_connected(&self, id: &str) -> bool {
        self.connected.contains_key(id)
    }

    /// Any phone is connected.
    pub fn anyone(&self) -> bool {
        !self.connected.is_empty()
    }

    /// Uses up one try. Returns the code to test against, if there still is one.
    fn take_try(&mut self) -> Option<String> {
        let c = self.code.as_mut()?;
        if c.seconds_left() == 0 {
            self.code = None;
            self.note = "The code ran out. Make a new one to try again.".into();
            return None;
        }
        c.tries += 1;
        let digits = c.digits.clone();
        if c.tries >= TRIES {
            self.code = None;
            self.note = "Too many tries, so the code was cancelled. Make a new one to try again.".into();
        }
        Some(digits)
    }

    fn forget_music(&mut self, id: &str) {
        if self.song.as_ref().is_some_and(|s| s.0 == id) {
            self.song = None;
        }
        if self.beat.as_ref().is_some_and(|b| b.0 == id) {
            self.beat = None;
        }
    }

    /// The music is playing on a phone, not here.
    pub fn has_song(&self) -> bool {
        self.song.is_some()
    }

    /// A phone's microphone is giving the beat.
    pub fn hears(&self) -> bool {
        self.song.is_some() && self.beat.as_ref().is_some_and(|b| b.1.elapsed() < HEARD)
    }

    /// The song and sound to follow: a phone's while it shares, otherwise this PC's.
    pub fn choose(&self, mut music: MusicState, mut audio: AudioState) -> (MusicState, AudioState) {
        if let Some((_, track)) = &self.song {
            music.track = Some(track.clone());
            music.problem.clear();
            if let Some((_, _, a)) = self.beat.as_ref().filter(|b| b.1.elapsed() < HEARD) {
                audio = a.clone();
            }
        }
        (music, audio)
    }
}

pub fn pc_name() -> String {
    if let Ok(n) = std::env::var("COMPUTERNAME") {
        return n;
    }
    match std::fs::read_to_string("/etc/hostname").unwrap_or_default().trim() {
        "" => "This PC".into(),
        // What a SongLight Box is called until someone renames it.
        "songlight" => "SongLight Box".into(),
        n => n.into(),
    }
}

/// This PC's address on the home network. Nothing is sent to find it.
pub fn local_address() -> Option<IpAddr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect((Ipv4Addr::new(192, 168, 0, 1), 9)).ok()?;
    s.local_addr().ok().map(|a| a.ip()).filter(|a| !a.is_unspecified())
}

/// Only devices on a private network may talk to the app at all.
pub(crate) fn nearby(a: &SocketAddr) -> bool {
    match a.ip() {
        IpAddr::V4(ip) => ip.is_private() || ip.is_loopback() || ip.is_link_local(),
        IpAddr::V6(ip) => ip.is_loopback(),
    }
}

pub fn run(shared: Arc<Shared>) {
    run_on(shared, PORT)
}

pub fn run_on(shared: Arc<Shared>, port: u16) {
    while !shared.stopping() {
        std::thread::sleep(Duration::from_millis(200));
        if !lock(&shared.cfg).phones.on {
            continue;
        }
        if lock(&shared.cfg).phones.pc_id.is_empty() {
            lock(&shared.cfg).phones.pc_id = hex(&crypto::random::<16>());
        }
        let result = serve(&shared, port);
        let mut r = lock(&shared.remote);
        r.code = None;
        r.problem = result.err().map(|e| format!("Phones can't connect ({e})")).unwrap_or_default();
        drop(r);
        std::thread::sleep(Duration::from_secs(1));
    }
}

fn open_for_phones(shared: &Shared) -> bool {
    !shared.stopping() && lock(&shared.cfg).phones.on
}

fn serve(shared: &Arc<Shared>, port: u16) -> std::io::Result<()> {
    let tcp = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port))?;
    tcp.set_nonblocking(true)?;
    let udp = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port))?;
    udp.set_nonblocking(true)?;
    lock(&shared.remote).problem.clear();
    let mut buf = [0u8; 64];
    while open_for_phones(shared) {
        std::thread::sleep(Duration::from_millis(30));
        {
            let mut r = lock(&shared.remote);
            if r.code.as_ref().is_some_and(|c| c.seconds_left() == 0) {
                r.code = None;
                r.note = "The code ran out. Make a new one to try again.".into();
            }
        }
        while let Ok((n, from)) = udp.recv_from(&mut buf) {
            if &buf[..n] == b"SongLight?" && nearby(&from) {
                let id = lock(&shared.cfg).phones.pc_id.clone();
                let answer = format!("SongLight! {port} {id} {}", hex(pc_name().as_bytes()));
                let _ = udp.send_to(answer.as_bytes(), from);
                // Boxes have no screen to show a code on, so say where their setup page is.
                // Older versions of the app skip this.
                let host = lock(&shared.host);
                if host.on {
                    let _ = udp.send_to(format!("SongLight+ {} {id}", host.web_port).as_bytes(), from);
                }
            }
        }
        while let Ok((stream, from)) = tcp.accept() {
            if !nearby(&from) || CONNECTIONS.load(Ordering::Relaxed) >= 16 {
                continue;
            }
            CONNECTIONS.fetch_add(1, Ordering::Relaxed);
            let shared = shared.clone();
            std::thread::spawn(move || {
                let _ = talk(&shared, stream);
                CONNECTIONS.fetch_sub(1, Ordering::Relaxed);
            });
        }
    }
    Ok(())
}

fn write_frame(s: &mut TcpStream, data: &[u8]) -> std::io::Result<()> {
    let mut out = (data.len() as u32).to_be_bytes().to_vec();
    out.extend_from_slice(data);
    s.write_all(&out)
}

fn bad() -> std::io::Error {
    ErrorKind::InvalidData.into()
}

fn read_frame(s: &mut TcpStream, largest: usize) -> std::io::Result<Vec<u8>> {
    let mut len = [0; 4];
    s.read_exact(&mut len)?;
    let len = u32::from_be_bytes(len) as usize;
    if len > largest {
        return Err(bad());
    }
    let mut data = vec![0; len];
    s.read_exact(&mut data)?;
    Ok(data)
}

fn is_id(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// One connection: either pairing, or a paired phone in control.
fn talk(shared: &Arc<Shared>, mut s: TcpStream) -> std::io::Result<()> {
    s.set_nonblocking(false)?;
    s.set_nodelay(true)?;
    s.set_read_timeout(Some(QUIET))?;
    s.set_write_timeout(Some(QUIET))?;
    let first = String::from_utf8(read_frame(&mut s, 2048)?).map_err(|_| bad())?;
    match first.split(' ').collect::<Vec<_>>()[..] {
        ["SL1", "PAIR", id, x] if is_id(id) => pair(shared, &mut s, id, &unhex(x).ok_or_else(bad)?),
        ["SL1", "HELLO", id, nonce] if is_id(id) => {
            let nonce = unhex(nonce).filter(|n| n.len() == 32).ok_or_else(bad)?;
            let phone = lock(&shared.cfg).phones.paired.iter().find(|p| p.id == id).cloned();
            let key = phone.and_then(|p| unhex(&p.key)).and_then(|k| <crypto::Key>::try_from(k).ok());
            let Some(key) = key else { return write_frame(&mut s, b"SL1 UNKNOWN") };
            let mine = crypto::random::<32>();
            write_frame(&mut s, format!("SL1 HELLO {}", hex(&mine)).as_bytes())?;
            let (from_phone, to_phone) = crypto::channels(&key, &nonce, &mine);
            control(shared, s, id, from_phone, to_phone)
        }
        _ => Err(bad()),
    }
}

fn pair(shared: &Shared, s: &mut TcpStream, id: &str, x: &[u8]) -> std::io::Result<()> {
    let Some(code) = lock(&shared.remote).take_try() else { return write_frame(s, b"SL1 NOCODE") };
    let (y, paired) = crypto::answer(&code, id, x).ok_or_else(bad)?;
    write_frame(s, format!("SL1 PAIR {}", hex(&y)).as_bytes())?;
    let proof = String::from_utf8(read_frame(s, 256)?).map_err(|_| bad())?;
    let proof = proof.strip_prefix("SL1 PROOF ").and_then(unhex).ok_or_else(bad)?;
    if !paired.phone_is_right(&proof) {
        return write_frame(s, b"SL1 WRONG");
    }
    // Each code pairs one phone.
    let mut r = lock(&shared.remote);
    r.code = None;
    r.note.clear();
    drop(r);
    let pc_id = {
        let mut cfg = lock(&shared.cfg);
        cfg.phones.paired.retain(|p| p.id != id);
        cfg.phones.paired.push(Phone { id: id.into(), name: "Phone".into(), key: hex(&paired.key()) });
        cfg.phones.pc_id.clone()
    };
    let name = pc_name();
    write_frame(s, format!("SL1 OK {} {pc_id} {}", hex(&paired.pc_proof(&pc_id, &name)), hex(name.as_bytes())).as_bytes())
}

struct Connected<'a>(&'a Shared, String);
impl Drop for Connected<'_> {
    fn drop(&mut self) {
        let mut r = lock(&self.0.remote);
        let left = r.connected.get(&self.1).map_or(0, |n| n - 1);
        if left == 0 {
            r.connected.remove(&self.1);
            r.forget_music(&self.1);
        } else {
            r.connected.insert(self.1.clone(), left);
        }
    }
}

fn control(shared: &Arc<Shared>, mut s: TcpStream, id: &str, mut from_phone: Channel, mut to_phone: Channel) -> std::io::Result<()> {
    // The first message proves the phone has the key, before anything is sent back.
    let hi = from_phone.open(&read_frame(&mut s, LARGEST)?).ok_or_else(bad)?;
    *lock(&shared.remote).connected.entry(id.into()).or_default() += 1;
    let _here = Connected(shared, id.into());
    let still_paired = |shared: &Shared| open_for_phones(shared) && lock(&shared.cfg).phones.paired.iter().any(|p| p.id == id);

    let mut phone = FromPhone { shared: shared.clone(), id: id.into(), beat: Detector::new(16000) };
    phone.take(&hi);
    let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let writer = {
        let (mut out, shared, id, done) = (s.try_clone()?, shared.clone(), id.to_string(), done.clone());
        std::thread::spawn(move || {
            let (mut last, mut at) = (String::new(), Instant::now());
            while !done.load(Ordering::Relaxed) {
                let now = state(&shared, &id).to_string();
                if now != last || at.elapsed() > Duration::from_secs(2) {
                    if write_frame(&mut out, &to_phone.seal(now.as_bytes())).is_err() {
                        break;
                    }
                    (last, at) = (now, Instant::now());
                }
                std::thread::sleep(Duration::from_millis(120));
            }
        })
    };
    let result = loop {
        match read_frame(&mut s, LARGEST) {
            Ok(data) => match from_phone.open(&data) {
                Some(m) => phone.take(&m),
                None => break Err(bad()),
            },
            Err(e) => break Err(e),
        }
        if !still_paired(shared) {
            break Ok(());
        }
    };
    done.store(true, Ordering::Relaxed);
    let _ = s.shutdown(std::net::Shutdown::Both);
    let _ = writer.join();
    result
}

/// What the phone shows.
fn state(shared: &Shared, id: &str) -> Value {
    let cfg = lock(&shared.cfg).clone();
    let live = lock(&shared.live).clone();
    let (music, _) = shared.now();
    let (boxed, from_pc) = {
        let h = lock(&shared.host);
        (h.on, h.from_pc().is_some())
    };
    // A box has no speakers, so there is no DJ on it.
    let dj = (!boxed).then(|| shared.dj_view(&cfg.dj));
    let ears = shared.heard_in_the_room();
    let styles = Style::ALL.map(|s| (s, s.label(), s.hint()));
    let r = lock(&shared.remote);
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u8;
    let lights: Vec<Value> = cfg
        .lights
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let look = live.looks.get(i).copied().unwrap_or_default();
            json!({ "name": l.name, "colour": l.colour, "look": look.rgb.map(|c| byte(c * look.level)) })
        })
        .collect();
    let (ok, output) = match &live.output {
        _ if from_pc => (true, "A PC is running the lights".to_string()),
        dmx::Status::Preview if boxed => (true, "No DMX adapter plugged in".to_string()),
        dmx::Status::Preview => (true, "No DMX adapter chosen on the PC".to_string()),
        dmx::Status::Sending(_) => (true, String::new()),
        dmx::Status::Problem(p) => (false, p.clone()),
    };
    let song = music.track.map(|t| {
        json!({ "title": t.title, "artist": t.artist, "player": t.player, "playing": t.playing,
                "colours": cfg.songs.get(&t.key()).unwrap_or(&t.palette) })
    });
    let all: Vec<Value> = shows::SHOWS
        .iter()
        .map(|s| (s.clone(), s.colours.to_vec()))
        .chain(cfg.own.iter().map(|o| (o.show(), o.all_colours(cfg.lights.len()))))
        .map(|(s, colours)| json!({ "id": s.id, "name": s.name, "group": s.group.label(), "hint": s.hint, "colours": colours, "beat": s.follows_beat() }))
        .collect();
    let effects = Effect::ALL.map(|e| (e, e.hint()));
    json!({
        "t": "state", "box": boxed, "name": pc_name(), "version": env!("CARGO_PKG_VERSION"),
        "mode": cfg.mode, "effect": cfg.effect, "show": cfg.show, "shows": all, "now": live.effect,
        "effects": effects,
        "brightness": cfg.brightness, "beat": cfg.beat_strength, "speed": cfg.pace(),
        "blackout": shared.blackout.load(Ordering::Relaxed),
        "ok": ok, "output": output, "lights": lights, "song": song,
        "mine": r.song.as_ref().is_some_and(|s| s.0 == id), "elsewhere": r.has_song(),
        "dj": dj, "style": cfg.dj.style, "styles": styles, "volume": cfg.dj.volume,
        "delay": cfg.delay, "ears": ears,
    })
}

#[derive(Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
enum Message {
    Ping,
    Hi { name: String },
    Set(Change),
    /// A music button.
    Press { button: Button, tag: Option<String> },
    Song { title: String, artist: String, player: String, playing: bool, cover: Option<String> },
    /// Stop following this phone.
    Quiet,
    /// Loudness of the bass and of everything, for each hundredth of a second. The
    /// phone works these out itself: its microphone's sound never leaves it.
    Beat { v: Vec<[f32; 2]> },
}

#[derive(Deserialize, Clone, Copy)]
enum Button {
    Play,
    Next,
    Back,
    /// Starts and stops the DJ.
    Start,
    Stop,
    /// Plays one of the DJ's tags.
    Say,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Change {
    mode: Option<Mode>,
    effect: Option<Effect>,
    show: Option<String>,
    brightness: Option<f32>,
    beat: Option<f32>,
    speed: Option<f32>,
    blackout: Option<bool>,
    /// How loud the DJ plays.
    volume: Option<f32>,
    style: Option<Style>,
    delay: Option<u32>,
    colour: Option<Rgb>,
    /// Which light the colour is for. All of them if left out.
    light: Option<usize>,
}

fn apply(cfg: &mut Config, c: &Change) {
    let set = |to: &mut f32, v: Option<f32>| {
        if let Some(v) = v.filter(|v| v.is_finite()) {
            *to = v.clamp(0.0, 1.0);
        }
    };
    set(&mut cfg.brightness, c.brightness);
    set(&mut cfg.beat_strength, c.beat);
    set(&mut cfg.dj.volume, c.volume);
    cfg.dj.style = c.style.unwrap_or(cfg.dj.style);
    cfg.delay = c.delay.unwrap_or(cfg.delay).min(late::MOST);
    cfg.mode = c.mode.unwrap_or(cfg.mode);
    cfg.effect = c.effect.unwrap_or(cfg.effect);
    if let Some(id) = c.show.clone().filter(|id| cfg.show(id).is_some()) {
        cfg.show = id;
    }
    // After the show, because some have a speed of their own.
    set(cfg.pace_mut(), c.speed);
    if let Some(colour) = c.colour {
        for (i, l) in cfg.lights.iter_mut().enumerate() {
            if c.light.is_none_or(|n| n == i) {
                l.colour = colour;
            }
        }
    }
}

struct FromPhone {
    shared: Arc<Shared>,
    id: String,
    beat: Detector,
}

impl FromPhone {
    fn name(&self) -> String {
        lock(&self.shared.cfg).phones.paired.iter().find(|p| p.id == self.id).map_or_else(String::new, |p| p.name.clone())
    }

    fn take(&mut self, data: &[u8]) {
        // A message from a newer app that this version doesn't know is skipped.
        let Ok(m) = serde_json::from_slice::<Message>(data) else { return };
        match m {
            Message::Ping => {}
            Message::Hi { name } => {
                let name: String = name.chars().filter(|c| !c.is_control()).take(40).collect();
                if let Some(p) = lock(&self.shared.cfg).phones.paired.iter_mut().find(|p| p.id == self.id) {
                    p.name = if name.trim().is_empty() { "Phone".into() } else { name.trim().into() };
                }
            }
            Message::Set(c) => {
                if let Some(b) = c.blackout {
                    self.shared.blackout.store(b, Ordering::Relaxed);
                }
                apply(&mut lock(&self.shared.cfg), &c);
            }
            Message::Press { button, tag } => self.press(button, tag),
            Message::Quiet => lock(&self.shared.remote).forget_music(&self.id),
            Message::Song { title, artist, player, playing, cover } => self.song(title, artist, player, playing, cover),
            Message::Beat { v } => {
                v.iter().take(200).for_each(|[low, all]| self.beat.hop(*low, *all));
                lock(&self.shared.remote).beat = Some((self.id.clone(), Instant::now(), self.beat.state.clone()));
            }
        }
    }

    fn press(&self, b: Button, tag: Option<String>) {
        let s = &self.shared;
        match b {
            Button::Play => s.control(Control::PlayPause),
            Button::Next => s.control(Control::Next),
            Button::Back => s.control(Control::Previous),
            Button::Say => lock(&s.dj).asks.push(Ask::Say(tag)),
            Button::Stop => lock(&s.dj).asks.push(Ask::Stop),
            Button::Start => {
                let cfg = lock(&s.cfg).dj.clone();
                if s.dj_view(&cfg).can_start {
                    let mut cfg = lock(&s.cfg);
                    if cfg.mode == Mode::Colour {
                        cfg.mode = Mode::Auto;
                    }
                    drop(cfg);
                    lock(&s.dj).asks.push(Ask::Start);
                }
            }
        }
    }

    fn song(&self, title: String, artist: String, player: String, playing: bool, cover: Option<String>) {
        use base64::Engine;
        let short = |s: String| s.chars().take(300).collect::<String>();
        let mut t = Track { title: short(title), artist: short(artist), playing, player: format!("{} on {}", short(player), self.name()), ..Default::default() };
        let old = lock(&self.shared.remote).song.clone().filter(|s| s.0 == self.id && s.1.key() == t.key()).map(|s| s.1);
        let art = cover
            .and_then(|c| base64::engine::general_purpose::STANDARD.decode(c).ok())
            .and_then(|b| crate::music::read_cover(&b, false));
        t.palette = crate::palette::from_name(&t.key());
        // Phone covers are numbered from the top half, so they never clash with the PC's.
        t.cover_id = (1 << 63) | (u64::from_be_bytes(crypto::random()) >> 1);
        match (art, old) {
            (Some((img, colours)), _) => {
                t.cover = Some(Arc::new(img));
                if let Some(c) = colours {
                    t.palette = c;
                }
            }
            (None, Some(o)) => (t.palette, t.cover, t.cover_id) = (o.palette, o.cover, o.cover_id),
            _ => {}
        }
        lock(&self.shared.remote).song = Some((self.id.clone(), t));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ID: &str = "00112233445566778899aabbccddeeff";

    fn start(port: u16) -> Arc<Shared> {
        let mut cfg = Config::default();
        cfg.phones.on = true;
        let shared = Shared::new(cfg);
        let s = shared.clone();
        std::thread::spawn(move || run_on(s, port));
        std::thread::sleep(Duration::from_millis(500));
        shared
    }

    fn say(s: &mut TcpStream, text: &str) -> String {
        write_frame(s, text.as_bytes()).unwrap();
        read_frame(s, 9999).map(|b| String::from_utf8(b).unwrap()).unwrap_or_default()
    }

    fn try_pair(port: u16, code: &str) -> Result<crypto::Key, String> {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let ask = crypto::Asking::new(code);
        let r = say(&mut s, &format!("SL1 PAIR {ID} {}", hex(&ask.x)));
        let y = r.strip_prefix("SL1 PAIR ").ok_or(r.clone())?;
        let p = ask.finish(ID, &unhex(y).unwrap());
        let r = say(&mut s, &format!("SL1 PROOF {}", hex(&p.proof())));
        let f: Vec<&str> = r.split(' ').collect();
        if f[1] != "OK" {
            return Err(r);
        }
        let name = String::from_utf8(unhex(f[4]).unwrap()).unwrap();
        assert_eq!(f[2], hex(&p.pc_proof(f[3], &name)));
        Ok(p.key())
    }

    struct Client(TcpStream, Channel, Channel);
    impl Client {
        fn new(port: u16, key: &crypto::Key) -> Client {
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            let r = say(&mut s, &format!("SL1 HELLO {ID} {}", hex(&[5; 32])));
            let n = unhex(r.strip_prefix("SL1 HELLO ").expect(&r)).unwrap();
            let (a, b) = crypto::channels(key, &[5; 32], &n);
            let mut c = Client(s, a, b);
            c.send(json!({"t":"hi","name":"Test phone"}));
            c
        }
        fn send(&mut self, v: Value) {
            write_frame(&mut self.0, &self.1.seal(v.to_string().as_bytes())).unwrap();
        }
        fn state(&mut self) -> Value {
            serde_json::from_slice(&self.2.open(&read_frame(&mut self.0, LARGEST).unwrap()).unwrap()).unwrap()
        }
    }

    #[test]
    fn a_phone_pairs_controls_and_can_be_removed() {
        let shared = start(47911);
        assert_eq!(try_pair(47911, "123456").unwrap_err(), "SL1 NOCODE");
        lock(&shared.remote).new_code();
        let code = lock(&shared.remote).code.clone().unwrap().digits;
        let key = try_pair(47911, &code).unwrap();
        assert!(lock(&shared.remote).code.is_none(), "a code works once");

        let mut c = Client::new(47911, &key);
        assert_eq!(c.state()["t"], "state");
        c.send(json!({"t":"set","mode":"Colour","brightness":0.25,"colour":[1,2,3],"light":2,"blackout":true}));
        c.send(json!({"t":"set","effect":"Chase","speed":9.0}));
        c.send(json!({"t":"something new"}));
        std::thread::sleep(Duration::from_millis(300));
        let cfg = lock(&shared.cfg).clone();
        assert_eq!((cfg.mode, cfg.effect, cfg.brightness, cfg.speed), (Mode::Colour, Effect::Chase, 0.25, 1.0));
        assert_eq!((cfg.lights[2].colour, cfg.lights[1].colour), ([1, 2, 3], [255, 120, 30]));
        assert!(shared.blackout.load(Ordering::Relaxed));
        c.send(json!({"t":"set","mode":"Show","show":"ocean"}));
        c.send(json!({"t":"set","show":"no such show"}));
        std::thread::sleep(Duration::from_millis(300));
        let cfg = lock(&shared.cfg).clone();
        assert_eq!((cfg.mode, cfg.show.as_str()), (Mode::Show, "ocean"));
        // Shows made on the PC can be picked too, and keep their own speed.
        lock(&shared.cfg).own.push(crate::own::Own { id: "own-1".into(), name: "Friday".into(), ..Default::default() });
        c.send(json!({"t":"set","show":"own-1","speed":0.75}));
        std::thread::sleep(Duration::from_millis(300));
        let cfg = lock(&shared.cfg).clone();
        assert_eq!((cfg.show.as_str(), cfg.own[0].speed, cfg.speed), ("own-1", 0.75, 1.0));
        let s = state(&shared, "");
        let mine = s["shows"].as_array().unwrap().last().unwrap().clone();
        assert_eq!((&mine["name"], &mine["group"], &s["speed"]), (&json!("Friday"), &json!("Yours"), &json!(0.75)));
        assert_eq!(cfg.phones.paired[0].name, "Test phone");

        // Music buttons and timing.
        c.send(json!({"t":"set","volume":0.3,"style":"Chill","delay":99999}));
        c.send(json!({"t":"press","button":"Next"}));
        c.send(json!({"t":"press","button":"Start"}));
        std::thread::sleep(Duration::from_millis(300));
        let cfg = lock(&shared.cfg).clone();
        assert_eq!((cfg.dj.volume, cfg.dj.style, cfg.delay), (0.3, Style::Chill, late::MOST));
        assert_eq!(*lock(&shared.controls), [Control::Next]);
        assert!(lock(&shared.dj).asks.is_empty(), "nothing to mix yet");
        lock(&shared.dj).on = true;
        c.send(json!({"t":"press","button":"Next"}));
        c.send(json!({"t":"press","button":"Stop"}));
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(lock(&shared.dj).asks, [Ask::Skip, Ask::Stop]);
        *lock(&shared.dj) = Default::default();
        assert!(lock(&shared.remote).is_connected(ID));

        // Its song leads while it shares one.
        c.send(json!({"t":"song","title":"T","artist":"A","player":"Spotify","playing":true}));
        c.send(json!({"t":"beat","v":[[0.1,0.2],[0.3,0.4]]}));
        std::thread::sleep(Duration::from_millis(300));
        let (m, a) = shared.now();
        assert_eq!(m.track.unwrap().player, "Spotify on Test phone");
        assert!(a.working && shared.heard_in_the_room());
        c.send(json!({"t":"press","button":"Say","tag":"file:Horn.wav"}));
        // Apps from before there were several don't name one.
        c.send(json!({"t":"press","button":"Say"}));
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(std::mem::take(&mut lock(&shared.dj).asks), [Ask::Say(Some("file:Horn.wav".into())), Ask::Say(None)]);
        c.send(json!({"t":"quiet"}));
        std::thread::sleep(Duration::from_millis(200));
        assert!(shared.now().0.track.is_none());

        // Removing it cuts it off and it can't come back.
        c.send(json!({"t":"song","title":"T","artist":"A","player":"Spotify","playing":true}));
        lock(&shared.cfg).phones.paired.clear();
        c.send(json!({"t":"ping"}));
        std::thread::sleep(Duration::from_millis(400));
        assert!(!lock(&shared.remote).is_connected(ID) && shared.now().0.track.is_none());
        let mut s = TcpStream::connect(("127.0.0.1", 47911)).unwrap();
        assert_eq!(say(&mut s, &format!("SL1 HELLO {ID} {}", hex(&[5; 32]))), "SL1 UNKNOWN");
        shared.stop.store(true, Ordering::Relaxed);
    }

    #[test]
    fn guessing_is_stopped_and_wrong_keys_get_nothing() {
        let shared = start(47912);
        lock(&shared.remote).code = Some(Code { digits: "000001".into(), until: Instant::now() + CODE_LASTS, tries: 0 });
        for _ in 0..TRIES {
            assert_eq!(try_pair(47912, "999999").unwrap_err(), "SL1 WRONG");
        }
        assert_eq!(try_pair(47912, "000001").unwrap_err(), "SL1 NOCODE");
        assert!(lock(&shared.cfg).phones.paired.is_empty());

        lock(&shared.cfg).phones.paired.push(Phone { id: ID.into(), name: "x".into(), key: hex(&[1; 32]) });
        let mut c = Client::new(47912, &[2; 32]);
        c.0.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        assert!(read_frame(&mut c.0, LARGEST).is_err());
        assert!(!lock(&shared.remote).is_connected(ID));
        shared.stop.store(true, Ordering::Relaxed);
    }

    #[test]
    fn strangers_from_the_internet_are_ignored() {
        for (a, ok) in [("192.168.1.9:1", true), ("10.0.0.2:1", true), ("127.0.0.1:1", true), ("8.8.8.8:1", false), ("[2001:db8::1]:1", false)] {
            assert_eq!(nearby(&a.parse().unwrap()), ok, "{a}");
        }
    }
}
