//! Decides what every light should look like at each moment.
use crate::audio::AudioState;
use crate::model::{Config, Effect, Light, Mode, Rgb, Role};
use crate::music::Track;
use crate::shows;

/// Colour (0 to 1 per part) and brightness of one light.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    pub rgb: [f32; 3],
    pub level: f32,
}

pub struct Engine {
    looks: Vec<Look>,
    phase: f32,
    seen_beats: u64,
    /// Beats counted while in automatic mode.
    beat: u64,
    since_beat: f32,
    pulse: f32,
    smart: Effect,
    smart_age: f32,
    active: Option<Effect>,
    show: shows::Player,
}

impl Default for Engine {
    fn default() -> Self {
        Engine {
            looks: vec![],
            phase: 0.0,
            seen_beats: 0,
            beat: 0,
            since_beat: 99.0,
            pulse: 0.0,
            smart: Effect::Flow,
            smart_age: 0.0,
            active: None,
            show: Default::default(),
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
        let new_beat = audio.beats != self.seen_beats;
        self.seen_beats = audio.beats;
        self.since_beat += dt;
        self.pulse *= (-dt / 0.22).exp();
        if new_beat {
            self.beat += 1;
            self.since_beat = 0.0;
            self.pulse = 1.0;
        }

        let (mut target, colour_time, level_time) = match (cfg.mode, track) {
            (Mode::Auto, Some(t)) => self.auto(dt, cfg, t, audio),
            (Mode::Show, _) => {
                self.active = None;
                let show = shows::find(&cfg.show).unwrap_or(&shows::SHOWS[0]);
                let beat = (audio.working && self.since_beat < 2.5).then_some(new_beat);
                self.show.play(show, dt, n, cfg.speed, cfg.beat_strength, beat)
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
        if blackout {
            // Straight to dark, without waiting for a fade.
            for l in &mut self.looks {
                l.level = 0.0;
            }
        }
        self.looks.clone()
    }

    fn auto(&mut self, dt: f32, cfg: &Config, track: &Track, audio: &AudioState) -> (Vec<Look>, f32, f32) {
        let n = cfg.lights.len().max(1);
        let chosen = cfg.songs.get(&track.key()).filter(|c| !c.is_empty()).unwrap_or(&track.palette);
        let colours: Vec<[f32; 3]> = chosen.iter().copied().map(unit).collect();
        if colours.is_empty() {
            return (vec![Look::default(); n], 0.3, 0.3);
        }
        let playing = track.playing && audio.working;
        let has_beat = playing && self.since_beat < 2.5;

        let effect = if cfg.effect != Effect::Smart { cfg.effect } else { self.smart(dt, audio, has_beat) };
        self.active = Some(effect);
        self.phase += dt * (0.015 + 0.12 * cfg.speed * cfg.speed) * if track.playing { 0.6 + audio.energy } else { 0.3 };

        let depth = cfg.beat_strength;
        let hit = if has_beat { self.pulse } else { 0.0 };
        let floor = 1.0 - 0.85 * depth;
        // Without a beat every effect settles to a steady, gently moving look.
        let swell = if has_beat { floor + (1.0 - floor) * hit } else { 0.75 };
        let step = self.beat;
        let at = |i: u64| colours[(i % colours.len() as u64) as usize];
        // Fast speeds change colour more often.
        let hold = if cfg.speed > 0.7 { 2 } else if cfg.speed > 0.3 { 4 } else { 8 };

        let looks = (0..n)
            .map(|i| {
                let place = i as f32 / n as f32;
                match effect {
                    Effect::Flow | Effect::Smart => Look {
                        rgb: sample(&colours, self.phase + place * 0.6),
                        level: if playing { 1.0 - 0.45 * depth * (1.0 - audio.level.max(hit * 0.8)) } else { 0.75 },
                    },
                    Effect::Pulse => Look { rgb: at(step / hold), level: swell },
                    Effect::Chase => {
                        let lit = (step % n as u64) as usize == i || !has_beat;
                        if lit {
                            Look { rgb: at(step / n as u64), level: if has_beat { 1.0 } else { 0.75 } }
                        } else {
                            Look { rgb: at(step / n as u64 + 1), level: 1.0 - 0.8 * depth }
                        }
                    }
                    Effect::Split => Look { rgb: at(step / (hold / 2) + i as u64 % 2), level: 0.25 + 0.75 * swell },
                }
            })
            .collect();
        match effect {
            Effect::Flow | Effect::Smart => (looks, 0.6, 0.25),
            Effect::Pulse => (looks, 0.1, 0.06),
            Effect::Chase => (looks, 0.09, 0.18),
            Effect::Split => (looks, 0.12, 0.08),
        }
    }

    /// Calm music gets Flow; livelier music moves between the beat effects.
    fn smart(&mut self, dt: f32, audio: &AudioState, has_beat: bool) -> Effect {
        self.smart_age += dt;
        let calm = !has_beat || audio.energy < 0.35;
        let is_calm = self.smart == Effect::Flow;
        let due = if calm != is_calm { self.smart_age > 3.0 } else { !calm && self.smart_age > 16.0 };
        if due {
            self.smart_age = 0.0;
            self.smart = if calm {
                Effect::Flow
            } else {
                let options = if audio.energy > 0.7 {
                    [Effect::Chase, Effect::Pulse, Effect::Split]
                } else {
                    [Effect::Pulse, Effect::Split, Effect::Pulse]
                };
                let next = options[(self.beat / 8 % 3) as usize];
                if next == self.smart { options[((self.beat / 8 + 1) % 3) as usize] } else { next }
            };
        }
        self.smart
    }
}

/// Turns looks into the 512 channel values.
pub fn render(lights: &[Light], looks: &[Look]) -> [u8; 512] {
    let mut out = [0u8; 512];
    for (light, look) in lights.iter().zip(looks) {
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
        assert_eq!(e.current_effect(), Some(Effect::Flow));
        a.energy = 0.9;
        run(&mut e, &cfg, Some(&t), &mut a, 10.0, 128.0);
        assert_ne!(e.current_effect(), Some(Effect::Flow));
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
        let light = Light { name: "x".into(), address: 510, channels: vec![Red, Green, Blue, White, Amber, Uv], colour: [0; 3] };
        let d = render(&[light.clone()], &[Look { rgb: [1.0; 3], level: 1.0 }]);
        assert_eq!(&d[509..], &[0, 0, 0]);
        let d = render(&[Light { address: 1, ..light }], &[Look { rgb: [1.0; 3], level: 0.5 }]);
        assert_eq!(&d[..6], &[0, 0, 0, 128, 0, 0]);
    }

    #[test]
    fn four_and_eight_channel_lights_work_together() {
        use crate::model::PRESETS;
        let kinds = [PRESETS[1].1, PRESETS[6].1, PRESETS[2].1, PRESETS[6].1]; // 4, 8, 4, 8
        let mut cfg = Config { lights: vec![], ..Default::default() };
        for ch in kinds {
            let address = cfg.next_address(ch.len()).unwrap();
            cfg.lights.push(Light { name: String::new(), address, channels: ch.to_vec(), colour: [0; 3] });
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
