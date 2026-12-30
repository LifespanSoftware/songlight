//! Plays songs and blends each into the next.
use super::analyse::Facts;
use super::decode::Song;
use super::plan::stretch;
use super::tag::Sound;
use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::Arc;
use std::time::Instant;

/// A song ready to play, or playing.
#[derive(Clone)]
pub struct Deck {
    /// Which song this is, for whoever is watching.
    pub id: usize,
    pub song: Arc<Song>,
    pub facts: Arc<Facts>,
    /// Place in the song, in its own samples.
    at: f64,
    /// 1 is the song's own speed.
    pub speed: f64,
    /// Remembers the bass, to take it away.
    low: [[f32; 2]; 2],
}

impl Deck {
    pub fn new(id: usize, song: Arc<Song>, facts: Arc<Facts>) -> Deck {
        let at = facts.time(facts.begins as f64).max(0.0) * song.rate as f64;
        Deck { id, song, facts, at, speed: 1.0, low: Default::default() }
    }
    pub fn beat(&self) -> f64 {
        self.facts.beat(self.at / self.song.rate as f64)
    }
    fn go_to(&mut self, beat: f64) {
        self.at = self.facts.time(beat).max(0.0) * self.song.rate as f64;
    }
    fn over(&self) -> bool {
        self.at >= self.song.frames.len() as f64 || self.beat() >= self.facts.ends as f64 + 1.0
    }

    /// The sound now, with this much of its bass, and moves on.
    fn step(&mut self, out_rate: f64, soften: f32, bass: f32) -> [f32; 2] {
        let i = self.at as usize;
        let t = self.at.fract() as f32;
        let f = &self.song.frames;
        let get = |k: usize| f.get(k).copied().unwrap_or_default();
        let (p, q, r, s) = (get(i.saturating_sub(1)), get(i), get(i + 1), get(i + 2));
        let mut out = [0.0; 2];
        for c in 0..2 {
            let [p, q, r, s] = [p, q, r, s].map(|x| x[c] as f32 / 32768.0);
            // A smooth curve through the four nearest samples.
            let v = q + 0.5 * t * (r - p + t * (2.0 * p - 5.0 * q + 4.0 * r - s + t * (3.0 * (q - r) + s - p)));
            self.low[0][c] += (v - self.low[0][c]) * soften;
            self.low[1][c] += (self.low[0][c] - self.low[1][c]) * soften;
            out[c] = (v + self.low[1][c] * (bass - 1.0)) * self.facts.gain;
        }
        self.at += self.speed * self.song.rate as f64 / out_rate;
        out
    }
}

/// How one song becomes the next.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Blend {
    /// When it starts and how long it lasts, in beats of the song that is ending.
    pub start: f64,
    pub beats: f64,
    /// Where the new song comes in, in its own beats.
    pub enter: f64,
    /// The new song's speed when their beats can be matched.
    pub speed: Option<f64>,
    begun: bool,
}

/// Seconds for songs whose beats can't be matched.
const FADE: f64 = 6.0;

impl Blend {
    /// Plans the blend between two songs. `soon` means at the next bar.
    pub fn new(old: &Deck, new: &Facts, beats: u32, soon: bool) -> Blend {
        let (a, now) = (&*old.facts, old.beat());
        let tempo = a.bpm * old.speed;
        let ends = a.ends as f64;
        let down = |b: f64| (b / 4.0).floor() * 4.0;
        let up = |b: f64| (b / 4.0).ceil() * 4.0;
        if let Some(speed) = stretch(tempo, new).filter(|_| a.steady) {
            let beats = if soon { 8.0 } else { beats as f64 };
            let best = if soon { now } else { down((a.bass_out as f64).min(ends - beats)) };
            let start = best.max(up(now + 0.5));
            let beats = beats.min(down(ends - start));
            if beats >= 4.0 {
                // The new song's bass arrives as the old one's leaves, half way through.
                let theirs = beats * new.bpm * speed / tempo;
                let enter = down(new.bass_in as f64 - theirs / 2.0).max(up(new.begins as f64));
                return Blend { start, beats, enter, speed: Some(speed), begun: false };
            }
        }
        let length = FADE * tempo / 60.0;
        let start = if soon { now } else { (ends - length).max(now) };
        Blend { start, beats: length.min((ends - start).max(1.0)), enter: new.begins as f64, speed: None, begun: false }
    }
}

/// Loudness of the old and new song, and of their bass, part way through a blend.
fn levels(p: f32, matched: bool) -> [f32; 4] {
    let fall = |p: f32| (p.clamp(0.0, 1.0) * FRAC_PI_2).cos();
    if !matched {
        return [fall(p), fall(1.0 - p), 1.0, 1.0];
    }
    // Two bass lines at once sound muddy, so they change over quickly in the middle.
    let swap = ((p - 0.48) / 0.04).clamp(0.0, 1.0);
    [fall((p - 0.55) / 0.45), fall(1.0 - p / 0.45), 1.0 - swap, swap]
}

/// Where the music has got to, for the lights and the window.
#[derive(Clone, Copy, Debug)]
pub struct Heard {
    pub id: usize,
    pub beat: f64,
    pub beats_per_second: f64,
    /// When this beat reaches the speakers.
    pub at: Instant,
    /// The next song's id and how far into the blend it is.
    pub blend: Option<(usize, f32)>,
}

pub struct Mixer {
    pub volume: f32,
    pub paused: bool,
    now: Option<Deck>,
    next: Option<(Deck, Blend)>,
    /// Follows the volume smoothly, and fades out when stopping.
    level: f32,
    stopping: bool,
    pub heard: Option<Heard>,
    /// The DJ's tags that play by themselves, in turn, and how many blends apart. None if it's 0.
    pub tags: Vec<Sound>,
    turn: usize,
    pub every: u32,
    blends: u32,
    /// Say the next tag at the next bar.
    due: bool,
    /// Someone pressed this one, so it plays on the next beat.
    pressed: Option<Sound>,
    /// The tag being said, and the place in it.
    saying: Option<(Sound, f64)>,
    /// One that was cut short, and how loud it still is.
    leaving: Option<(Sound, f64)>,
    leave: f32,
    /// Loudness of the music, which dips under the tag.
    under: f32,
    finished: Vec<Deck>,
}

impl Default for Mixer {
    fn default() -> Self {
        Mixer { volume: 0.8, paused: false, now: None, next: None, level: 0.0, stopping: false, heard: None, tags: vec![], turn: 0, every: 2, blends: 0, due: false, pressed: None, saying: None, leaving: None, leave: 0.0, under: 1.0, finished: Vec::with_capacity(8) }
    }
}

impl Mixer {
    pub fn playing(&self) -> Option<&Deck> {
        self.now.as_ref()
    }
    #[cfg(test)]
    pub fn pair(&self) -> Option<(&Deck, &Deck)> {
        self.now.as_ref().zip(self.next.as_ref().filter(|n| n.1.begun).map(|n| &n.0))
    }

    /// Songs that are over, to be freed by whoever asks.
    pub fn take_finished(&mut self) -> Vec<Deck> {
        if self.finished.is_empty() { vec![] } else { std::mem::replace(&mut self.finished, Vec::with_capacity(8)) }
    }
    pub fn has_next(&self) -> bool {
        self.next.is_some()
    }

    /// Takes back the song that was waiting. False once it can be heard, or if there isn't one.
    pub fn take_back(&mut self) -> bool {
        if self.next.as_ref().is_none_or(|n| n.1.begun) {
            return false;
        }
        self.finished.extend(self.next.take().map(|n| n.0));
        true
    }

    /// Seconds left of the song that is playing.
    pub fn left(&self) -> Option<f64> {
        self.now.as_ref().map(|d| ((d.facts.ends as f64 - d.beat()) * 60.0 / (d.facts.bpm * d.speed)).max(0.0))
    }

    /// Seconds before the next blend starts.
    pub fn until_blend(&self) -> Option<f64> {
        let (old, (_, b)) = self.now.as_ref().zip(self.next.as_ref())?;
        Some(((b.start - old.beat()) * 60.0 / (old.facts.bpm * old.speed)).max(0.0))
    }

    /// Plays this now if nothing is, otherwise blends into it when the time comes.
    pub fn queue(&mut self, deck: Deck, beats: u32, soon: bool) {
        match &self.now {
            None => {
                (self.stopping, self.level) = (false, 0.0);
                self.now = Some(deck);
            }
            Some(old) => {
                let blend = Blend::new(old, &deck.facts, beats, soon);
                self.next = Some((deck, blend));
            }
        }
    }

    /// Starts the blend at the next bar. False when no song is ready yet.
    pub fn skip(&mut self) -> bool {
        let (Some(old), Some((new, blend))) = (&self.now, &mut self.next) else { return false };
        if old.beat() < blend.start {
            *blend = Blend::new(old, &new.facts, 0, true);
        }
        true
    }

    /// Plays a tag on the next beat, or now if there is no music. It takes over from any
    /// other, and pressing the one that is playing stops it.
    pub fn say(&mut self, tag: Sound) {
        self.due = false;
        if self.saying().is_some_and(|id| id == tag.id) {
            self.pressed = None;
            self.hush();
        } else {
            self.pressed = Some(tag);
        }
    }
    /// Plays the next one in turn, unless one is playing already.
    pub fn say_next(&mut self) {
        if !self.is_saying() {
            self.pressed = self.next_tag().map(|t| t.0);
        }
    }
    pub fn unsay(&mut self) {
        (self.due, self.pressed, self.saying, self.leaving) = (false, None, None, None);
    }
    #[cfg(test)]
    pub fn saying_at(&self) -> Option<f64> {
        self.saying.as_ref().map(|s| s.1)
    }
    /// The tag that is playing, or about to.
    pub fn saying(&self) -> Option<&str> {
        self.pressed.as_ref().or(self.saying.as_ref().map(|s| &s.0)).map(|s| s.id.as_str())
    }
    pub fn is_saying(&self) -> bool {
        self.due || self.saying().is_some() || self.leaving.is_some()
    }

    /// Fades the tag out quickly, because cutting it off would click.
    fn hush(&mut self) {
        if self.saying.is_some() {
            (self.leaving, self.leave) = (self.saying.take(), 1.0);
        }
    }

    fn start_pressed(&mut self) {
        if let Some(tag) = self.pressed.take() {
            self.hush();
            self.saying = Some((tag, 0.0));
        }
    }

    fn next_tag(&mut self) -> Option<(Sound, f64)> {
        let i = self.turn % self.tags.len().max(1);
        self.turn = i + 1;
        Some((self.tags.get(i)?.clone(), 0.0))
    }

    /// The tag's sound now, with the end of one that was cut short.
    fn voice(&mut self, rate: f64) -> [f32; 2] {
        let now = speak(&mut self.saying, rate);
        if self.leaving.is_none() {
            return now;
        }
        let old = speak(&mut self.leaving, rate).map(|v| v * self.leave);
        self.leave -= (1.0 / (rate * 0.02)) as f32;
        if self.leave <= 0.0 {
            self.leaving = None;
        }
        [now[0] + old[0], now[1] + old[1]]
    }

    pub fn stop(&mut self) {
        (self.stopping, self.paused) = (true, false);
    }

    /// Fills `out` with stereo sound that reaches the speakers at `at`.
    pub fn render(&mut self, out: &mut [[f32; 2]], rate: u32, at: Instant) {
        let rate = rate as f64;
        let soften = 1.0 - (-TAU * 170.0 / rate as f32).exp();
        let dip = 1.0 / (rate as f32 * 0.09);
        let pace = 1.0 / (rate as f32 * if self.stopping { 0.35 } else { 0.03 });
        self.note(at);
        for frame in out {
            *frame = [0.0; 2];
            if self.now.is_none() || self.paused && self.level == 0.0 {
                // No music to wait for.
                self.start_pressed();
                *frame = self.voice(rate).map(|v| limit(v * self.volume));
                continue;
            }
            let Some(old) = &mut self.now else { continue };
            let was = old.beat();
            let want = if self.stopping || self.paused { 0.0 } else { self.volume };
            self.level += (want - self.level) * pace;
            if self.paused && self.level < 0.001 {
                // Holds its place until someone presses play.
                self.level = 0.0;
                (self.saying, self.leaving) = (None, None);
                continue;
            }

            let (sound, finished) = match &mut self.next {
                Some((new, b)) if old.beat() >= b.start => {
                    let p = ((old.beat() - b.start) / b.beats) as f32;
                    if !b.begun {
                        // Line up exactly, including the part of a beat already gone.
                        new.speed = b.speed.unwrap_or(1.0);
                        let per_beat = new.facts.bpm * new.speed / (old.facts.bpm * old.speed);
                        new.go_to(b.enter + (old.beat() - b.start) * per_beat);
                        b.begun = true;
                        self.due |= !self.tags.is_empty() && self.every > 0 && self.blends % self.every == 0;
                        self.blends += 1;
                    }
                    let [a, c, a_bass, c_bass] = levels(p, b.speed.is_some());
                    let (x, y) = (old.step(rate, soften, a_bass), new.step(rate, soften, c_bass));
                    ([x[0] * a + y[0] * c, x[1] * a + y[1] * c], p >= 1.0 || old.over())
                }
                _ => {
                    let sound = old.step(rate, soften, 1.0);
                    // Ease back to the song's own speed over a minute or so.
                    old.speed += (1.0 - old.speed) / (rate * 25.0);
                    (sound, old.over())
                }
            };
            let new_beat = old.beat().floor() > was.floor();
            let new_bar = (old.beat() / 4.0).floor() > (was / 4.0).floor();
            if self.pressed.is_some() && (finished || new_beat) {
                self.start_pressed();
            } else if self.due && (finished || new_bar) {
                self.due = false;
                // One that someone pressed is left to finish.
                if self.saying.is_none() {
                    self.saying = self.next_tag();
                }
            }
            if finished {
                self.finished.extend(self.now.take());
                self.now = self.next.take().map(|(d, _)| d);
            }
            self.under += (if self.saying.is_some() { DIP } else { 1.0 } - self.under) * dip;
            let tag = self.voice(rate);
            *frame = [0, 1].map(|c| limit((sound[c] * self.under + tag[c]) * self.level));
            if self.stopping && self.level < 0.002 {
                self.finished.extend(self.now.take());
                self.finished.extend(self.next.take().map(|(d, _)| d));
                self.level = 0.0;
                self.unsay();
            }
        }
    }

    fn note(&mut self, at: Instant) {
        self.heard = self.now.as_ref().map(|old| {
            let speed = |d: &Deck| if self.paused { 0.0 } else { d.facts.bpm * d.speed / 60.0 };
            let blend = self.next.as_ref().filter(|(_, b)| old.beat() >= b.start).map(|(d, b)| (d, ((old.beat() - b.start) / b.beats).min(1.0) as f32));
            match blend {
                // The new song leads once its bass is in.
                Some((d, p)) if p >= 0.5 => Heard { id: d.id, beat: d.beat(), beats_per_second: speed(d), at, blend: Some((d.id, p)) },
                other => Heard { id: old.id, beat: old.beat(), beats_per_second: speed(old), at, blend: other.map(|(d, p)| (d.id, p)) },
            }
        });
    }
}

/// How loud the music is under the tag.
const DIP: f32 = 0.4;

/// The tag's sound now, and moves on.
fn speak(saying: &mut Option<(Sound, f64)>, out_rate: f64) -> [f32; 2] {
    let Some((Sound { song, .. }, at)) = saying else { return [0.0; 2] };
    let (i, t) = (*at as usize, at.fract() as f32);
    let get = |k: usize| song.frames.get(k).copied().unwrap_or_default().map(|v| v as f32 / 32768.0);
    let (a, b) = (get(i), get(i + 1));
    *at += song.rate as f64 / out_rate;
    if i >= song.frames.len() {
        *saying = None;
    }
    [0, 1].map(|c| (a[c] + (b[c] - a[c]) * t) * 0.8)
}

/// Rounds off the loudest peaks, so two songs together never crackle.
fn limit(v: f32) -> f32 {
    let a = v.abs();
    if a <= 0.8 { v } else { v.signum() * (0.8 + 0.2 * ((a - 0.8) / 0.2).tanh()) }
}
