//! Decides what every light should look like at each moment.
use crate::audio::AudioState;
use crate::model::{Config, Effect, Light, Mode, Rgb, Role};
use crate::music::Track;
use crate::shows::{self, chance};
use std::f32::consts::TAU;

/// Colour (0 to 1 per part) and brightness of one light.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    pub rgb: [f32; 3],
    pub level: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mood {
    Calm,
    Steady,
    Lively,
}

/// Beats before Smart moves on: eight bars.
const LONG: u64 = 32;

/// Where the Smart effect has got to.
struct Smart {
    now: Effect,
    mood: Mood,
    /// Seconds and beats since the last change.
    age: f32,
    beats: u64,
    song: String,
    seed: u64,
    turn: u64,
    /// The song's energy over the last half minute or so.
    usual: f32,
    drops: u64,
    /// Marking a drop.
    burst: bool,
}

impl Default for Smart {
    fn default() -> Self {
        Smart { now: Effect::Flow, mood: Mood::Calm, age: 0.0, beats: 0, song: String::new(), seed: 0, turn: 0, usual: 0.0, drops: 0, burst: false }
    }
}

pub struct Engine {
    looks: Vec<Look>,
    phase: f32,
    seen_beats: u64,
    /// Beats counted while in automatic mode.
    beat: u64,
    since_beat: f32,
    /// Seconds between the last two beats.
    beat_len: f32,
    /// Moves made by effects that travel along the lights. The speed setting decides how many a beat gets.
    moves: u64,
    /// The move between two beats has been made.
    between: bool,
    pulse: f32,
    smart: Smart,
    active: Option<Effect>,
    show: shows::Player,
    /// Where each moving head points now and is heading, 0 to 1 for pan and tilt.
    aim: Vec<[f32; 2]>,
    aim_to: Vec<[f32; 2]>,
}

impl Default for Engine {
    fn default() -> Self {
        Engine {
            looks: vec![],
            phase: 0.0,
            seen_beats: 0,
            beat: 0,
            since_beat: 99.0,
            beat_len: 0.5,
            moves: 0,
            between: false,
            pulse: 0.0,
            smart: Default::default(),
            active: None,
            show: Default::default(),
            aim: vec![],
            aim_to: vec![],
        }
    }
}

fn unit(c: Rgb) -> [f32; 3] {
    c.map(|k| k as f32 / 255.0)
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// Colour at a point on the loop of palette colours. Blends stay fully bright.
pub fn sample(p: &[[f32; 3]], at: f32) -> [f32; 3] {
    let x = at.rem_euclid(1.0) * p.len() as f32;
    let i = x as usize % p.len();
    // Rest on each colour, then cross to the next.
    let t = ((x.fract() - 0.35) / 0.65).clamp(0.0, 1.0);
    let c = mix(p[i], p[(i + 1) % p.len()], t * t * (3.0 - 2.0 * t));
    let top = c[0].max(c[1]).max(c[2]);
    if top > 0.01 { c.map(|k| k / top) } else { c }
}

impl Engine {
    /// The effect running now, when in automatic mode.
    pub fn current_effect(&self) -> Option<Effect> {
        self.active
    }

    /// Where each light points, for moving heads.
    pub fn aim(&self) -> &[[f32; 2]] {
        &self.aim
    }

    /// Heads look somewhere new on each beat, and drift gently when there is none.
    fn steer(&mut self, dt: f32, cfg: &Config, audio: &AudioState, new_beat: bool, still: bool) {
        let n = cfg.lights.len();
        self.aim.resize(n, [0.5; 2]);
        self.aim_to.resize(n, [0.5; 2]);
        let playing = audio.working && self.since_beat < 2.5;
        for i in 0..n {
            self.aim_to[i] = if still {
                [0.5; 2]
            } else if playing {
                if new_beat {
                    // Every few beats, and never the same place for neighbours.
                    let turn = self.beat / if cfg.speed > 0.7 { 1 } else { 2 };
                    let at = |k: u64| chance(i as u64 + 1, turn * 2 + k);
                    [0.1 + 0.8 * at(0), 0.2 + 0.7 * at(1)]
                } else {
                    self.aim_to[i]
                }
            } else {
                let t = self.phase * 6.0 + i as f32;
                [0.5 + 0.25 * t.sin(), 0.5 + 0.15 * (t * 0.7).cos()]
            };
        }
        let ease = 1.0 - (-dt / (0.08 + 0.4 * (1.0 - cfg.speed))).exp();
        for (now, to) in self.aim.iter_mut().zip(&self.aim_to) {
            for k in 0..2 {
                now[k] += (to[k] - now[k]) * ease;
            }
        }
    }

    pub fn step(
        &mut self,
        dt: f32,
        cfg: &Config,
        track: Option<&Track>,
        audio: &AudioState,
        blackout: bool,
        test: Option<usize>,
    ) -> Vec<Look> {
        let n = cfg.lights.len();
        self.looks.resize(n, Look::default());
        self.since_beat += dt;
        // Moving the timing slider can bunch beats up, so keep to three flashes a second here too.
        let new_beat = audio.beats != self.seen_beats && self.since_beat > crate::audio::MIN_GAP - 0.015;
        self.seen_beats = audio.beats;
        self.pulse *= (-dt / 0.22).exp();
        if new_beat {
            self.beat += 1;
            self.beat_len = self.since_beat.min(2.0);
            self.since_beat = 0.0;
            self.pulse = 1.0;
        }

        let (mut target, colour_time, level_time) = match (cfg.mode, track) {
            (Mode::Auto, Some(t)) => self.auto(dt, cfg, t, audio, new_beat),
            (Mode::Show, _) => {
                self.active = None;
                let beat = (audio.working && self.since_beat < 2.5).then_some(new_beat);
                self.show.play(&cfg.now_showing(), dt, n, cfg.pace(), cfg.beat_strength, beat, audio.drops)
            }
            _ => {
                self.active = None;
                (cfg.lights.iter().map(|l| Look { rgb: unit(l.colour), level: 1.0 }).collect(), 0.12, 0.12)
            }
        };
        for l in &mut target {
            l.level *= cfg.brightness;
        }
        if let Some(i) = test {
            for (j, l) in target.iter_mut().enumerate() {
                *l = Look { rgb: [1.0; 3], level: if i == j { 1.0 } else { 0.0 } };
            }
        }

        let ease = |time: f32| 1.0 - (-dt / time).exp();
        for (now, want) in self.looks.iter_mut().zip(&target) {
            now.rgb = mix(now.rgb, want.rgb, ease(colour_time));
            // Rise quickly, fall at the effect's own pace.
            let time = if want.level > now.level { level_time.min(0.03) } else { level_time };
            now.level += (want.level - now.level) * ease(time);
        }
        self.steer(dt, cfg, audio, new_beat, cfg.mode == Mode::Colour || test.is_some() || blackout);
        if blackout {
            // Straight to dark, without waiting for a fade.
            for l in &mut self.looks {
                l.level = 0.0;
            }
        }
        self.looks.clone()
    }

    fn auto(&mut self, dt: f32, cfg: &Config, track: &Track, audio: &AudioState, new_beat: bool) -> (Vec<Look>, f32, f32) {
        let n = cfg.lights.len().max(1);
        let chosen = cfg.songs.get(&track.key()).filter(|c| !c.is_empty()).unwrap_or(&track.palette);
        let colours: Vec<[f32; 3]> = chosen.iter().copied().map(unit).collect();
        if colours.is_empty() {
            return (vec![Look::default(); n], 0.3, 0.3);
        }
        let playing = track.playing && audio.working;
        let has_beat = playing && self.since_beat < 2.5;

        let effect = if cfg.effect != Effect::Smart { cfg.effect } else { self.smart(dt, &track.key(), n, audio, has_beat, new_beat) };
        self.active = Some(effect);
        self.phase += dt * (0.015 + 0.345 * cfg.speed.powf(3.5)) * if track.playing { 0.6 + audio.energy } else { 0.3 };

        let depth = cfg.beat_strength;
        let hit = if has_beat { self.pulse } else { 0.0 };
        let floor = 1.0 - 0.85 * depth;
        // Without a beat every effect settles to a steady, gently moving look.
        let swell = if has_beat { floor + (1.0 - floor) * hit } else { 0.75 };
        let step = self.beat;
        let at = |i: u64| colours[(i % colours.len() as u64) as usize];
        // Fast speeds change colour more often.
        let hold = match cfg.speed {
            s if s > 0.85 => 1,
            s if s > 0.7 => 2,
            s if s > 0.3 => 4,
            _ => 8,
        };
        // They also move twice a beat, and slow ones every other beat. With one or two
        // lights that would flash each light too often, so those keep to the beat.
        if new_beat {
            self.moves += (cfg.speed > 0.3 || self.beat % 2 == 0) as u64;
            self.between = false;
        } else if has_beat && cfg.speed > 0.7 && n > 2 && !self.between && self.since_beat >= self.beat_len / 2.0 {
            self.moves += 1;
            self.between = true;
        }
        let moves = self.moves;

        // Start a build-up low, so the drop feels bigger.
        let rise = if cfg.effect == Effect::Smart && audio.build > 0.0 { 0.3 + 0.6 * audio.build } else { 1.0 };

        let looks: Vec<Look> = (0..n)
            .map(|i| {
                let place = i as f32 / n as f32;
                match effect {
                    Effect::Flow | Effect::Smart => Look {
                        rgb: sample(&colours, self.phase + place * 0.6),
                        level: if playing { 1.0 - 0.45 * depth * (1.0 - audio.level.max(hit * 0.8)) } else { 0.75 },
                    },
                    Effect::Pulse => Look { rgb: at(step / hold), level: swell },
                    Effect::Chase => {
                        let lit = (moves % n as u64) as usize == i || !has_beat;
                        if lit {
                            Look { rgb: at(moves / n as u64), level: if has_beat { 1.0 } else { 0.75 } }
                        } else {
                            Look { rgb: at(moves / n as u64 + 1), level: 1.0 - 0.8 * depth }
                        }
                    }
                    Effect::Bounce | Effect::Fill | Effect::Sparkle if !has_beat => Look { rgb: sample(&colours, place), level: 0.75 },
                    Effect::Bounce => {
                        let turn = (2 * n).saturating_sub(2).max(1) as u64;
                        let p = moves % turn;
                        let lit = p.min(turn - p) as usize == i;
                        Look { rgb: at(moves / turn), level: if lit { 1.0 } else { 1.0 - 0.85 * depth } }
                    }
                    Effect::Fill => {
                        let lit = i as u64 <= moves % n as u64;
                        Look { rgb: at(moves / n as u64), level: if lit { 1.0 } else { 1.0 - 0.9 * depth } }
                    }
                    Effect::Sparkle => {
                        // About one light in three, and always at least one.
                        let one = (chance(step, 500) * 0.999 * n as f32) as usize;
                        let lit = i == one || chance(step, i as u64) > 0.75;
                        let own = at(i as u64 + step / (hold * 4));
                        if lit { Look { rgb: mix(own, [1.0; 3], 0.35), level: floor + (1.0 - floor) * hit } } else { Look { rgb: own, level: floor } }
                    }
                    Effect::Burst => Look { rgb: at(step), level: if has_beat { 1.0 - depth.max(0.3) * 0.95 * (1.0 - hit) } else { 0.75 } },
                    Effect::Wave => {
                        let roll = 0.5 + 0.5 * ((self.phase * 4.0 - place) * TAU).sin();
                        Look { rgb: sample(&colours, self.phase + place * 0.6), level: 1.0 - 0.75 * depth * roll }
                    }
                    Effect::Breathe => {
                        // Change colour while dimmest.
                        let breath = self.phase * 2.5;
                        let out = 0.5 + 0.5 * (breath * TAU).cos();
                        Look { rgb: at(breath as u64), level: 1.0 - 0.85 * depth.max(0.3) * out }
                    }
                    Effect::Split => Look { rgb: at(step / (hold / 2).max(1) + i as u64 % 2), level: 0.25 + 0.75 * swell },
                }
            })
            .map(|l| Look { level: l.level * rise, ..l })
            .collect();
        match effect {
            // Keep up with the colours when they move quickly.
            Effect::Flow | Effect::Smart => (looks, 0.6 - 0.45 * cfg.speed.powi(3), 0.25),
            Effect::Pulse => (looks, 0.1, 0.06),
            Effect::Chase => (looks, 0.09, 0.18),
            Effect::Split => (looks, 0.12, 0.08),
            Effect::Bounce => (looks, 0.09, 0.2),
            Effect::Fill => (looks, 0.09, 0.12),
            Effect::Sparkle => (looks, 0.1, 0.1),
            Effect::Burst => (looks, 0.04, 0.06),
            Effect::Wave | Effect::Breathe => (looks, 0.3 - 0.15 * cfg.speed.powi(3), 0.2 - 0.14 * cfg.speed.powi(3)),
        }
    }

    /// Picks an effect for this part of the song.
    fn smart(&mut self, dt: f32, song: &str, n: usize, audio: &AudioState, has_beat: bool, new_beat: bool) -> Effect {
        let s = &mut self.smart;
        s.age += dt;
        s.beats += new_beat as u64;
        if s.song != song {
            // Every song has its own running order.
            s.seed = song.bytes().fold(7, |h: u64, b| h.wrapping_mul(31).wrapping_add(b as u64));
            s.song = song.into();
            s.usual = audio.energy;
            s.age = s.age.max(3.0);
            s.beats = s.beats.max(LONG);
        }
        // Choruses are livelier than the song usually is, whatever its volume.
        s.usual += (audio.energy - s.usual) * (dt / 25.0).min(1.0);
        let edge = if s.mood == Mood::Lively { 0.05 } else { 0.0 };
        let mood = if !has_beat || audio.energy < 0.35 {
            Mood::Calm
        } else if audio.energy > (s.usual - 0.02 - edge).max(0.55 - edge) {
            Mood::Lively
        } else {
            Mood::Steady
        };

        let dropped = audio.drops > std::mem::replace(&mut s.drops, audio.drops);
        if dropped && has_beat {
            (s.mood, s.now, s.age, s.beats, s.burst) = (Mood::Lively, Effect::Burst, 0.0, 0, true);
            return s.now;
        }
        if audio.build > 0.0 && has_beat && n > 2 {
            // Lights join in one by one until the drop.
            (s.mood, s.now, s.age, s.beats, s.burst) = (Mood::Lively, Effect::Fill, 0.0, 0, false);
            return s.now;
        }
        let due = if s.burst {
            s.beats >= 8 || !has_beat
        } else if mood != s.mood {
            s.age > 3.0
        } else if mood == Mood::Calm {
            s.age > 30.0
        } else {
            // Music changes every so many bars, so change with it.
            s.beats >= LONG
        };
        // Change on a beat, where it looks meant.
        if due && (new_beat || !has_beat) {
            let options: &[Effect] = match mood {
                Mood::Calm => &[Effect::Flow, Effect::Wave, Effect::Breathe],
                Mood::Steady => &[Effect::Pulse, Effect::Split, Effect::Bounce, Effect::Sparkle, Effect::Wave],
                Mood::Lively => &[Effect::Chase, Effect::Pulse, Effect::Split, Effect::Bounce, Effect::Fill, Effect::Sparkle],
            };
            let fits = |e: Effect| match e {
                Effect::Wave | Effect::Split | Effect::Chase | Effect::Sparkle => n > 1,
                Effect::Bounce | Effect::Fill => n > 2,
                _ => true,
            };
            let options: Vec<Effect> = options.iter().copied().filter(|&e| fits(e) && e != s.now).collect();
            s.turn += 1;
            if !options.is_empty() {
                s.now = options[(chance(s.seed, s.turn) * 0.999 * options.len() as f32) as usize];
            }
            (s.mood, s.age, s.beats, s.burst) = (mood, 0.0, 0, false);
        }
        s.now
    }
}

/// A place from 0 to 1 between the limits, as a level from 0 to 1.
fn within(limits: [u8; 2], at: f32) -> f32 {
    let (lo, hi) = (limits[0].min(limits[1]) as f32, limits[0].max(limits[1]) as f32);
    (lo + (hi - lo) * at.clamp(0.0, 1.0)) / 255.0
}

/// Turns looks into the 512 channel values.
pub fn render(lights: &[Light], looks: &[Look]) -> [u8; 512] {
    render_aimed(lights, looks, &[])
}

/// As `render`, with where moving heads point (0 to 1, pan then tilt). Heads without one look straight ahead.
pub fn render_aimed(lights: &[Light], looks: &[Look], aims: &[[f32; 2]]) -> [u8; 512] {
    let mut out = [0u8; 512];
    for (i, (light, look)) in lights.iter().zip(looks).enumerate() {
        let aim = aims.get(i).copied().unwrap_or([0.5; 2]);
        let has = |r: Role| light.channels.contains(&r);
        let scale = if has(Role::Dimmer) { 1.0 } else { look.level };
        let [mut r, mut g, mut b] = look.rgb;
        let (mut white, mut amber) = (0.0, 0.0);
        if has(Role::White) {
            white = r.min(g).min(b);
            (r, g, b) = (r - white, g - white, b - white);
        }
        if has(Role::Amber) {
            // Amber is roughly red plus half green, used where there is no blue.
            amber = (r.min(g * 2.0) - b).max(0.0) * 0.6;
            (r, g) = (r - amber * 0.5, g - amber * 0.25);
        }
        // UV joins in only for violets.
        let uv = if has(Role::Uv) { (b.min(r * 2.0) - g * 2.0).max(0.0) * 0.8 } else { 0.0 };
        for (k, role) in light.channels.iter().enumerate() {
            let v = match role {
                Role::Dimmer => look.level,
                Role::Red => r * scale,
                Role::Green => g * scale,
                Role::Blue => b * scale,
                Role::White => white * scale,
                Role::Amber => amber * scale,
                Role::Uv => uv * scale,
                Role::Pan => within(light.reach.pan, aim[0]),
                Role::Tilt => within(light.reach.tilt, aim[1]),
                Role::Fixed(v) => *v as f32 / 255.0,
            };
            if let Some(slot) = out.get_mut(light.address as usize - 1 + k) {
                *slot = (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Reach;

    fn track() -> Track {
        Track { title: "T".into(), artist: "A".into(), playing: true, palette: vec![[255, 0, 0], [0, 0, 255]], ..Default::default() }
    }

    fn run(e: &mut Engine, cfg: &Config, t: Option<&Track>, a: &mut AudioState, secs: f32, bpm: f32) -> Vec<Vec<Look>> {
        let mut out = vec![];
        let mut clock = 0.0;
        for _ in 0..(secs / 0.025) as usize {
            clock += 0.025;
            if bpm > 0.0 && clock >= 60.0 / bpm {
                clock = 0.0;
                a.beats += 1;
            }
            out.push(e.step(0.025, cfg, t, a, false, None));
        }
        out
    }

    #[test]
    fn manual_colour_reaches_the_channels() {
        let mut cfg = Config { mode: Mode::Colour, brightness: 0.5, ..Default::default() };
        cfg.lights[1].colour = [0, 255, 0];
        let l = run(&mut Engine::default(), &cfg, None, &mut AudioState::default(), 2.0, 0.0).pop().unwrap();
        let d = render(&cfg.lights, &l);
        assert_eq!(&d[..7], &[128, 255, 120, 30, 0, 0, 0]);
        assert_eq!(&d[7..11], &[128, 0, 255, 0]);
        assert!(d[28..].iter().all(|&v| v == 0));
    }

    #[test]
    fn a_new_song_changes_the_colour() {
        let cfg = Config { effect: Effect::Flow, ..Default::default() };
        let (mut e, mut a) = (Engine::default(), AudioState { working: true, ..Default::default() });
        let mut t = track();
        t.palette = vec![[255, 0, 0]];
        let red = run(&mut e, &cfg, Some(&t), &mut a, 5.0, 120.0).pop().unwrap();
        assert!(red[0].rgb[0] > 0.98 && red[0].rgb[2] < 0.02);
        t.palette = vec![[0, 0, 255]];
        t.title = "Next".into();
        let blue = run(&mut e, &cfg, Some(&t), &mut a, 5.0, 120.0).pop().unwrap();
        assert!(blue[0].rgb[2] > 0.98 && blue[0].rgb[0] < 0.02);
        // Colours saved for a song win over the cover's.
        let mut own = cfg.clone();
        own.songs.insert(t.key(), vec![[0, 255, 0]]);
        let green = run(&mut e, &own, Some(&t), &mut a, 5.0, 120.0).pop().unwrap();
        assert!(green[0].rgb[1] > 0.98);
    }

    #[test]
    fn pulse_follows_the_beat_and_stays_steady_without_one() {
        let cfg = Config { effect: Effect::Pulse, beat_strength: 1.0, ..Default::default() };
        let (mut e, mut a, t) = (Engine::default(), AudioState { working: true, ..Default::default() }, track());
        let f = run(&mut e, &cfg, Some(&t), &mut a, 6.0, 120.0);
        let lv: Vec<f32> = f[80..].iter().map(|l| l[0].level).collect();
        let (lo, hi) = (lv.iter().cloned().fold(9.0, f32::min), lv.iter().cloned().fold(0.0, f32::max));
        assert!(lo < 0.35 && hi > 0.8, "{lo} {hi}");
        let still = run(&mut e, &cfg, Some(&t), &mut a, 8.0, 0.0);
        assert!((still[300][0].level - still[319][0].level).abs() < 0.01);
    }

    #[test]
    fn smart_is_calm_for_quiet_and_lively_for_loud() {
        let cfg = Config::default();
        let t = track();
        let (mut e, mut a) = (Engine::default(), AudioState { working: true, energy: 0.2, ..Default::default() });
        run(&mut e, &cfg, Some(&t), &mut a, 10.0, 90.0);
        assert!(CALM.contains(&e.current_effect().unwrap()));
        a.energy = 0.9;
        run(&mut e, &cfg, Some(&t), &mut a, 10.0, 128.0);
        assert!(!CALM.contains(&e.current_effect().unwrap()));
    }

    const CALM: [Effect; 3] = [Effect::Flow, Effect::Wave, Effect::Breathe];

    #[test]
    fn smart_marks_a_drop_then_moves_on() {
        let (cfg, t) = (Config::default(), track());
        let (mut e, mut a) = (Engine::default(), AudioState { working: true, energy: 0.8, ..Default::default() });
        run(&mut e, &cfg, Some(&t), &mut a, 10.0, 120.0);
        assert_ne!(e.current_effect(), Some(Effect::Burst));
        a.drops += 1;
        run(&mut e, &cfg, Some(&t), &mut a, 2.0, 120.0);
        assert_eq!(e.current_effect(), Some(Effect::Burst));
        run(&mut e, &cfg, Some(&t), &mut a, 4.0, 120.0);
        assert_ne!(e.current_effect(), Some(Effect::Burst));
    }

    #[test]
    fn smart_uses_many_effects_and_only_ones_that_suit_the_lights() {
        for (lights, least) in [(1, 1), (6, 5)] {
            let cfg = Config { lights: Config::row_of_lights(lights, &[Role::Red, Role::Green, Role::Blue]), ..Default::default() };
            let (mut e, mut a, t) = (Engine::default(), AudioState { working: true, energy: 0.8, ..Default::default() }, track());
            let mut seen = vec![];
            for _ in 0..150 {
                run(&mut e, &cfg, Some(&t), &mut a, 2.0, 120.0);
                let now = e.current_effect().unwrap();
                if !seen.contains(&now) {
                    seen.push(now);
                }
            }
            assert!(seen.len() >= least, "{seen:?}");
            assert!(lights > 1 || !seen.iter().any(|e| [Effect::Chase, Effect::Bounce, Effect::Fill, Effect::Split].contains(e)), "{seen:?}");
        }
    }

    #[test]
    fn every_effect_moves_and_none_flashes_more_than_three_times_a_second() {
        for effect in Effect::ALL {
            for (count, speed, beat_strength, bpm) in [1, 2, 3, 4, 5, 8]
                .into_iter()
                .flat_map(|n| [(n, 0.0, 1.0, 180.0), (n, 0.5, 0.6, 120.0), (n, 0.75, 1.0, 180.0), (n, 1.0, 1.0, 180.0), (n, 1.0, 1.0, 128.0)])
            {
                let lights = Config::row_of_lights(count, &[Role::Red, Role::Green, Role::Blue]);
                let cfg = Config { lights, effect, speed, beat_strength, ..Default::default() };
                let (mut e, mut a, t) = (Engine::default(), AudioState { working: true, energy: 1.0, ..Default::default() }, track());
                let mut frames = run(&mut e, &cfg, Some(&t), &mut a, 30.0, bpm);
                // The last one is the whole room together.
                for l in &mut frames {
                    let level = l.iter().map(|x| x.level).sum::<f32>() / count as f32;
                    l.push(Look { level, ..l[0] });
                }
                for i in 0..=count {
                    // A flash is a rise in brightness of a fifth or more, after a fall as big.
                    let (mut flashes, mut low, mut high, mut up) = (vec![], 1.0f32, 0.0f32, true);
                    for (f, l) in frames.iter().enumerate() {
                        let v = l[i].level;
                        assert!((0.0..=1.0).contains(&v), "{effect:?}");
                        if up {
                            high = high.max(v);
                            if v < high - 0.2 {
                                (up, low) = (false, v);
                            }
                        } else {
                            low = low.min(v);
                            if v > low + 0.2 {
                                (up, high) = (true, v);
                                flashes.push(f);
                            }
                        }
                    }
                    let worst = flashes.windows(4).map(|w| w[3] - w[0]).min().unwrap_or(999);
                    assert!(worst >= 39, "{effect:?} on light {i} of {count}, speed {speed}, at {bpm}: four flashes in {worst} frames");
                }
                let last = &frames[if speed > 0.0 { 400 } else { 0 }..];
                let moved = last.iter().any(|l| (l[0].level - last[0][0].level).abs() > 0.1 || (0..3).any(|c| (l[0].rgb[c] - last[0][0].rgb[c]).abs() > 0.2));
                assert!(moved, "{effect:?}");
            }
        }
    }

    #[test]
    fn speed_makes_effects_quicker() {
        // Times the first light's colour or brightness turns round in 20 seconds.
        let turns = |effect, lights, speed| {
            let lights = Config::row_of_lights(lights, &[Role::Red, Role::Green, Role::Blue]);
            let cfg = Config { lights, effect, speed, beat_strength: 1.0, ..Default::default() };
            let (mut e, mut a, t) = (Engine::default(), AudioState { working: true, energy: 0.7, ..Default::default() }, track());
            let f = run(&mut e, &cfg, Some(&t), &mut a, 20.0, 120.0);
            let count = |v: Vec<f32>| v.windows(2).filter(|w| (w[0] > 0.5) != (w[1] > 0.5)).count();
            count(f.iter().map(|l| l[0].rgb[0]).collect()).max(count(f.iter().map(|l| l[0].level).collect()))
        };
        for effect in [Effect::Flow, Effect::Wave, Effect::Breathe, Effect::Chase, Effect::Bounce, Effect::Fill] {
            let [slow, usual, fast] = [0.0, 0.5, 1.0].map(|s| turns(effect, 4, s));
            assert!(slow < usual && fast as f32 >= usual as f32 * 1.7, "{effect:?}: {slow} {usual} {fast}");
        }
        // One light can only change colour, so that is what speeds up.
        for effect in [Effect::Flow, Effect::Wave, Effect::Breathe] {
            assert!(turns(effect, 1, 1.0) > 2 * turns(effect, 1, 0.5), "{effect:?}");
        }
    }

    #[test]
    fn blackout_is_instant_and_test_lights_one() {
        let cfg = Config { mode: Mode::Colour, ..Default::default() };
        let (mut e, mut a) = (Engine::default(), AudioState::default());
        run(&mut e, &cfg, None, &mut a, 1.0, 0.0);
        let dark = e.step(0.025, &cfg, None, &a, true, None);
        assert_eq!(render(&cfg.lights, &dark)[0], 0);
        let mut l = vec![];
        for _ in 0..80 {
            l = e.step(0.025, &cfg, None, &a, false, Some(2));
        }
        assert!(l[2].level > 0.98 && l[0].level < 0.01);
    }

    #[test]
    fn white_amber_uv_and_the_end_of_the_universe() {
        use Role::*;
        let light = Light { name: "x".into(), address: 510, channels: vec![Red, Green, Blue, White, Amber, Uv], colour: [0; 3], reach: Reach::default() };
        let d = render(&[light.clone()], &[Look { rgb: [1.0; 3], level: 1.0 }]);
        assert_eq!(&d[509..], &[0, 0, 0]);
        let d = render(&[Light { address: 1, ..light }], &[Look { rgb: [1.0; 3], level: 0.5 }]);
        assert_eq!(&d[..6], &[0, 0, 0, 128, 0, 0]);
    }

    #[test]
    fn moving_heads_follow_the_beat_and_keep_within_their_limits() {
        use crate::model::Role::*;
        let mut cfg = Config { lights: vec![], mode: Mode::Auto, speed: 0.8, ..Default::default() };
        for address in [1, 7] {
            let reach = Reach { pan: [60, 180], tilt: [100, 150] };
            cfg.lights.push(Light { name: String::new(), address, channels: vec![Pan, Tilt, Dimmer, Red, Green, Blue], colour: [0; 3], reach });
        }
        let (mut e, mut a) = (Engine::default(), AudioState::default());
        let t = track();
        let (mut seen, mut first) = (std::collections::BTreeSet::new(), None);
        for f in 0..600 {
            if f % 30 == 0 {
                a.beats += 1;
            }
            a.working = true;
            let looks = e.step(1.0 / 60.0, &cfg, Some(&t), &a, false, None);
            let d = render_aimed(&cfg.lights, &looks, e.aim());
            for l in 0..2 {
                assert!((60..=180).contains(&d[l * 6]) && (100..=150).contains(&d[l * 6 + 1]), "head {l} left its limits: {:?}", &d[l * 6..l * 6 + 2]);
            }
            seen.insert(d[0]);
            first.get_or_insert(d[0]);
            assert_ne!(d[0] / 4 == d[6] / 4 && f > 200 && f % 30 == 29, true, "neighbours point the same way");
        }
        assert!(seen.len() > 10, "the head should move to new places with the music");
    }

    #[test]
    fn four_and_eight_channel_lights_work_together() {
        use crate::model::PRESETS;
        let kinds = [PRESETS[1].1, PRESETS[6].1, PRESETS[2].1, PRESETS[6].1]; // 4, 8, 4, 8
        let mut cfg = Config { lights: vec![], ..Default::default() };
        for ch in kinds {
            let address = cfg.next_address(ch.len()).unwrap();
            cfg.lights.push(Light { name: String::new(), address, channels: ch.to_vec(), colour: [0; 3], reach: Reach::default() });
        }
        assert_eq!(cfg.lights.iter().map(|l| l.address).collect::<Vec<_>>(), [1, 5, 13, 17]);
        assert!((0..4).all(|i| cfg.address_problem(i).is_none()));
        let look = |r, g, b| Look { rgb: [r, g, b], level: 0.5 };
        let d = render(&cfg.lights, &[look(1.0, 0.0, 0.0), look(0.0, 1.0, 0.0), look(0.0, 0.0, 1.0), look(1.0, 1.0, 1.0)]);
        assert_eq!(&d[..4], &[128, 0, 0, 0]);
        assert_eq!(&d[4..12], &[128, 0, 255, 0, 0, 0, 0, 0]);
        assert_eq!(&d[12..16], &[128, 0, 0, 255]);
        assert_eq!(&d[16..24], &[128, 0, 0, 0, 255, 0, 0, 0]);
        assert!(d[24..].iter().all(|&v| v == 0));
    }
}
