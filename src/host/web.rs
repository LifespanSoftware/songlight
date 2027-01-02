//! The setup page. Plain HTTP on the home network, behind a PIN.
use crate::devices::Port;
use crate::guard::{valid_pin, Door, Lock};
use crate::model::{Config, Light, OutputKind, PRESETS};
use crate::remote::{self, crypto};
use crate::report::{self, Phase};
use crate::{dmx, lock, Shared};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PAGE: &str = include_str!("../../assets/box.html");
const LICENCES: &str = include_str!("../../THIRD_PARTY_LICENSES.txt");
/// A browser stays signed in this long after it was last used.
const STAY: Duration = Duration::from_secs(12 * 3600);
const LARGEST: usize = 64 * 1024;
static OPEN: AtomicUsize = AtomicUsize::new(0);

#[derive(Default)]
struct Site {
    door: Mutex<Door>,
    signed_in: Mutex<HashMap<String, Instant>>,
}

#[derive(Default, Debug)]
struct Request {
    method: String,
    path: String,
    host: String,
    cookie: String,
    /// Has the header only our own page sends.
    ours: bool,
    body: Vec<u8>,
}

struct Answer {
    status: &'static str,
    kind: &'static str,
    header: String,
    body: String,
}

fn answer(status: &'static str, kind: &'static str, body: impl Into<String>) -> Answer {
    Answer { status, kind, header: String::new(), body: body.into() }
}

fn wrong(why: &str) -> Answer {
    answer("400 Bad Request", "application/json", json!({ "problem": why }).to_string())
}

pub fn run(shared: Arc<Shared>) {
    let site = Arc::new(Site::default());
    let port = lock(&shared.host).web_port;
    while !shared.stopping() {
        match TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)) {
            Ok(l) => serve(&shared, &site, l),
            Err(e) => eprintln!("The setup page can't open on port {port} ({e})"),
        }
        std::thread::sleep(Duration::from_secs(5));
    }
}

fn serve(shared: &Arc<Shared>, site: &Arc<Site>, l: TcpListener) {
    let _ = l.set_nonblocking(true);
    while !shared.stopping() {
        let Ok((s, from)) = l.accept() else {
            std::thread::sleep(Duration::from_millis(30));
            continue;
        };
        if !remote::nearby(&from) || OPEN.load(Ordering::Relaxed) >= 24 {
            continue;
        }
        OPEN.fetch_add(1, Ordering::Relaxed);
        let (shared, site) = (shared.clone(), site.clone());
        std::thread::spawn(move || {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| talk(&shared, &site, s)));
            OPEN.fetch_sub(1, Ordering::Relaxed);
        });
    }
}

fn talk(shared: &Arc<Shared>, site: &Site, mut s: TcpStream) -> std::io::Result<()> {
    s.set_nonblocking(false)?;
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    s.set_write_timeout(Some(Duration::from_secs(10)))?;
    let here = s.local_addr()?;
    let Some(r) = read(&mut s)? else { return Ok(()) };
    let a = if known_host(&r.host) {
        reply(shared, site, &r)
    } else {
        // A phone that joined the box's own Wi-Fi is checking for the internet. Sending it
        // here makes it offer the setup page.
        let port = if here.port() == 80 { String::new() } else { format!(":{}", here.port()) };
        Answer { header: format!("Location: http://{}{port}/\r\n", here.ip()), ..answer("302 Found", "text/plain", "") }
    };
    let head = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}; charset=utf-8\r\nContent-Length: {}\r\n{}Connection: close\r\nCache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\n\
         Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; form-action 'none'; frame-ancestors 'none'\r\n\r\n",
        a.status, a.kind, a.body.len(), a.header
    );
    s.write_all(head.as_bytes())?;
    s.write_all(a.body.as_bytes())
}

/// Reached by its address or its name on the home network. Any other name could be a web
/// page elsewhere pretending to be this one.
fn known_host(h: &str) -> bool {
    let h = h.rsplit_once(':').map_or(h, |(name, port)| if port.bytes().all(|b| b.is_ascii_digit()) { name } else { h });
    h.parse::<IpAddr>().is_ok() || (!h.is_empty() && (h.to_ascii_lowercase().ends_with(".local") || !h.contains('.')))
}

fn read(s: &mut TcpStream) -> std::io::Result<Option<Request>> {
    let start = Instant::now();
    let (mut got, mut buf) = (vec![], [0; 4096]);
    let end = loop {
        if let Some(i) = got.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        let n = s.read(&mut buf)?;
        if n == 0 || got.len() > 16 * 1024 || start.elapsed() > Duration::from_secs(10) {
            return Ok(None);
        }
        got.extend_from_slice(&buf[..n]);
    };
    let head = String::from_utf8_lossy(&got[..end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let mut r = Request { method: first.next().unwrap_or_default().into(), path: first.next().unwrap_or_default().into(), ..Default::default() };
    let mut length = 0;
    for (k, v) in lines.filter_map(|l| l.split_once(':')) {
        let v = v.trim();
        match k.to_ascii_lowercase().as_str() {
            "host" => r.host = v.into(),
            "content-length" => length = v.parse().unwrap_or(usize::MAX),
            "x-songlight" => r.ours = true,
            "cookie" => r.cookie = v.split(';').find_map(|c| c.trim().strip_prefix("songlight=")).unwrap_or_default().into(),
            _ => {}
        }
    }
    if length > LARGEST {
        return Ok(None);
    }
    r.body = got.split_off(end + 4);
    while r.body.len() < length {
        let n = s.read(&mut buf)?;
        if n == 0 || start.elapsed() > Duration::from_secs(10) {
            return Ok(None);
        }
        r.body.extend_from_slice(&buf[..n]);
    }
    r.body.truncate(length);
    Ok(Some(r))
}

impl Site {
    fn is_in(&self, cookie: &str) -> bool {
        let mut all = lock(&self.signed_in);
        all.retain(|_, at| at.elapsed() < STAY);
        all.get_mut(cookie).map(|at| *at = Instant::now()).is_some()
    }

    fn sign_in(&self) -> Answer {
        let token = crypto::hex(&crypto::random::<32>());
        lock(&self.signed_in).insert(token.clone(), Instant::now());
        Answer { header: format!("Set-Cookie: songlight={token}; HttpOnly; SameSite=Strict; Path=/\r\n"), ..answer("200 OK", "application/json", "{}") }
    }
}

fn reply(shared: &Arc<Shared>, site: &Site, r: &Request) -> Answer {
    match (r.method.as_str(), r.path.as_str()) {
        ("GET", "/") => answer("200 OK", "text/html", PAGE),
        ("GET", "/licences") => answer("200 OK", "text/plain", LICENCES),
        ("GET", "/state") => {
            let pin = lock(&shared.cfg).lock.clone();
            let body = if pin == Lock::Off || !site.is_in(&r.cookie) {
                json!({ "open": false, "new": pin == Lock::Off, "wait": lock(&site.door).waiting(Instant::now()), "name": remote::pc_name() })
            } else {
                lock(&shared.host).used = Some(Instant::now());
                state(shared)
            };
            answer("200 OK", "application/json", body.to_string())
        }
        // The header keeps other websites from pressing these buttons.
        ("POST", "/do") if r.ours => match serde_json::from_slice::<Do>(&r.body) {
            Ok(d) => act(shared, site, &r.cookie, d),
            Err(_) => wrong("That didn't make sense. Reload the page and try again."),
        },
        _ => answer("404 Not Found", "text/plain", "Not found"),
    }
}

#[derive(Deserialize)]
struct Row {
    name: String,
    address: u16,
    /// Which ready-made layout. Left out to keep the light's own.
    kind: Option<usize>,
}

#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "lowercase")]
enum Do {
    /// Opens the page, or chooses the PIN the first time.
    Open { pin: String },
    Pin { pin: String },
    /// Uses this adapter.
    Use { port: String },
    /// The adapter is the other kind.
    Swap,
    /// Identical lights in a row.
    Row { count: usize, kind: usize },
    Lights { lights: Vec<Row> },
    Test { light: usize },
    Dark { on: bool },
    Code,
    Unpair { id: String },
    Look,
    /// Shows what an error report would say. Nothing is sent.
    Report { doing: String, reply: String },
    /// Sends the report just shown.
    Send { text: String },
    /// Empties the list of errors.
    Forget,
    Join { name: String, password: String, #[serde(default)] hidden: bool },
}

fn act(shared: &Arc<Shared>, site: &Site, cookie: &str, d: Do) -> Answer {
    let ok = || answer("200 OK", "application/json", "{}");
    if let Do::Open { pin } = &d {
        let locked = lock(&shared.cfg).lock.clone();
        if locked == Lock::Off {
            if !valid_pin(pin) {
                return wrong("Use 4 to 8 numbers.");
            }
            let new = Lock::pin(pin);
            let mut cfg = lock(&shared.cfg);
            // Someone else may have got here first.
            if cfg.lock != Lock::Off {
                return wrong("Someone has just chosen a PIN. Reload the page.");
            }
            cfg.lock = new;
            return site.sign_in();
        }
        let mut door = lock(&site.door);
        return if door.try_pin(&locked, pin, Instant::now()) {
            site.sign_in()
        } else if door.waiting(Instant::now()) > 0 {
            wrong("Too many wrong PINs. Wait half a minute, then try again.")
        } else {
            wrong("That PIN isn't right.")
        };
    }
    if lock(&shared.cfg).lock == Lock::Off || !site.is_in(cookie) {
        return answer("403 Forbidden", "application/json", json!({ "problem": "Type the PIN first." }).to_string());
    }
    match d {
        Do::Open { .. } => {}
        Do::Pin { pin } => {
            if !valid_pin(&pin) {
                return wrong("Use 4 to 8 numbers.");
            }
            let new = Lock::pin(&pin);
            lock(&shared.cfg).lock = new;
            lock(&site.signed_in).retain(|k, _| k == cookie);
        }
        Do::Use { port } => {
            let mut d = lock(&shared.devices);
            if !d.ports.iter().any(|p| p.id == port) {
                return wrong("That adapter has been unplugged.");
            }
            d.choose(&port);
        }
        Do::Swap => {
            let out = &mut lock(&shared.cfg).output;
            out.kind = match out.kind {
                OutputKind::OpenDmx => OutputKind::DmxPro,
                OutputKind::DmxPro => OutputKind::OpenDmx,
                k => k,
            };
        }
        Do::Row { count, kind } => {
            let Some((_, ch)) = PRESETS.get(kind) else { return wrong("Choose what your lights use.") };
            let mut cfg = lock(&shared.cfg);
            cfg.lights = Config::row_of_lights(count.max(1), ch);
            cfg.set_up = true;
        }
        Do::Lights { lights } => {
            if lights.is_empty() || lights.len() > 170 {
                return wrong("Keep at least one light.");
            }
            let mut cfg = lock(&shared.cfg);
            let old = std::mem::take(&mut cfg.lights);
            let spare = Config::row_of_lights(1, PRESETS[0].1).remove(0);
            cfg.lights = lights
                .into_iter()
                .enumerate()
                .map(|(i, l)| {
                    let was = old.get(i).unwrap_or(&spare);
                    let channels = l.kind.and_then(|k| PRESETS.get(k)).map_or(was.channels.clone(), |p| p.1.to_vec());
                    let name: String = l.name.chars().filter(|c| !c.is_control()).take(40).collect();
                    let name = if name.trim().is_empty() { format!("Light {}", i + 1) } else { name.trim().into() };
                    Light { name, address: l.address.clamp(1, 512), channels, colour: was.colour, reach: was.reach }
                })
                .collect();
            cfg.set_up = true;
        }
        Do::Test { light } => *lock(&shared.test) = Some((light, Instant::now())),
        Do::Dark { on } => shared.blackout.store(on, Ordering::Relaxed),
        Do::Code => lock(&shared.remote).new_code(),
        Do::Unpair { id } => lock(&shared.cfg).phones.paired.retain(|p| p.id != id),
        Do::Look => {
            let w = &mut lock(&shared.host).wifi;
            if !w.busy {
                (w.busy, w.ask) = (w.on, w.on.then_some(super::wifi::Ask::Look));
            }
        }
        Do::Report { doing, reply } => {
            let mut p = lock(&shared.report);
            if *p != Phase::Sending {
                *p = Phase::Idle;
            }
            drop(p);
            let text = report::text(&lock(&shared.cfg).clone(), &doing, &reply);
            return answer("200 OK", "application/json", json!({ "text": text }).to_string());
        }
        Do::Send { text } => {
            if !text.starts_with("SongLight error report\n") || text.len() > 20_000 {
                return wrong("That report is too long. Shorten what you typed.");
            }
            report::send(shared, text);
        }
        Do::Forget => report::clear(),
        Do::Join { name, password, hidden } => {
            if name.is_empty() || name.len() > 32 || name.starts_with('-') || name.contains(char::is_control) {
                return wrong("Choose your Wi-Fi first.");
            }
            if !password.is_empty() && !(8..=63).contains(&password.len()) {
                return wrong("Wi-Fi passwords have at least 8 characters. Check it and try again.");
            }
            let w = &mut lock(&shared.host).wifi;
            if !w.on || w.busy {
                return wrong("The box is still busy. Try again in a moment.");
            }
            w.problem.clear();
            (w.busy, w.ask) = (true, Some(super::wifi::Ask::Join { name, password, hidden }));
        }
    }
    ok()
}

fn state(shared: &Shared) -> Value {
    let cfg = lock(&shared.cfg).clone();
    let live = lock(&shared.live).clone();
    let (ports, checking) = {
        let d = lock(&shared.devices);
        (d.ports.clone(), d.checking().map(String::from))
    };
    let (wifi, pc) = {
        let h = lock(&shared.host);
        (h.wifi.clone(), h.from_pc().is_some())
    };
    let report = match &*lock(&shared.report) {
        Phase::Idle => json!({}),
        Phase::Sending => json!({ "busy": true }),
        Phase::Sent(r) => json!({ "sent": r }),
        Phase::Failed(e) => json!({ "problem": e }),
    };
    let r = lock(&shared.remote);
    let serial = matches!(cfg.output.kind, OutputKind::OpenDmx | OutputKind::DmxPro);
    let (ok, output) = match &live.output {
        dmx::Status::Preview => (false, String::new()),
        dmx::Status::Sending(_) => (true, String::new()),
        dmx::Status::Problem(p) => (false, p.clone()),
    };
    let ports: Vec<_> = ports
        .iter()
        .filter(|p| p.usb)
        .map(|p: &Port| json!({ "id": p.id, "name": p.name, "likely": p.likely, "using": serial && p.id == cfg.output.port }))
        .collect();
    let lights: Vec<_> = cfg
        .lights
        .iter()
        .enumerate()
        .map(|(i, l)| {
            json!({ "name": l.name, "address": l.address, "channels": l.channels.len(),
                    "kind": PRESETS.iter().position(|p| p.1 == l.channels), "problem": cfg.address_problem(i) })
        })
        .collect();
    let phones: Vec<_> = cfg.phones.paired.iter().map(|p| json!({ "id": p.id, "name": p.name, "here": r.is_connected(&p.id) })).collect();
    json!({
        "open": true, "name": remote::pc_name(), "version": env!("CARGO_PKG_VERSION"),
        "ports": ports, "checking": checking, "ok": ok, "output": output,
        "pro": cfg.output.kind == OutputKind::DmxPro, "pc": pc, "dark": shared.blackout.load(Ordering::Relaxed),
        "setUp": cfg.set_up, "lights": lights, "kinds": PRESETS.iter().map(|p| (p.0, p.1.len())).collect::<Vec<_>>(),
        "code": r.code.as_ref().map(|c| json!({ "digits": c.digits, "left": c.seconds_left() })), "note": r.note,
        "problem": r.problem, "phones": phones, "wifi": wifi,
        "errors": report::count(), "report": report,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn post(shared: &Arc<Shared>, site: &Site, cookie: &str, body: Value) -> Answer {
        let r = Request { method: "POST".into(), path: "/do".into(), cookie: cookie.into(), ours: true, body: body.to_string().into(), ..Default::default() };
        reply(shared, site, &r)
    }
    fn look(shared: &Arc<Shared>, site: &Site, cookie: &str) -> Value {
        let r = Request { method: "GET".into(), path: "/state".into(), cookie: cookie.into(), ..Default::default() };
        serde_json::from_str(&reply(shared, site, &r).body).unwrap()
    }
    fn cookie(a: &Answer) -> String {
        a.header.split("songlight=").nth(1).unwrap().split(';').next().unwrap().into()
    }

    #[test]
    fn nothing_works_without_the_pin() {
        let (shared, site) = (Shared::new(Config::default()), Site::default());
        assert_eq!(look(&shared, &site, "")["new"], true);
        assert!(post(&shared, &site, "", json!({ "do": "code" })).status.starts_with("403"), "not even before there is a PIN");
        assert!(post(&shared, &site, "", json!({ "do": "open", "pin": "12" })).status.starts_with("400"));
        let c = cookie(&post(&shared, &site, "", json!({ "do": "open", "pin": "2468" })));
        assert_eq!(look(&shared, &site, &c)["open"], true);

        let out = look(&shared, &site, "guess");
        assert_eq!((&out["open"], &out["new"], out.get("lights")), (&json!(false), &json!(false), None));
        for bad in [json!({ "do": "code" }), json!({ "do": "pin", "pin": "1111" }), json!({ "do": "report", "doing": "", "reply": "" }), json!({ "do": "send", "text": "x" }), json!({ "do": "row", "count": 2, "kind": 0 })] {
            assert!(post(&shared, &site, "guess", bad).status.starts_with("403"));
        }
        assert!(lock(&shared.remote).code.is_none());
        assert!(post(&shared, &site, "", json!({ "do": "open", "pin": "1357" })).body.contains("isn't right"));
        let d = cookie(&post(&shared, &site, "", json!({ "do": "open", "pin": "2468" })));
        // A new PIN signs everyone else out.
        assert_eq!(post(&shared, &site, &d, json!({ "do": "pin", "pin": "8642" })).status, "200 OK");
        assert_eq!((look(&shared, &site, &c)["open"].clone(), look(&shared, &site, &d)["open"].clone()), (json!(false), json!(true)));
        for _ in 0..5 {
            post(&shared, &site, "", json!({ "do": "open", "pin": "0000" }));
        }
        assert!(post(&shared, &site, "", json!({ "do": "open", "pin": "8642" })).body.contains("Too many"));
        // Another website can't add the header.
        let r = Request { method: "POST".into(), path: "/do".into(), cookie: d, body: br#"{"do":"code"}"#.to_vec(), ..Default::default() };
        assert!(reply(&shared, &site, &r).status.starts_with("404"));
    }

    #[test]
    fn lights_are_set_up() {
        let (shared, site) = (Shared::new(Config::default()), Site::default());
        let c = cookie(&post(&shared, &site, "", json!({ "do": "open", "pin": "2468" })));
        post(&shared, &site, &c, json!({ "do": "row", "count": 3, "kind": 1 }));
        let s = look(&shared, &site, &c);
        assert_eq!((s["lights"].as_array().unwrap().len(), &s["lights"][2]["address"], &s["lights"][2]["kind"]), (3, &json!(9), &json!(1)));
        lock(&shared.cfg).lights[0].channels = vec![crate::model::Role::Red; 11];
        lock(&shared.cfg).lights[0].colour = [1, 2, 3];
        let lights = json!([{ "name": " Left\n", "address": 1, "kind": null }, { "name": "", "address": 900, "kind": 2 }]);
        post(&shared, &site, &c, json!({ "do": "lights", "lights": lights }));
        let l = lock(&shared.cfg).lights.clone();
        assert_eq!((l.len(), l[0].name.as_str(), l[0].channels.len(), l[0].colour), (2, "Left", 11, [1, 2, 3]));
        assert_eq!((l[1].name.as_str(), l[1].address, l[1].channels.len()), ("Light 2", 512, 4));
        assert!(post(&shared, &site, &c, json!({ "do": "lights", "lights": [] })).status.starts_with("400"));
        assert!(post(&shared, &site, &c, json!({ "do": "row", "count": 1, "kind": 99 })).status.starts_with("400"));
        assert!(post(&shared, &site, &c, json!({ "do": "join", "name": "Home", "password": "x" })).status.starts_with("400"));
        post(&shared, &site, &c, json!({ "do": "code" }));
        assert_eq!(look(&shared, &site, &c)["code"]["digits"].as_str().unwrap().len(), 6);
    }

    #[test]
    fn over_the_network() {
        let shared = Shared::new(Config::default());
        lock(&shared.host).web_port = 47932;
        let s = shared.clone();
        std::thread::spawn(move || run(s));
        std::thread::sleep(Duration::from_millis(200));
        let ask = |text: &str| {
            let mut s = TcpStream::connect("127.0.0.1:47932").unwrap();
            s.write_all(text.as_bytes()).unwrap();
            let mut out = String::new();
            s.read_to_string(&mut out).unwrap();
            out
        };
        assert!(ask("GET / HTTP/1.1\r\nHost: songlight.local\r\n\r\n").contains("<title>SongLight Box</title>"));
        let away = ask("GET /generate_204 HTTP/1.1\r\nHost: connectivitycheck.example.com\r\n\r\n");
        assert!(away.starts_with("HTTP/1.1 302") && away.contains("Location: http://127.0.0.1:47932/\r\n"), "{away}");
        let r = ask("POST /do HTTP/1.1\r\nHost: 127.0.0.1:47932\r\nX-SongLight: 1\r\nContent-Length: 28\r\n\r\n{\"do\":\"open\",\"pin\":\"123456\"}");
        assert!(r.starts_with("HTTP/1.1 200") && r.contains("Set-Cookie: songlight="), "{r}");
        shared.stop.store(true, Ordering::Relaxed);
    }

    #[test]
    fn only_home_names_are_answered() {
        for good in ["192.168.1.9", "10.0.0.1:8080", "songlight.local", "SongLight.local:80", "songlight"] {
            assert!(known_host(good), "{good}");
        }
        for bad in ["", "evil.example", "songlight.local.evil.example", "192.168.1.9.evil.example"] {
            assert!(!known_host(bad), "{bad}");
        }
    }

    #[test]
    fn a_report_is_shown_before_it_is_sent() {
        let (shared, site) = (Shared::new(Config::default()), Site::default());
        let c = cookie(&post(&shared, &site, "", json!({ "do": "open", "pin": "2468" })));
        let a: Value = serde_json::from_str(&post(&shared, &site, &c, json!({ "do": "report", "doing": "Plugged it in", "reply": "" })).body).unwrap();
        assert!(a["text"].as_str().unwrap().contains("\nWhat happened: Plugged it in\n"));
        assert_eq!(*lock(&shared.report), Phase::Idle, "looking sends nothing");
        // Only a report can be sent from here.
        assert!(post(&shared, &site, &c, json!({ "do": "send", "text": "hello" })).status.starts_with("400"));
        *lock(&shared.report) = Phase::Sent("LS-1".into());
        assert_eq!(look(&shared, &site, &c)["report"], json!({ "sent": "LS-1" }));
    }
}
