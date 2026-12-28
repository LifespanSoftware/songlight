//! Gets a Raspberry Pi onto Wi-Fi with no screen or keyboard. With no network it makes its
//! own, called SongLight, where people pick theirs on the setup page. Uses NetworkManager.
use crate::{lock, Shared};
use serde::Serialize;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The connection that makes its own Wi-Fi. The Raspberry Pi image has it ready.
const OWN: &str = "songlight-own";
const HOME: &str = "songlight-home";
const NEW: &str = "songlight-new";

#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct Network {
    pub name: String,
    pub strength: u8,
    pub locked: bool,
}

#[derive(Default, Clone, Serialize)]
pub struct State {
    /// This box looks after its own Wi-Fi.
    pub on: bool,
    pub networks: Vec<Network>,
    /// The Wi-Fi it's on. Empty if it isn't.
    pub joined: String,
    /// On a network cable.
    pub wired: bool,
    /// It's making its own Wi-Fi.
    pub own: bool,
    pub busy: bool,
    pub problem: String,
    #[serde(skip)]
    pub ask: Option<Ask>,
}

#[derive(Clone)]
pub enum Ask {
    Look,
    Join { name: String, password: String, hidden: bool },
}

fn nmcli(args: &[&str]) -> Result<String, String> {
    let out = Command::new("nmcli").env("LC_ALL", "C").args(args).output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().into())
    }
}

/// Splits a line of nmcli's answer. It writes a colon inside a name as `\:`.
fn fields(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut c = line.chars();
    while let Some(ch) = c.next() {
        match ch {
            '\\' => out.last_mut().unwrap().extend(c.next()),
            ':' => out.push(String::new()),
            _ => out.last_mut().unwrap().push(ch),
        }
    }
    out
}

fn networks(text: &str) -> Vec<Network> {
    let mut all: Vec<Network> = vec![];
    for f in text.lines().map(fields).filter(|f| f.len() == 3 && !f[0].is_empty() && f[0] != "SongLight") {
        let n = Network { name: f[0].clone(), strength: f[1].parse().unwrap_or(0), locked: !f[2].is_empty() };
        match all.iter_mut().find(|a| a.name == n.name) {
            Some(a) => a.strength = a.strength.max(n.strength),
            None => all.push(n),
        }
    }
    all.sort_by(|a, b| b.strength.cmp(&a.strength).then(a.name.cmp(&b.name)));
    all.truncate(30);
    all
}

/// What nmcli says went wrong, in plain words.
fn plain(e: &str) -> String {
    if e.contains("Secrets were required") || e.contains("psk: property is invalid") || e.contains("password") {
        "That password didn't work. Check it and try again.".into()
    } else if e.contains("No network with SSID") {
        "That Wi-Fi couldn't be found. Move the box closer to the router and try again.".into()
    } else {
        format!("That Wi-Fi didn't let the box join ({})", e.trim_start_matches("Error: ").trim_end_matches('.'))
    }
}

/// Whether to switch between home Wi-Fi and its own.
#[derive(Clone, Copy)]
struct Facts {
    connected: bool,
    own: bool,
    /// It knows a Wi-Fi to go back to.
    knows: bool,
    /// Someone is using the box now.
    used: bool,
    /// How long it has been like this.
    since: Duration,
}

#[derive(PartialEq, Debug)]
enum Step {
    Wait,
    MakeOwn,
    TryHome,
}

fn step(f: Facts) -> Step {
    let secs = f.since.as_secs();
    if f.own {
        // After a power cut the router can take minutes to come back.
        return if f.knows && !f.used && secs >= 180 { Step::TryHome } else { Step::Wait };
    }
    if !f.connected && secs >= 45 { Step::MakeOwn } else { Step::Wait }
}

fn look() -> Vec<Network> {
    nmcli(&["-t", "-f", "SSID,SIGNAL,SECURITY", "device", "wifi", "list", "--rescan", "yes"]).map(|t| networks(&t)).unwrap_or_default()
}

fn join(name: &str, password: &str, hidden: bool) -> Result<(), String> {
    let _ = nmcli(&["connection", "delete", NEW]);
    let mut args = vec!["-w", "45", "device", "wifi", "connect", name, "name", NEW];
    if !password.is_empty() {
        args.extend(["password", password]);
    }
    if hidden {
        args.extend(["hidden", "yes"]);
    }
    if let Err(e) = nmcli(&args) {
        let _ = nmcli(&["connection", "delete", NEW]);
        return Err(plain(&e));
    }
    let _ = nmcli(&["connection", "delete", HOME]);
    let _ = nmcli(&["connection", "modify", NEW, "connection.id", HOME]);
    Ok(())
}

pub fn run(shared: Arc<Shared>) {
    lock(&shared.host).wifi.on = true;
    let _ = nmcli(&["radio", "wifi", "on"]);
    let mut before = None;
    let mut since = Instant::now();
    while !shared.stopping() {
        let devices = nmcli(&["-t", "-f", "TYPE,STATE,CONNECTION", "device"]).unwrap_or_default();
        let up: Vec<_> = devices.lines().map(fields).filter(|f| f.len() == 3 && f[1].starts_with("connected")).collect();
        let own = up.iter().any(|f| f[2] == OWN);
        let wired = up.iter().any(|f| f[0] == "ethernet");
        let on_wifi = up.iter().any(|f| f[0] == "wifi" && f[2] != OWN);
        let joined = if on_wifi { nmcli(&["-t", "-f", "ACTIVE,SSID", "device", "wifi", "list", "--rescan", "no"]).unwrap_or_default() } else { String::new() };
        let joined = joined.lines().map(fields).find(|f| f[0] == "yes" && f.len() == 2).map(|f| f[1].clone());
        let (ask, web_used) = {
            let mut h = lock(&shared.host);
            (h.wifi.own, h.wifi.wired) = (own, wired);
            h.wifi.joined = joined.unwrap_or_else(|| if on_wifi { "Wi-Fi".into() } else { String::new() });
            (h.wifi.ask.take(), h.used.is_some_and(|u| u.elapsed() < Duration::from_secs(120)))
        };
        let now = (own, wired || on_wifi);
        if before.replace(now) != Some(now) {
            since = Instant::now();
        }
        match ask {
            Some(Ask::Look) => {
                // It can't look around while making its own Wi-Fi.
                if !own {
                    let found = look();
                    lock(&shared.host).wifi.networks = found;
                }
                lock(&shared.host).wifi.busy = false;
            }
            Some(Ask::Join { name, password, hidden }) => {
                if own {
                    // Let the page say what happens next before the phone is dropped.
                    std::thread::sleep(Duration::from_secs(2));
                    let _ = nmcli(&["connection", "down", OWN]);
                    std::thread::sleep(Duration::from_secs(3));
                }
                let found = look();
                let result = join(&name, &password, hidden);
                match &result {
                    Ok(()) => println!("Joined the Wi-Fi"),
                    Err(e) => println!("Could not join the Wi-Fi: {e}"),
                }
                if own && result.is_err() {
                    let _ = nmcli(&["connection", "up", OWN]);
                }
                let mut h = lock(&shared.host);
                if !found.is_empty() {
                    h.wifi.networks = found;
                }
                (h.wifi.busy, h.wifi.problem) = (false, result.err().unwrap_or_default());
                before = None;
            }
            None => {
                let used = web_used || lock(&shared.remote).anyone();
                let knows = || {
                    let all = nmcli(&["-t", "-f", "NAME,TYPE", "connection", "show"]).unwrap_or_default();
                    all.lines().map(fields).any(|f| f.len() == 2 && f[1] == "802-11-wireless" && f[0] != OWN)
                };
                let f = Facts { connected: now.1, own, knows: own && knows(), used, since: since.elapsed() };
                match step(f) {
                    Step::Wait => {}
                    Step::MakeOwn => {
                        println!("No network, so making its own Wi-Fi called SongLight");
                        let found = look();
                        lock(&shared.host).wifi.networks = found;
                        if let Err(e) = nmcli(&["connection", "up", OWN]) {
                            eprintln!("Could not make its own Wi-Fi ({e})");
                        }
                        since = Instant::now();
                    }
                    Step::TryHome => {
                        println!("Trying the usual Wi-Fi again");
                        let _ = nmcli(&["connection", "down", OWN]);
                        since = Instant::now();
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nmcli_answers_are_read() {
        let n = networks("Home:40:WPA2\nCafe\\: up\\\\stairs:70:\nHome:82:WPA2\n:90:WPA2\nSongLight:99:WPA2\nbroken\n");
        assert_eq!(n, [
            Network { name: "Home".into(), strength: 82, locked: true },
            Network { name: "Cafe: up\\stairs".into(), strength: 70, locked: false },
        ]);
    }

    #[test]
    fn makes_its_own_wifi_only_when_needed() {
        let f = Facts { connected: false, own: false, knows: true, used: false, since: Duration::from_secs(10) };
        let later = |f: Facts, s| step(Facts { since: Duration::from_secs(s), ..f });
        assert_eq!(later(f, 10), Step::Wait, "still starting up");
        assert_eq!(later(f, 50), Step::MakeOwn);
        assert_eq!(later(Facts { connected: true, ..f }, 5000), Step::Wait);
        let own = Facts { own: true, ..f };
        assert_eq!(later(own, 60), Step::Wait);
        assert_eq!(later(own, 200), Step::TryHome, "the router may be back");
        assert_eq!(later(Facts { used: true, ..own }, 5000), Step::Wait, "never cuts anyone off");
        assert_eq!(later(Facts { knows: false, ..own }, 5000), Step::Wait);
    }
}
