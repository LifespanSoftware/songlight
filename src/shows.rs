//! Ready-made light shows, with their own colours and movement. They run with or
//! without music. The ones people make themselves play here too.
use crate::engine::{sample, Look};
use crate::model::Rgb;
use std::borrow::Cow;
use std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Party,
    Calm,
    Seasonal,
    /// Made by the person using the app.
    Yours,
}

impl Group {
    /// The ready-made ones.
    pub const ALL: [Group; 3] = [Group::Party, Group::Calm, Group::Seasonal];
    pub fn label(self) -> &'static str {
        match self {
            Group::Party => "Party",
            Group::Calm => "Calm",
            Group::Seasonal => "Seasonal",
            Group::Yours => "Yours",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Motion {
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
    /// The two halves of the room take turns.
    Sides,
    /// From the middle out to both ends.
    Mirror,
    /// All lights together, in a new colour each time. Marks a drop.
    Hit,
    // These take their own time.
    /// Nothing moves.
    Still,
    /// Colours cross the lights, each taking this many seconds.
    Drift(f32),
    /// Drift, with brightness rolling along too.
    Wave(f32),
    Breathe,
    /// Fire. The number is how deep it dips.
    Flicker(f32),
    /// The first colour, with sparkles of the others.
    Twinkle,
    /// A bright head with a fading tail glides along, taking this many seconds.
    Comet(f32),
    /// Dim and drifting, with a flash of the last colour now and then.
    Storm,
}

impl Motion {
    pub(crate) fn on_the_beat(self) -> bool {
        use Motion::*;
        matches!(self, Step | Pulse | Chase | Split | Bounce | Fill | Burst | Sides | Mirror | Hit)
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Show<'a> {
    /// Kept in settings, so never change one.
    pub id: &'a str,
    pub name: &'a str,
    pub hint: &'a str,
    pub group: Group,
    pub colours: &'a [Rgb],
    /// Taken in turn, a few bars each.
    pub(crate) motions: Cow<'a, [Motion]>,
    /// Colours for one light each. A light without any uses the show's.
    pub(crate) lights: &'a [Vec<Rgb>],
}

impl Show<'_> {
    pub fn follows_beat(&self) -> bool {
        self.motions[0].on_the_beat()
    }
}

const fn show(id: &'static str, name: &'static str, group: Group, motions: &'static [Motion], colours: &'static [Rgb], hint: &'static str) -> Show<'static> {
    Show { id, name, hint, group, colours, motions: Cow::Borrowed(motions), lights: &[] }
}

use Group::*;
use Motion::*;
/// Steps before a show moves on to its next motion: eight bars.
const SCENE: u64 = 32;
/// How long it marks a drop: two bars.
const LIFT: u64 = 8;

#[rustfmt::skip]
pub const SHOWS: &[Show<'static>] = &[
    show("disco", "Disco", Party, &[Step, Sides, Chase, Split], &[[255, 0, 0], [255, 200, 0], [0, 255, 0], [0, 200, 255], [40, 0, 255], [255, 0, 200]],
        "Every light a different colour, moving and swapping sides on the beat"),
    show("club", "Club", Party, &[Chase, Split, Mirror, Step], &[[255, 0, 180], [0, 60, 255], [0, 230, 255], [130, 0, 255]],
        "Deep blues and pinks that chase, split and open out from the middle"),
    show("neon", "Neon", Party, &[Split, Chase, Sides, Mirror], &[[255, 0, 130], [0, 240, 255]],
        "Hot pink and cyan swap places, chase and trade sides"),
    show("rock", "Rock", Party, &[Pulse, Sides, Pulse, Split], &[[255, 0, 0], [255, 90, 0], [255, 0, 0], [255, 190, 110]],
        "Big hits in red, orange and warm white, together and side to side"),
    show("scanner", "Scanner", Party, &[Bounce, Mirror], &[[0, 255, 40], [150, 0, 255], [0, 120, 255]],
        "One light sweeps back and forth, then out from the middle"),
    show("build-up", "Build-up", Party, &[Fill, Pulse, Fill, Mirror], &[[0, 90, 255], [255, 0, 200], [255, 120, 0], [0, 255, 150]],
        "Lights come on one by one, then all pulse together"),
    show("rave", "Rave", Party, &[Mirror, Chase, Split, Burst], &[[0, 255, 60], [255, 0, 255], [0, 200, 255], [255, 240, 0]],
        "Acid green, magenta and yellow, always changing"),
    show("eighties", "Eighties", Party, &[Sides, Step, Fill, Bounce], &[[255, 0, 150], [120, 0, 255], [0, 220, 255], [255, 110, 40]],
        "Synth colours that trade sides and sweep across"),
    show("latin", "Latin", Party, &[Step, Mirror, Split, Chase], &[[255, 40, 0], [255, 180, 0], [255, 0, 110], [0, 230, 120]],
        "Hot reds, golds and greens that dance around the room"),
    show("comet", "Comet", Party, &[Comet(4.0)], &[[0, 140, 255], [170, 0, 255], [0, 255, 200]],
        "A bright light glides across with a glowing tail"),
    show("sunset", "Sunset", Calm, &[Drift(9.0)], &[[255, 70, 0], [255, 20, 70], [170, 0, 190], [255, 130, 10]],
        "Orange, pink and violet drift slowly across the lights"),
    show("ocean", "Ocean", Calm, &[Wave(8.0)], &[[0, 40, 255], [0, 190, 255], [0, 255, 180], [0, 90, 255]],
        "Slow waves of blue and turquoise"),
    show("aurora", "Aurora", Calm, &[Wave(11.0)], &[[0, 255, 90], [0, 255, 190], [90, 40, 255], [190, 0, 255]],
        "Green and violet, like the northern lights"),
    show("rainbow", "Rainbow", Calm, &[Drift(5.0)], &[[255, 0, 0], [255, 200, 0], [0, 255, 0], [0, 255, 255], [0, 0, 255], [255, 0, 255]],
        "Every colour, moving gently along"),
    show("romance", "Romance", Calm, &[Breathe], &[[255, 20, 60], [255, 60, 120], [200, 0, 90]],
        "Reds and pinks that breathe slowly in and out"),
    show("candlelight", "Candlelight", Calm, &[Flicker(0.4)], &[[255, 130, 30], [255, 95, 10]],
        "A soft, warm flicker"),
    show("fireplace", "Fireplace", Calm, &[Flicker(0.75)], &[[255, 30, 0], [255, 120, 0]],
        "Glowing reds and oranges, livelier than candlelight"),
    show("starry-night", "Starry night", Calm, &[Twinkle], &[[10, 20, 255], [200, 220, 255]],
        "Deep blue with lights that twinkle"),
    show("sunrise", "Sunrise", Calm, &[Wave(14.0)], &[[255, 60, 20], [255, 140, 40], [255, 190, 110], [255, 90, 90]],
        "Warm gold and peach that brighten and soften"),
    show("forest", "Forest", Calm, &[Drift(10.0)], &[[0, 200, 40], [90, 255, 0], [0, 160, 90], [200, 200, 40]],
        "Greens with patches of sunlight"),
    show("lava-lamp", "Lava lamp", Calm, &[Wave(7.0)], &[[255, 0, 40], [255, 90, 0], [200, 0, 160]],
        "Slow blobs of red, orange and purple"),
    show("storm", "Storm", Calm, &[Storm], &[[20, 30, 160], [60, 20, 150], [215, 225, 255]],
        "Dark, rolling blues with a flash of lightning now and then"),
    show("christmas", "Christmas", Seasonal, &[Split, Step, Chase], &[[255, 0, 0], [0, 255, 0], [255, 170, 70], [0, 255, 0]],
        "Red, green and gold take turns"),
    show("halloween", "Halloween", Seasonal, &[Flicker(0.85)], &[[255, 70, 0], [130, 0, 255]],
        "Orange and violet, flickering like a pumpkin"),
    show("fireworks", "Fireworks", Seasonal, &[Burst], &[[255, 170, 70], [255, 0, 60], [0, 160, 255], [0, 255, 100], [220, 0, 255], [255, 255, 255]],
        "Bursts of colour that fade away in the dark"),
    show("new-year", "New Year", Seasonal, &[Burst, Split, Mirror], &[[255, 180, 60], [255, 235, 190], [190, 210, 255]],
        "Gold and silver bursts that swap and open out"),
    show("winter", "Winter", Seasonal, &[Twinkle], &[[40, 120, 255], [235, 245, 255]],
        "Icy blue with sparkles of snow white"),
    show("carnival", "Carnival", Seasonal, &[Step, Sides, Bounce, Mirror], &[[0, 200, 60], [255, 200, 0], [150, 0, 255], [255, 60, 0]],
        "Bright greens, golds and purples on parade"),
];

pub fn find(id: &str) -> Option<&'static Show<'static>> {
    SHOWS.iter().find(|s| s.id == id)
}

/// Steps that come sooner than this are skipped. It is a little more than the beat
/// detector's own limit, because a fade can bring two flashes closer together.
const MIN_GAP: f32 = 0.37;

/// Where a show has got to.
#[derive(Default)]
pub struct Player {
    id: String,
    /// Seconds, stretched by the speed setting.
    time: f32,
    step: u64,
    /// Places moved along the lights. The speed setting decides how many a step gets.
    moves: u64,
    between: bool,
    /// The motion has only just begun.
    fresh: bool,
    /// Seconds between the last two steps.
    gap: f32,
    /// Drops counted so far, and the steps that mark the last one.
    drops: Option<u64>,
    lift: (u64, u64),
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
    /// `drops` counts the times the music has dropped. `beat` is `None` when there is no beat to follow, or whether one is landing now.
    pub fn play(&mut self, show: &Show, dt: f32, n: usize, speed: f32, strength: f32, beat: Option<bool>, drops: u64) -> (Vec<Look>, f32, f32) {
        if self.id != show.id {
            *self = Player { id: show.id.into(), since: self.since, gap: self.gap, drops: self.drops, ..Default::default() };
        }
        // Half speed to four times, with the show's own pace in the middle.
        // Flames, stars and comets would flash if they went over double.
        let top = if matches!(show.motions[0], Flicker(_) | Twinkle | Storm | Comet(_)) { 2.0 } else { 4.0f32 };
        let pace = if speed > 0.5 { top.powf(speed * 2.0 - 1.0) } else { 4f32.powf(speed - 0.5) };
        self.time += dt * pace;
        self.since += dt;
        self.hit *= (-dt / 0.22).exp();
        let due = beat.unwrap_or(self.since >= 0.68 / pace);
        if self.drops.replace(drops).is_some_and(|was| drops > was) {
            self.lift = (self.step + 1, self.step + 1 + LIFT);
        }
        let motion_at = |step: u64| match show.motions[(step / SCENE) as usize % show.motions.len()] {
            m if m.on_the_beat() && (self.lift.0..self.lift.1).contains(&step) => Hit,
            m => m,
        };
        // Never flash more than three times a second. A change of motion can add a flash
        // of its own, so there is a longer rest before and after one.
        let (motion, next) = (motion_at(self.step), motion_at(self.step + 1));
        let rest = if self.fresh || next != motion { MIN_GAP * 2.2 } else { MIN_GAP };
        let stepped = due && self.since >= rest;
        if stepped {
            self.step += 1;
            // Slow speeds move every other step, and fast ones twice in each. With only a
            // few lights that would flash each one too often.
            self.fresh = next != motion;
            self.moves += (speed > 0.3 || self.step % 2 == 0) as u64;
            self.between = false;
            self.gap = self.since.min(2.0);
            self.since = 0.0;
            self.hit = 1.0;
        } else if speed > 0.7 && n > 7 && !self.fresh && next == motion && !self.between && self.since >= (self.gap / 2.0).max(MIN_GAP / 2.0) {
            self.moves += 1;
            self.between = true;
        }
        let motion = if stepped { next } else { motion };

        let ready = |c: &[Rgb]| c.iter().map(|c| c.map(|k| k as f32 / 255.0)).collect::<Vec<[f32; 3]>>();
        let shared = ready(show.colours);
        let own: Vec<_> = show.lights.iter().map(|c| ready(c)).collect();
        let (t, step, moves, many) = (self.time, self.step, self.moves, n.max(1) as u64);
        // Shows need more contrast than automatic mode to read as movement.
        let dim = 1.0 - (strength * 1.5).min(0.95);
        let swell = dim + (1.0 - dim) * self.hit;

        let looks = (0..n as u64)
            .map(|i| {
                let place = i as f32 / many as f32;
                // A light with its own colours goes through them from the first, wherever it is.
                let (colours, apart) = match own.get(i as usize) {
                    Some(mine) if !mine.is_empty() => (mine, 0),
                    _ => (&shared, 1),
                };
                let count = colours.len();
                let at = |i: u64| colours[(i % count as u64) as usize];
                let along = place * apart as f32;
                // One loop of the colours takes the same time however many there are.
                let drift = |each: f32| sample(colours, t / (each * count as f32) + along * 0.6);
                let (rgb, level) = match motion {
                    Still => (at(i * apart), 1.0),
                    Step => (at(step + i * apart), 0.4 + 0.6 * swell),
                    Pulse => (at(step / 4), swell),
                    Split => (at(step / 2 + i % 2 * apart), 0.4 + 0.6 * swell),
                    Chase => {
                        let round = moves / many;
                        if moves % many == i { (at(round), 1.0) } else { (at(round + apart), dim) }
                    }
                    Bounce => {
                        let turn = (2 * many).saturating_sub(2).max(1);
                        let p = moves % turn;
                        (at(moves / turn), if p.min(turn - p) == i { 1.0 } else { dim * 0.6 })
                    }
                    Fill => (at(moves / many), if i <= moves % many { 1.0 } else { dim * 0.4 }),
                    Sides => {
                        let on = (i * 2 >= many) as u64 == step % 2 || many == 1;
                        (at(step / 4 + (i * 2 >= many) as u64 * apart), if on { 1.0 } else { dim * 0.6 })
                    }
                    Mirror => {
                        // Pairs of lights, counted from the middle.
                        let ring = (2 * i + 1).abs_diff(many) / 2;
                        // One move for each pair, then one more, so each has time to rest.
                        let turn = many.div_ceil(2) + 1;
                        (at(step / turn), if step % turn == ring { 1.0 } else { dim * 0.6 })
                    }
                    Hit => (at(step), dim * 0.5 + (1.0 - dim * 0.5) * self.hit),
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
                    Drift(each) => (drift(each), 0.9),
                    Wave(each) => (drift(each), 0.6 + 0.4 * (t * 0.9 - place * TAU).sin()),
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
                    Comet(each) => {
                        // It waits a little off the end before coming round again.
                        let at_once = t / each;
                        let behind = (at_once.fract() * 1.4 - place).max(-0.2);
                        let glow = if behind >= 0.0 { (-behind * 5.0).exp() } else { 1.0 + behind * 5.0 };
                        (at(at_once as u64), 0.04 + 0.96 * glow)
                    }
                    Storm => {
                        // One chance of lightning every two and a half seconds, on some of the lights.
                        let x = t / 2.5;
                        let strikes = chance(x as u64, 21) > 0.45 && chance(x as u64 * 131 + 7, i * 17 + 60) > 0.35;
                        let bolt = if strikes { (-x.fract() * 9.0).exp() } else { 0.0 };
                        let (a, b) = (sample(&colours[..(count - 1).max(1)], t / 12.0 + along * 0.5), at(count as u64 - 1));
                        let roll = 0.18 + 0.12 * wander(i + 7, t * 0.5);
                        ([0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * bolt), roll + (1.0 - roll) * bolt)
                    }
                };
                Look { rgb, level }
            })
            .collect();
        match motion {
            Step | Split | Pulse => (looks, 0.1, 0.08),
            Chase | Fill => (looks, 0.09, 0.18),
            Bounce | Sides | Mirror => (looks, 0.09, 0.4),
            Hit => (looks, 0.04, 0.08),
            Storm => (looks, 0.05, 0.12),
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
    use crate::own::{Move, Own};

    /// Every frame of a show, at 40 a second. `gap` is the time between beats, if any.
    fn run(s: &Show, lights: usize, speed: f32, gap: Option<f32>, secs: f32) -> Vec<Vec<Look>> {
        play(Config { mode: Mode::Show, show: s.id.into(), speed, beat_strength: 1.0, ..Default::default() }, lights, gap, secs)
    }

    fn play(mut cfg: Config, lights: usize, gap: Option<f32>, secs: f32) -> Vec<Vec<Look>> {
        let one = cfg.lights[0].clone();
        cfg.lights = vec![one; lights];
        let (mut e, mut a, mut clock) = (Engine::default(), AudioState { working: true, ..Default::default() }, 0.0);
        (0..(secs / 0.025) as usize)
            .map(|_| {
                clock += 0.025;
                if gap.is_some_and(|g| clock >= g) {
                    clock = 0.0;
                    a.beats += 1;
                    // A drop now and then, at awkward moments too.
                    a.drops += (a.beats % 37 == 0) as u64;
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
            assert!(s.colours.len() > 1 && !s.motions.is_empty());
            assert!(s.motions.iter().all(|m| m.on_the_beat() == s.follows_beat()), "{}", s.id);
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
            for (lights, speed) in [1, 2, 3, 4, 5, 6, 8, 12].into_iter().flat_map(|n| [(n, 1.0), (n, 0.75)]) {
                // Faster beats than the detector ever gives, and beats that come and go.
                for gap in [None, Some(0.2), Some(0.35), Some(0.47), Some(2.6)] {
                    // Long enough to see every motion.
                    let f = run(s, lights, speed, gap, 75.0);
                    for i in 0..lights {
                        let n = flashes(&f.iter().map(|x| x[i].level).collect::<Vec<_>>());
                        assert!(n <= 3, "{} flashes light {i} of {lights} {n} times a second at speed {speed}, beats {gap:?}", s.id);
                    }
                    let room = flashes(&f.iter().map(|x| x.iter().map(|l| l.level).sum::<f32>() / lights as f32).collect::<Vec<_>>());
                    assert!(room <= 3, "{} flashes the room {room} times a second, beats {gap:?}", s.id);
                }
            }
        }
    }

    fn own(moves: &[Move], speed: f32) -> Config {
        // Some lights with one colour, some with several, and one that uses the show's.
        let lights = vec![vec![[255, 0, 0]], vec![[0, 0, 255], [255, 255, 255]], vec![], vec![[0, 255, 0], [255, 0, 255], [255, 120, 0]]];
        let o = Own { id: "own-1".into(), moves: moves.to_vec(), each: true, lights, speed, ..Default::default() };
        Config { mode: Mode::Show, show: o.id.clone(), own: vec![o], beat_strength: 1.0, ..Default::default() }
    }

    fn check(cfg: Config, lights: usize, gap: Option<f32>, secs: f32, what: &str) {
        let f = play(cfg, lights, gap, secs);
        assert!(f.iter().flatten().all(|l| l.level.is_finite() && l.rgb.iter().all(|c| (0.0..=1.0).contains(c))), "{what}");
        for i in 0..lights {
            let n = flashes(&f.iter().map(|x| x[i].level).collect::<Vec<_>>());
            assert!(n <= 3, "{what} flashes light {i} of {lights} {n} times a second, beats {gap:?}");
        }
        let room = flashes(&f.iter().map(|x| x.iter().map(|l| l.level).sum::<f32>() / lights as f32).collect::<Vec<_>>());
        assert!(room <= 3, "{what} flashes the room {room} times a second, beats {gap:?}");
    }

    #[test]
    fn no_movement_in_a_show_of_your_own_flashes_too_often() {
        for m in Move::ALL {
            for (lights, speed) in [(1, 1.0), (3, 1.0), (3, 0.75), (8, 1.0)] {
                for gap in [None, Some(0.35), Some(0.47)] {
                    check(own(&[m], speed), lights, gap, 45.0, m.label());
                }
            }
        }
    }

    #[test]
    fn movements_can_follow_each_other_in_any_order() {
        let beat: Vec<Move> = Move::ALL.into_iter().filter(|m| m.on_the_beat()).collect();
        // Each movement after every other one, many shows at once so it stays quick.
        std::thread::scope(|s| {
            for &a in &beat {
                let beat = &beat;
                s.spawn(move || {
                    let order: Vec<Move> = beat.iter().filter(|b| **b != a).flat_map(|b| [a, *b]).collect();
                    for (lights, gap) in [(1, 0.38), (3, 0.38), (3, 0.47), (8, 0.38), (8, 0.47)] {
                        check(own(&order, 1.0), lights, Some(gap), order.len() as f32 * SCENE as f32 * gap * 1.1, a.label());
                    }
                });
            }
        });
    }

    #[test]
    fn each_light_keeps_to_its_own_colours() {
        for m in Move::ALL {
            for x in &play(own(&[m], 0.5), 4, Some(0.5), 40.0)[40..] {
                let [r, g, b] = x[0].rgb;
                assert!(r > 0.95 && g < 0.05 && b < 0.05, "{} turned the red light {:?}", m.label(), x[0].rgb);
                let [r, g, _] = x[1].rgb;
                assert!((r - g).abs() < 0.05, "{} turned the blue and white light {:?}", m.label(), x[1].rgb);
            }
        }
    }

    #[test]
    fn party_shows_follow_the_beat() {
        let mut p = Player::default();
        let club = find("club").unwrap();
        for i in 0..400 {
            p.play(club, 0.025, 4, 0.5, 0.6, Some(i % 40 == 39), 0);
        }
        assert_eq!(p.step, 10);
        // Without one they keep going by themselves.
        for _ in 0..400 {
            p.play(club, 0.025, 4, 0.5, 0.6, None, 0);
        }
        assert!((22..=26).contains(&p.step), "{}", p.step);
        assert!(club.follows_beat() && !find("ocean").unwrap().follows_beat());
    }

    #[test]
    fn party_shows_change_as_they_go_and_mark_a_drop() {
        let club = find("club").unwrap();
        let mut p = Player::default();
        let beat = |p: &mut Player, drops| p.play(club, 0.9, 6, 0.5, 1.0, Some(true), drops).0.iter().map(|l| l.level > 0.5).collect::<Vec<_>>();
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..SCENE * 4 {
            seen.insert(beat(&mut p, 3));
        }
        // Chase lights one, Mirror two, and Split and Step light them all.
        let counts: std::collections::BTreeSet<_> = seen.iter().map(|s| s.iter().filter(|on| **on).count()).collect();
        assert_eq!(counts.into_iter().collect::<Vec<_>>(), [0, 1, 2, 6]);
        assert_eq!(beat(&mut p, 3).iter().filter(|on| **on).count(), 1, "back to the chase");
        assert!((0..LIFT - 1).all(|_| beat(&mut p, 4).iter().all(|on| *on)), "all together on a drop");
        assert!((0..4).any(|_| beat(&mut p, 4).iter().any(|on| !*on)), "then carries on");
    }

    #[test]
    fn speed_moves_party_shows_along_faster() {
        let moves = |speed| {
            let mut p = Player::default();
            (0..600).for_each(|i| drop(p.play(find("club").unwrap(), 0.025, 8, speed, 0.6, Some(i % 20 == 19), 0)));
            p.moves
        };
        let [slow, usual, fast] = [0.1, 0.5, 1.0].map(moves);
        assert!(slow * 2 <= usual + 1 && usual * 2 <= fast + 2 && usual == 30, "{slow} {usual} {fast}");
    }
}
