//! Settings: the lights, how they are connected, and how they behave.
use crate::own::{Own, MOST_SHOWS};
use crate::shows::{self, Show};
use crate::update::Updates;
use crate::tiles::Size;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

pub type Rgb = [u8; 3];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Role {
    Dimmer,
    Red,
    Green,
    Blue,
    White,
    Amber,
    Uv,
    /// Where a moving head points sideways. Follows the music, within the light's limits.
    Pan,
    /// Where a moving head points up and down.
    Tilt,
    /// Always sends the same value (strobe off, pan and tilt centred, and so on).
    Fixed(u8),
}

impl Role {
    pub fn label(self) -> &'static str {
        match self {
            Role::Dimmer => "Dimmer",
            Role::Red => "Red",
            Role::Green => "Green",
            Role::Blue => "Blue",
            Role::White => "White",
            Role::Amber => "Amber",
            Role::Uv => "UV",
            Role::Pan => "Pan",
            Role::Tilt => "Tilt",
            Role::Fixed(_) => "Fixed",
        }
    }
    pub const ALL: [Role; 10] = [
        Role::Dimmer, Role::Red, Role::Green, Role::Blue, Role::White, Role::Amber, Role::Uv, Role::Pan, Role::Tilt, Role::Fixed(0),
    ];
}

use Role::*;
pub const PRESETS: &[(&str, &[Role])] = &[
    ("RGB, 3 channels", &[Red, Green, Blue]),
    ("RGBW, 4 channels", &[Red, Green, Blue, White]),
    ("Dimmer + RGB, 4 channels", &[Dimmer, Red, Green, Blue]),
    ("Dimmer + RGBW, 5 channels", &[Dimmer, Red, Green, Blue, White]),
    ("RGBWA + UV, 6 channels", &[Red, Green, Blue, White, Amber, Uv]),
    ("Dimmer + RGB par, 7 channels", &[Dimmer, Red, Green, Blue, Fixed(0), Fixed(0), Fixed(0)]),
    ("Dimmer + RGBW par, 8 channels", &[Dimmer, Red, Green, Blue, White, Fixed(0), Fixed(0), Fixed(0)]),
    ("Moving head: pan, tilt, dimmer + RGB, 6 channels", &[Pan, Tilt, Dimmer, Red, Green, Blue]),
];

pub fn preset_name(ch: &[Role]) -> Option<&'static str> {
    PRESETS.iter().find(|(_, c)| *c == ch).map(|(n, _)| *n)
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Light {
    pub name: String,
    /// First DMX channel, 1 to 512.
    pub address: u16,
    pub channels: Vec<Role>,
    /// Colour used in Colour mode.
    pub colour: Rgb,
    /// How far a moving head may turn.
    #[serde(default)]
    pub reach: Reach,
}

/// The lowest and highest DMX values sent for pan and tilt, so a head never hits a wall or the ceiling.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Reach {
    pub pan: [u8; 2],
    pub tilt: [u8; 2],
}

impl Default for Reach {
    fn default() -> Self {
        Reach { pan: [0, 255], tilt: [0, 255] }
    }
}

impl Light {
    pub fn last(&self) -> usize {
        self.address as usize + self.channels.len().max(1) - 1
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Mode {
    Colour,
    Auto,
    /// A light show.
    Show,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Effect {
    /// Picks one of the others to suit the music.
    Smart,
    Flow,
    Pulse,
    Chase,
    Split,
    Bounce,
    Fill,
    Sparkle,
    Burst,
    Wave,
    Breathe,
}

impl Effect {
    pub const ALL: [Effect; 11] = [
        Effect::Smart,
        Effect::Flow,
        Effect::Wave,
        Effect::Breathe,
        Effect::Pulse,
        Effect::Chase,
        Effect::Split,
        Effect::Bounce,
        Effect::Fill,
        Effect::Sparkle,
        Effect::Burst,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Effect::Smart => "Smart",
            Effect::Flow => "Flow",
            Effect::Pulse => "Pulse",
            Effect::Chase => "Chase",
            Effect::Split => "Split",
            Effect::Bounce => "Bounce",
            Effect::Fill => "Fill",
            Effect::Sparkle => "Sparkle",
            Effect::Burst => "Burst",
            Effect::Wave => "Wave",
            Effect::Breathe => "Breathe",
        }
    }
    pub fn hint(self) -> &'static str {
        match self {
            Effect::Smart => "Follows the music: gentle for quiet parts, livelier for busy ones, and a Burst when the beat drops",
            Effect::Flow => "Colours drift slowly across the lights",
            Effect::Pulse => "All lights swell together on the beat",
            Effect::Chase => "A bright light steps along on each beat",
            Effect::Split => "Alternate lights swap colours on the beat",
            Effect::Bounce => "A bright light sweeps back and forth on the beat",
            Effect::Fill => "Lights come on one by one with the beat, then start again",
            Effect::Sparkle => "Different lights glint on each beat",
            Effect::Burst => "All lights hit together in a new colour on each beat, then fade",
            Effect::Wave => "Brightness rolls slowly along the lights",
            Effect::Breathe => "All lights fade slowly in and out, one colour at a time",
        }
    }
}

/// Which music player decides the colours.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Follow {
    /// Spotify when it is open, otherwise whatever is playing.
    #[default]
    SpotifyFirst,
    /// Whichever player is playing now.
    Playing,
    /// One player only.
    Only { id: String, name: String },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum OutputKind {
    Preview,
    OpenDmx,
    DmxPro,
    ArtNet,
    Sacn,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Output {
    pub kind: OutputKind,
    pub port: String,
    /// Network box address. Empty means everyone on the network.
    pub host: String,
    pub universe: u16,
}

impl Default for Output {
    fn default() -> Self {
        Output { kind: OutputKind::Preview, port: String::new(), host: String::new(), universe: 1 }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// The setup guide has been finished or skipped. Settings from before there was one count as set up.
    #[serde(default = "yes")]
    pub set_up: bool,
    pub lights: Vec<Light>,
    pub output: Output,
    pub mode: Mode,
    pub effect: Effect,
    /// Which show to play, by its id.
    pub show: String,
    /// Shows people made themselves.
    pub own: Vec<Own>,
    /// 0 to 1.
    pub brightness: f32,
    pub beat_strength: f32,
    pub speed: f32,
    /// Thousandths of a second the lights wait, for speakers that play late.
    pub delay: u32,
    pub follow: Follow,
    pub updates: Updates,
    pub phones: crate::remote::Phones,
    pub dj: crate::dj::Settings,
    pub screen: crate::screen::Settings,
    /// What the Home page shows, from left to right and top to bottom.
    #[serde(deserialize_with = "known_parts")]
    pub home: Vec<Part>,
    /// How wide each part of Home is. The whole width if it isn't here.
    #[serde(default, deserialize_with = "known_sizes")]
    pub home_sizes: BTreeMap<Part, Size>,
    /// Guards the Settings page.
    pub lock: crate::guard::Lock,
    /// Colours the user chose for particular songs.
    pub songs: BTreeMap<String, Vec<Rgb>>,
}

/// Something the Home page can show.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub enum Part {
    Stage,
    Music,
    Brightness,
    Effects,
    Shows,
    Colours,
    Dj,
    Tags,
    Jellyfin,
}

impl Part {
    pub const ALL: [Part; 9] = [Part::Stage, Part::Music, Part::Brightness, Part::Effects, Part::Shows, Part::Colours, Part::Dj, Part::Tags, Part::Jellyfin];
    pub fn usual() -> Vec<Part> {
        vec![Part::Stage, Part::Music, Part::Effects]
    }
    pub fn usual_sizes() -> BTreeMap<Part, Size> {
        [(Part::Music, Size::Half), (Part::Effects, Size::Half)].into()
    }
    /// The part that already has this one in it, so the page doesn't need both.
    pub fn inside(self) -> Option<Part> {
        match self {
            Part::Brightness => Some(Part::Effects),
            Part::Dj => Some(Part::Music),
            _ => None,
        }
    }
    pub fn tidy(parts: &mut Vec<Part>) {
        let all = parts.clone();
        parts.retain(|p| p.inside().is_none_or(|q| !all.contains(&q)));
    }
    pub fn label(self) -> &'static str {
        ["Your lights", "Now playing", "Brightness", "Effects", "Light shows", "Colours", "DJ", "DJ tags", "Jellyfin"][self as usize]
    }
    pub fn about(self) -> &'static str {
        [
            "A picture of what each light is doing",
            "The song and its colours, play and skip, and your own mix",
            "How bright every light is",
            "Smart, Flow, Wave and the rest, and how bright the lights are",
            "Disco, Ocean, Fireworks and the rest",
            "Turn every light one colour",
            "Start, skip and stop your own mix",
            "Buttons that play your sentences and sound files",
            "What a Jellyfin player is playing, and buttons for it",
        ][self as usize]
    }
}

/// Leaves out parts this version doesn't have, and repeats.
fn known_parts<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Part>, D::Error> {
    let mut parts: Vec<Part> = vec![];
    for v in Vec::<serde_json::Value>::deserialize(d)? {
        match serde_json::from_value(v) {
            Ok(p) if !parts.contains(&p) => parts.push(p),
            _ => {}
        }
    }
    Part::tidy(&mut parts);
    Ok(parts)
}

/// Leaves out what this version doesn't have.
fn known_sizes<'de, D: serde::Deserializer<'de>>(d: D) -> Result<BTreeMap<Part, Size>, D::Error> {
    let all = BTreeMap::<String, serde_json::Value>::deserialize(d)?;
    Ok(all.into_iter().filter_map(|(k, v)| Some((serde_json::from_value(k.into()).ok()?, serde_json::from_value(v).ok()?))).collect())
}

fn yes() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Config {
            set_up: false,
            lights: Self::row_of_lights(4, PRESETS[5].1),
            output: Output::default(),
            mode: Mode::Auto,
            effect: Effect::Smart,
            show: shows::SHOWS[0].id.into(),
            own: vec![],
            brightness: 1.0,
            beat_strength: 0.6,
            speed: 0.5,
            delay: 0,
            follow: Follow::default(),
            updates: Updates::Auto,
            phones: Default::default(),
            dj: Default::default(),
            screen: Default::default(),
            home: Part::usual(),
            home_sizes: Part::usual_sizes(),
            lock: Default::default(),
            songs: BTreeMap::new(),
        }
    }
}

impl Config {
    /// Identical lights, one after another. As many as fit.
    pub fn row_of_lights(count: usize, channels: &[Role]) -> Vec<Light> {
        let size = channels.len().max(1);
        (0..count.min(512 / size))
            .map(|i| Light {
                name: format!("Light {}", i + 1),
                address: (1 + i * size) as u16,
                channels: channels.to_vec(),
                colour: [255, 120, 30],
                reach: Reach::default(),
            })
            .collect()
    }

    /// Any show, ready-made or not.
    pub fn show(&self, id: &str) -> Option<Show<'_>> {
        self.own.iter().find(|o| o.id == id).map(Own::show).or_else(|| shows::find(id).cloned())
    }

    /// The show to play in Light shows.
    pub fn now_showing(&self) -> Show<'_> {
        self.show(&self.show).unwrap_or_else(|| shows::SHOWS[0].clone())
    }

    /// The speed in use. Shows people made have one of their own.
    pub fn pace(&self) -> f32 {
        self.own.iter().find(|o| self.mode == Mode::Show && o.id == self.show).map_or(self.speed, |o| o.speed)
    }

    pub fn pace_mut(&mut self) -> &mut f32 {
        self.own.iter_mut().find(|o| self.mode == Mode::Show && o.id == self.show).map_or(&mut self.speed, |o| &mut o.speed)
    }

    pub fn remove_light(&mut self, i: usize) {
        self.lights.remove(i);
        for o in self.own.iter_mut().filter(|o| i < o.lights.len()) {
            o.lights.remove(i);
        }
    }

    pub fn path() -> PathBuf {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("SongLight").join("settings.json")
    }

    pub fn load() -> Config {
        let path = Self::path();
        let Ok(text) = std::fs::read_to_string(&path) else { return Config::default() };
        match serde_json::from_str::<Config>(&text) {
            Ok(c) => c.cleaned(),
            Err(e) => {
                crate::report::note("Settings", &format!("Settings could not be read, so they started again ({e})"));
                // Keep the unreadable file so nothing is lost.
                let _ = std::fs::rename(&path, path.with_extension("broken.json"));
                Config::default()
            }
        }
    }

    pub fn cleaned(mut self) -> Config {
        let unit = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.5 };
        self.brightness = unit(self.brightness);
        self.beat_strength = unit(self.beat_strength);
        self.speed = unit(self.speed);
        for l in &mut self.lights {
            l.address = l.address.clamp(1, 512);
            l.channels.truncate(64);
        }
        self.songs.retain(|_, c| !c.is_empty());
        self.own.truncate(MOST_SHOWS);
        self.own.iter_mut().for_each(Own::clean);
        self
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(tmp, path)
    }

    /// First address after every existing light, if `len` channels still fit.
    pub fn next_address(&self, len: usize) -> Option<u16> {
        let next = self.lights.iter().map(|l| l.last() + 1).max().unwrap_or(1);
        (next + len.max(1) - 1 <= 512).then_some(next as u16)
    }

    /// What is wrong with a light's address, in words.
    pub fn address_problem(&self, i: usize) -> Option<String> {
        let l = &self.lights[i];
        if l.last() > 512 {
            return Some(format!("Runs past channel 512 (ends at {})", l.last()));
        }
        self.lights.iter().enumerate().find_map(|(j, o)| {
            let overlaps = l.address as usize <= o.last() && o.address as usize <= l.last();
            let copy = l.address == o.address && l.channels == o.channels; // deliberately doubled up
            (j != i && overlaps && !copy).then(|| format!("Shares channels with {}", o.name))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_new_people_see_the_guide() {
        assert!(!Config::default().set_up);
        assert!(serde_json::from_str::<Config>("{}").unwrap().set_up);
        let half_done = serde_json::to_string(&Config::default()).unwrap();
        assert!(!serde_json::from_str::<Config>(&half_done).unwrap().set_up);
    }

    #[test]
    fn a_row_of_lights_never_overlaps_or_overruns() {
        for (_, ch) in PRESETS {
            let cfg = Config { lights: Config::row_of_lights(1000, ch), ..Default::default() };
            assert_eq!(cfg.lights.len(), 512 / ch.len());
            assert!((0..cfg.lights.len()).all(|i| cfg.address_problem(i).is_none()));
        }
    }

    #[test]
    fn home_keeps_its_order_and_skips_what_it_does_not_know() {
        let c: Config = serde_json::from_str(r#"{"home":["Dj","Stage","SomethingNewer","Dj"]}"#).unwrap();
        assert_eq!(c.home, [Part::Dj, Part::Stage]);
        assert_eq!(serde_json::from_str::<Config>("{}").unwrap().home, Part::usual());
        let home = |s: &str| serde_json::from_str::<Config>(s).unwrap().home;
        assert_eq!(home(r#"{"home":["Stage","Brightness","Effects","Colours"]}"#), [Part::Stage, Part::Effects, Part::Colours]);
        assert_eq!(home(r#"{"home":["Dj","Stage","Music"]}"#), [Part::Stage, Part::Music]);
        assert_eq!(home(r#"{"home":["Brightness","Stage"]}"#), [Part::Brightness, Part::Stage]);
        assert_eq!(serde_json::from_str::<Config>(r#"{"home":[]}"#).unwrap().home, []);
        // Pages arranged before there were sizes look the same as they did.
        assert!(c.home_sizes.is_empty());
        let c: Config = serde_json::from_str(r#"{"home_sizes":{"Dj":"Half","Newer":"Half","Stage":"Tiny"}}"#).unwrap();
        assert_eq!(c.home_sizes, [(Part::Dj, Size::Half)].into());
        assert_eq!(serde_json::from_str::<Config>(&serde_json::to_string(&c).unwrap()).unwrap().home_sizes, c.home_sizes);
    }
}
