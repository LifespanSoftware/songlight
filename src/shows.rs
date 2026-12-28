//! Ready-made light shows, with their own colours and movement. They run with or
//! without music.
use crate::engine::{sample, Look};
use crate::model::Rgb;
use std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Party,
    Calm,
    Seasonal,
}

impl Group {
    pub const ALL: [Group; 3] = [Group::Party, Group::Calm, Group::Seasonal];
    pub fn label(self) -> &'static str {
        match self {
            Group::Party => "Party",
            Group::Calm => "Calm",
            Group::Seasonal => "Seasonal",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Motion {
    // These move on the beat, or at a steady pace when there isn't one.
    /// Every light has its own colour, and the colours move along.
    Step,
    /// All lights together.
    Pulse,
    Chase,
    /// Alternate lights swap colours.
    Split,
    /// One light runs back and forth.
    Bounce,
    /// Lights come on one by one.
    Fill,
    /// One light at a time flares and fades.
    Burst,
    // These take their own time.
    /// Colours cross the lights, each taking this many seconds.
    Drift(f32),
    /// Drift, with brightness rolling along too.
    Wave(f32),
    Breathe,
    /// Fire. The number is how deep it dips.
    Flicker(f32),
    /// The first colour, with sparkles of the others.
    Twinkle,
}

impl Motion {
    fn on_the_beat(self) -> bool {
        use Motion::*;
        matches!(self, Step | Pulse | Chase | Split | Bounce | Fill | Burst)
    }
}

#[derive(PartialEq, Debug)]
pub struct Show {
    /// Kept in settings, so never change one.
    pub id: &'static str,
    pub name: &'static str,
    pub hint: &'static str,
    pub group: Group,
    pub colours: &'static [Rgb],
    motion: Motion,
}

impl Show {
    pub fn follows_beat(&self) -> bool {
        self.motion.on_the_beat()
    }
}

const fn show(id: &'static str, name: &'static str, group: Group, motion: Motion, colours: &'static [Rgb], hint: &'static str) -> Show {
    Show { id, name, hint, group, colours, motion }
}

use Group::*;
use Motion::*;
#[rustfmt::skip]
pub const SHOWS: &[Show] = &[
    show("disco", "Disco", Party, Step, &[[255, 0, 0], [255, 200, 0], [0, 255, 0], [0, 200, 255], [40, 0, 255], [255, 0, 200]],
        "Every light a different colour, moving along on the beat"),
    show("club", "Club", Party, Chase, &[[255, 0, 180], [0, 60, 255], [0, 230, 255], [130, 0, 255]],
        "A bright light runs through deep blues and pinks"),
    show("neon", "Neon", Party, Split, &[[255, 0, 130], [0, 240, 255]],
        "Hot pink and cyan swap places on the beat"),
    show("rock", "Rock", Party, Pulse, &[[255, 0, 0], [255, 90, 0], [255, 0, 0], [255, 190, 110]],
        "All lights hit together in red, orange and warm white"),
    show("scanner", "Scanner", Party, Bounce, &[[0, 255, 40], [150, 0, 255], [0, 120, 255]],
        "One light sweeps back and forth"),
    show("build-up", "Build-up", Party, Fill, &[[0, 90, 255], [255, 0, 200], [255, 120, 0], [0, 255, 150]],
        "Lights come on one by one, then start again in a new colour"),
    show("sunset", "Sunset", Calm, Drift(9.0), &[[255, 70, 0], [255, 20, 70], [170, 0, 190], [255, 130, 10]],
        "Orange, pink and violet drift slowly across the lights"),
    show("ocean", "Ocean", Calm, Wave(8.0), &[[0, 40, 255], [0, 190, 255], [0, 255, 180], [0, 90, 255]],
        "Slow waves of blue and turquoise"),
    show("aurora", "Aurora", Calm, Wave(11.0), &[[0, 255, 90], [0, 255, 190], [90, 40, 255], [190, 0, 255]],
        "Green and violet, like the northern lights"),
    show("rainbow", "Rainbow", Calm, Drift(5.0), &[[255, 0, 0], [255, 200, 0], [0, 255, 0], [0, 255, 255], [0, 0, 255], [255, 0, 255]],
        "Every colour, moving gently along"),
    show("romance", "Romance", Calm, Breathe, &[[255, 20, 60], [255, 60, 120], [200, 0, 90]],
        "Reds and pinks that breathe slowly in and out"),
    show("candlelight", "Candlelight", Calm, Flicker(0.4), &[[255, 130, 30], [255, 95, 10]],
        "A soft, warm flicker"),
    show("fireplace", "Fireplace", Calm, Flicker(0.75), &[[255, 30, 0], [255, 120, 0]],
        "Glowing reds and oranges, livelier than candlelight"),
    show("starry-night", "Starry night", Calm, Twinkle, &[[10, 20, 255], [200, 220, 255]],
        "Deep blue with lights that twinkle"),
    show("christmas", "Christmas", Seasonal, Split, &[[255, 0, 0], [0, 255, 0], [255, 170, 70], [0, 255, 0]],
        "Red, green and gold take turns"),
    show("halloween", "Halloween", Seasonal, Flicker(0.85), &[[255, 70, 0], [130, 0, 255]],
        "Orange and violet, flickering like a pumpkin"),
    show("fireworks", "Fireworks", Seasonal, Burst, &[[255, 170, 70], [255, 0, 60], [0, 160, 255], [0, 255, 100], [220, 0, 255], [255, 255, 255]],
        "Bursts of colour that fade away in the dark"),
];

pub fn find(id: &str) -> Option<&'static Show> {
    SHOWS.iter().find(|s| s.id == id)
}

/// Steps that come sooner than this are skipped. It is a little more than the beat
/// detector's own limit, because a fade can bring two flashes closer together.
const MIN_GAP: f32 = 0.37;

/// Where a show has got to.
#[derive(Default)]
pub struct Player {
    id: &'static str,
    /// Seconds, stretched by the speed setting.
    time: f32,
    step: u64,
    since: f32,
    hit: f32,
}

/// A steady number from 0 to 1 for each pair.
pub(crate) fn chance(a: u64, b: u64) -> f32 {
    let mut h = (a.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ b).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 29)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((h ^ (h >> 32)) & 0xFFFF) as f32 / 65535.0
}

/// Wanders smoothly between 0 and 1, turning at most once per whole number.
fn wander(which: u64, at: f32) -> f32 {
    let (i, t) = (at.max(0.0) as u64, at.max(0.0).fract());
    let (a, b) = (chance(which, i), chance(which, i + 1));
    a + (b - a) * t * t * (3.0 - 2.0 * t)
}

impl Player {
    /// What each of `n` lights should do, and how quickly colour and brightness change.
    /// `beat` is `None` when there is no beat to follow, or whether one is landing now.
    pub fn play(&mut self, show: &'static Show, dt: f32, n: usize, speed: f32, strength: f32, beat: Option<bool>) -> (Vec<Look>, f32, f32) {
        if self.id != show.id {
            *self = Player { id: show.id, since: self.since, ..Default::default() };
        }
        // Half speed to four times, with the show's own pace in the middle.
        // Flames and stars would flash if they went over double.
        let top = if matches!(show.motion, Flicker(_) | Twinkle) { 2.0 } else { 4.0f32 };
        let pace = if speed > 0.5 { top.powf(speed * 2.0 - 1.0) } else { 4f32.powf(speed - 0.5) };
        self.time += dt * pace;
        self.since += dt;
        self.hit *= (-dt / 0.22).exp();
        let due = beat.unwrap_or(self.since >= 0.68 / pace);
        // Never flash more than three times a second.
        if due && self.since >= MIN_GAP {
            self.step += 1;
            self.since = 0.0;
            self.hit = 1.0;
        }

        let colours: Vec<[f32; 3]> = show.colours.iter().map(|c| c.map(|k| k as f32 / 255.0)).collect();
        let count = colours.len();
        let at = |i: u64| colours[(i % count as u64) as usize];
        let (t, step, many) = (self.time, self.step, n.max(1) as u64);
        // Shows need more contrast than automatic mode to read as movement.
        let dim = 1.0 - (strength * 1.5).min(0.95);
        let swell = dim + (1.0 - dim) * self.hit;
        // One loop of the colours takes the same time however many there are.
        let drift = |each: f32, place: f32| sample(&colours, t / (each * count as f32) + place * 0.6);

        let looks = (0..n as u64)
            .map(|i| {
                let place = i as f32 / many as f32;
                let (rgb, level) = match show.motion {
                    Step => (at(step + i), 0.4 + 0.6 * swell),
                    Pulse => (at(step / 4), swell),
                    Split => (at(step / 2 + i % 2), 0.4 + 0.6 * swell),
                    Chase => {
                        let round = step / many;
                        if step % many == i { (at(round), 1.0) } else { (at(round + 1), dim) }
                    }
                    Bounce => {
                        let turn = (2 * many).saturating_sub(2).max(1);
                        let p = step % turn;
                        (at(step / turn), if p.min(turn - p) == i { 1.0 } else { dim * 0.6 })
                    }
                    Fill => (at(step / many), if i <= step % many { 1.0 } else { dim * 0.4 }),
                    Burst => {
                        // Every light gets a turn each round, in a new order each time.
                        let turn = |round: u64| {
                            let me = (chance(round, i), i);
                            round * many + (0..many).filter(|&j| (chance(round, j), j) < me).count() as u64
                        };
                        // Keep the colour of its own last burst while it fades.
                        let round = step / many;
                        let last = Some(turn(round)).filter(|&s| s <= step).or_else(|| round.checked_sub(1).map(turn));
                        (at((chance(last.unwrap_or(0), 11) * 97.0) as u64), if last == Some(step) { self.hit } else { 0.0 })
                    }
                    Drift(each) => (drift(each, place), 0.9),
                    Wave(each) => (drift(each, place), 0.6 + 0.4 * (t * 0.9 - place * TAU).sin()),
                    Breathe => {
                        // Change colour while dimmest.
                        let breath = t / 6.0;
                        (at(breath as u64), 0.25 + 0.75 * (0.5 - 0.5 * (breath * TAU).cos()))
                    }
                    Flicker(depth) => {
                        let k = wander(i + 50, t * 0.8);
                        let (a, b) = (at(0), at(1));
                        ([0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * k), 1.0 - depth * wander(i, t * 2.4))
                    }
                    Twinkle => {
                        let x = t * 0.4 + chance(i, 3) * 9.0;
                        let shine = if chance(i, 100 + x as u64) > 0.4 { (x.fract() * TAU / 2.0).sin().powi(4) } else { 0.0 };
                        let (a, b) = (at(0), at(1));
                        ([0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * shine), 0.3 + 0.7 * shine)
                    }
                };
                Look { rgb, level }
            })
            .collect();
        match show.motion {
            Step | Split | Pulse => (looks, 0.1, 0.08),
            Chase | Fill => (looks, 0.09, 0.18),
            Bounce => (looks, 0.09, 0.4),
            Burst => (looks, 0.03, 0.45),
            _ => (looks, 0.15, 0.1),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::AudioState;
    use crate::engine::Engine;
    use crate::model::{Config, Mode};

    /// Every frame of a show, at 40 a second. `gap` is the time between beats, if any.
    fn run(s: &Show, lights: usize, speed: f32, gap: Option<f32>, secs: f32) -> Vec<Vec<Look>> {
        let mut cfg = Config { mode: Mode::Show, show: s.id.into(), speed, beat_strength: 1.0, ..Default::default() };
        let one = cfg.lights[0].clone();
        cfg.lights = vec![one; lights];
        let (mut e, mut a, mut clock) = (Engine::default(), AudioState { working: true, ..Default::default() }, 0.0);
        (0..(secs / 0.025) as usize)
            .map(|_| {
                clock += 0.025;
                if gap.is_some_and(|g| clock >= g) {
                    clock = 0.0;
                    a.beats += 1;
                }
                e.step(0.025, &cfg, None, &a, false, None)
            })
            .collect()
    }

    /// The most times this rises and falls by a tenth within any second.
    fn flashes(levels: &[f32]) -> usize {
        let (mut low, mut high, mut up, mut at) = (levels[0], levels[0], false, vec![]);
        for (i, &v) in levels.iter().enumerate() {
            if up {
                high = high.max(v);
                if v < high - 0.1 {
                    (up, low) = (false, v);
                    at.push(i);
                }
            } else {
                low = low.min(v);
                if v > low + 0.1 {
                    (up, high) = (true, v);
                }
            }
        }
        at.iter().map(|&s| at.iter().filter(|&&x| x >= s && x < s + 40).count()).max().unwrap_or(0)
    }

    #[test]
    fn ids_are_unique_and_every_show_has_colours() {
        for (i, s) in SHOWS.iter().enumerate() {
            assert!(SHOWS[..i].iter().all(|o| o.id != s.id && o.name != s.name), "{}", s.id);
            assert!(s.colours.len() > 1);
            assert_eq!(find(s.id), Some(s));
        }
        assert!(find(&Config::default().show).is_some());
    }

    #[test]
    fn every_show_moves_without_music_on_any_number_of_lights() {
        for s in SHOWS {
            for lights in [0, 1, 2, 4, 13] {
                let f = run(s, lights, 0.5, None, 20.0);
                assert!(f.iter().flatten().all(|l| l.level.is_finite() && l.rgb.iter().all(|c| (0.0..=1.0).contains(c))), "{}", s.id);
                for i in 0..lights {
                    let light = |x: &Vec<Look>| x[i].rgb.map(|c| c * x[i].level);
                    let far = f[200..].iter().map(|x| (0..3).map(|c| (light(x)[c] - light(&f[199])[c]).abs()).fold(0.0, f32::max)).fold(0.0, f32::max);
                    assert!(far > 0.1, "{} with {lights} lights: light {i} never changes", s.id);
                }
            }
        }
    }

    #[test]
    fn no_show_flashes_more_than_three_times_a_second() {
        for s in SHOWS {
            for lights in [1, 4, 8] {
                // Faster beats than the detector ever gives, and beats that come and go.
                for gap in [None, Some(0.2), Some(0.35), Some(2.6)] {
                    let f = run(s, lights, 1.0, gap, 30.0);
                    for i in 0..lights {
                        let n = flashes(&f.iter().map(|x| x[i].level).collect::<Vec<_>>());
                        assert!(n <= 3, "{} flashes light {i} of {lights} {n} times a second, beats {gap:?}", s.id);
                    }
                    let room = flashes(&f.iter().map(|x| x.iter().map(|l| l.level).sum::<f32>() / lights as f32).collect::<Vec<_>>());
                    assert!(room <= 3, "{} flashes the room {room} times a second, beats {gap:?}", s.id);
                }
            }
        }
    }

    #[test]
    fn party_shows_follow_the_beat() {
        let mut p = Player::default();
        let club = find("club").unwrap();
        for i in 0..400 {
            p.play(club, 0.025, 4, 0.5, 0.6, Some(i % 40 == 39));
        }
        assert_eq!(p.step, 10);
        // Without one they keep going by themselves.
        for _ in 0..400 {
            p.play(club, 0.025, 4, 0.5, 0.6, None);
        }
        assert!((22..=26).contains(&p.step), "{}", p.step);
        assert!(club.follows_beat() && !find("ocean").unwrap().follows_beat());
    }
}
