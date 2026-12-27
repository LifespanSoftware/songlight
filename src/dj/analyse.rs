//! Works out a song's beat, key and shape, so it can be mixed.
use super::decode::Song;
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

/// What is known about a song. Beats are counted from `first`, and every sixteenth
/// one starts a phrase. The first few can fall before the song does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Facts {
    pub seconds: f64,
    pub bpm: f64,
    /// When beat 0 falls, in seconds. Can be below zero.
    pub first: f64,
    /// The beat never drifts, so it can be matched to another song's.
    pub steady: bool,
    /// 0 to 11 are C major to B major, 12 to 23 the minor keys.
    pub key: u8,
    /// How lively it is. Only means something beside other songs.
    pub energy: f32,
    /// Brings every song to the same loudness.
    pub gain: f32,
    /// First and last beat with real sound.
    pub begins: u32,
    pub ends: u32,
    /// Where the bass arrives, and where it leaves for good.
    pub bass_in: u32,
    pub bass_out: u32,
    /// Beats where the bass comes back after a break.
    pub drops: Vec<u32>,
    /// Loudness of each beat, and whether it has bass.
    pub levels: Vec<(u8, bool)>,
}

impl Facts {
    pub fn time(&self, beat: f64) -> f64 {
        self.first + beat * 60.0 / self.bpm
    }
    pub fn beat(&self, time: f64) -> f64 {
        (time - self.first) * self.bpm / 60.0
    }
    pub fn key_name(&self) -> String {
        const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
        format!("{}{}", NAMES[self.key as usize % 12], if self.key >= 12 { " minor" } else { " major" })
    }
}

/// Steps between the moments looked at, in samples. Finer than the ear can tell.
const HOP: usize = 256;
const SIZE: usize = 1024;

/// Splits sound into its frequencies, in place. The length is a power of two.
fn fft(re: &mut [f32], im: &mut [f32], turn: &[(f32, f32)]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (c, s) = turn[k * (n / len)];
                let (a, b) = (start + k, start + k + len / 2);
                let (x, y) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                (re[b], im[b]) = (re[a] - x, im[a] - y);
                (re[a], im[a]) = (re[a] + x, im[a] + y);
            }
        }
        len *= 2;
    }
}

struct Spectrum {
    window: Vec<f32>,
    turn: Vec<(f32, f32)>,
    re: Vec<f32>,
    im: Vec<f32>,
}

impl Spectrum {
    fn new(n: usize) -> Self {
        Spectrum {
            window: (0..n).map(|i| 0.5 - 0.5 * (2.0 * PI * i as f32 / n as f32).cos()).collect(),
            turn: (0..n / 2).map(|k| (-2.0 * PI * k as f32 / n as f32).sin_cos()).map(|(s, c)| (c, s)).collect(),
            re: vec![0.0; n],
            im: vec![0.0; n],
        }
    }
    /// Loudness of each frequency.
    fn of(&mut self, x: &[f32], out: &mut [f32]) {
        for (r, (v, w)) in self.re.iter_mut().zip(x.iter().zip(&self.window)) {
            *r = v * w;
        }
        self.im.fill(0.0);
        fft(&mut self.re, &mut self.im, &self.turn);
        for (o, (r, i)) in out.iter_mut().zip(self.re.iter().zip(&self.im)) {
            *o = (r * r + i * i).sqrt();
        }
    }
}

pub fn analyse(song: &Song) -> Result<Facts, String> {
    let rate = song.rate as f32;
    let mono: Vec<f32> = song.frames.iter().map(|f| (f[0] as f32 + f[1] as f32) / 65536.0).collect();
    let seconds = mono.len() as f64 / song.rate as f64;

    // How suddenly each moment gets louder, in the bass and overall.
    let steps = mono.len().saturating_sub(SIZE) / HOP;
    let per_second = rate / HOP as f32;
    let low_bins = ((160.0 / (rate / SIZE as f32)).round() as usize).max(2);
    let mut spectrum = Spectrum::new(SIZE);
    let (mut now, mut before) = (vec![0.0; SIZE / 2], vec![0.0; SIZE / 2]);
    let (mut kicks, mut hits, mut bass, mut loud) = (vec![], vec![], vec![], vec![]);
    for i in 0..steps {
        let x = &mono[i * HOP..i * HOP + SIZE];
        spectrum.of(x, &mut now);
        bass.push(now[1..=low_bins].iter().map(|v| v * v).sum::<f32>());
        loud.push(x[..HOP].iter().map(|v| v * v).sum::<f32>() / HOP as f32);
        now.iter_mut().for_each(|v| *v = (1.0 + 20.0 * *v).ln());
        let rise = |r: std::ops::Range<usize>| now[r.clone()].iter().zip(&before[r.clone()]).map(|(a, b)| (a - b).max(0.0)).sum::<f32>() / r.len() as f32;
        kicks.push(rise(1..low_bins + 1));
        hits.push(rise(low_bins + 1..SIZE / 2));
        std::mem::swap(&mut now, &mut before);
    }
    let top = loud.iter().cloned().fold(0.0, f32::max);
    if top < 1e-6 {
        return Err("is silent".into());
    }
    let busy = hits.iter().sum::<f32>() / steps as f32;
    let attacks: Vec<f32> = {
        let (k, h) = (stand_out(&kicks, per_second), stand_out(&hits, per_second));
        k.iter().zip(&h).map(|(a, b)| a + 0.4 * b).collect()
    };

    let (bpm, fine) = tempo(&attacks, per_second);
    let period = per_second * 60.0 / bpm as f32;
    let (phase, steady) = place(&attacks, period);
    // Hi-hats often fall half way between beats, but the kick drum is where the bass jumps up.
    let jump = |from: f32| {
        let near = |i: usize| (((i as f32 - from) / period + 0.5).rem_euclid(1.0) - 0.5).abs() < 0.13;
        (1..steps).filter(|&i| near(i)).map(|i| (bass[i].sqrt() - bass[i - 1].sqrt()).max(0.0)).sum::<f32>()
    };
    let other = (phase + period / 2.0) % period;
    let phase = if jump(other) > 1.3 * jump(phase) { other } else { phase };
    // An attack shows up as it enters the window, before the window's middle.
    let first = line_up(&mono, rate as f64, ((phase + 2.0) / per_second) as f64, 60.0 / bpm);
    let phase = (first as f32 * per_second).max(0.0);

    // Each beat's bass and loudness.
    let beats = (steps as f32 / period) as usize;
    let mean = |v: &[f32], k: usize| {
        let (a, b) = ((phase + k as f32 * period) as usize, (phase + (k + 1) as f32 * period) as usize);
        let part = &v[a.min(steps - 1)..b.clamp(a + 1, steps.max(a + 1)).min(steps)];
        (part.iter().sum::<f32>() / part.len().max(1) as f32).sqrt()
    };
    let b: Vec<f32> = (0..beats).map(|k| mean(&bass, k)).collect();
    let l: Vec<f32> = (0..beats).map(|k| mean(&loud, k)).collect();
    if beats < 32 {
        return Err("has too few beats to mix".into());
    }
    let usual = |v: &[f32]| {
        let mut s = v.to_vec();
        s.sort_by(f32::total_cmp);
        s[s.len() * 7 / 10]
    };
    let (b_usual, l_usual) = (usual(&b).max(1e-6), usual(&l).max(1e-6));
    let has_bass: Vec<bool> = b.iter().map(|v| *v > b_usual * 0.45).collect();

    // Music changes at the start of a bar, and most of all at the start of a phrase.
    let change = |k: usize, w: usize| {
        let avg = |v: &[f32]| v.iter().sum::<f32>() / v.len().max(1) as f32;
        if k < w || k + w > beats {
            return 0.0;
        }
        (avg(&b[k..k + w]) - avg(&b[k - w..k])).abs() / b_usual + (avg(&l[k..k + w]) - avg(&l[k - w..k])).abs() / l_usual
    };
    let best = |from: usize, step: usize, every: usize, w: usize| {
        let score = |p: usize| (p..beats).step_by(every).map(|k| change(k, w).powi(2)).sum::<f32>();
        (from..every).step_by(step).map(|p| (p, score(p))).fold((from, -1.0), |a, b| if b.1 > a.1 * 1.02 { b } else { a }).0
    };
    let bar = best(0, 1, 4, 4);
    let phrase = best(bar, 4, 16, 8);
    // Count from the phrase start at or before the song's own.
    let shift = (16 - phrase) % 16;
    let first = first - shift as f64 * 60.0 / bpm;

    // Runs of bass and quiet, ignoring gaps under two bars.
    let on = |k: usize| has_bass[k..(k + 4).min(beats)].iter().filter(|x| **x).count() >= 3;
    let bass_in = (0..beats).find(|&k| has_bass[k] && on(k)).unwrap_or(0);
    let bass_out = (0..beats).rev().find(|&k| k >= 3 && has_bass[k] && on(k - 3)).map_or(beats, |k| k + 1);
    let mut drops = vec![];
    let mut gone = 0;
    for k in bass_in..bass_out {
        if has_bass[k] && on(k) {
            if gone >= 8 {
                drops.push((k + shift) as u32);
            }
            gone = 0;
        } else {
            gone += 1;
        }
    }
    let begins = l.iter().position(|v| *v > l_usual * 0.08).unwrap_or(0);
    let ends = l.iter().rposition(|v| *v > l_usual * 0.08).map_or(beats, |k| k + 1);
    let mut levels = vec![(0, false); shift];
    levels.extend(l.iter().zip(&has_bass).map(|(v, on)| ((v / l_usual * 200.0).min(255.0) as u8, *on)));

    Ok(Facts {
        seconds,
        bpm,
        first,
        steady: steady && fine,
        key: key(&mono, rate),
        energy: l_usual.log10() + 0.8 * busy.max(1e-6).log10() + (bpm as f32 - 120.0) / 150.0,
        gain: (0.16 / l_usual).clamp(0.2, 2.5),
        begins: (begins + shift) as u32,
        ends: (ends + shift) as u32,
        bass_in: (bass_in + shift) as u32,
        bass_out: (bass_out + shift) as u32,
        drops,
        levels,
    })
}

/// Takes away the average of the half second around each moment, and scales the rest.
fn stand_out(v: &[f32], per_second: f32) -> Vec<f32> {
    let w = (per_second * 0.25) as usize;
    let mut sums = vec![0.0f64];
    v.iter().for_each(|x| sums.push(sums.last().unwrap() + *x as f64));
    let out: Vec<f32> = (0..v.len())
        .map(|i| {
            let (a, b) = (i.saturating_sub(w), (i + w).min(v.len()));
            (v[i] - ((sums[b] - sums[a]) / (b - a) as f64) as f32).max(0.0)
        })
        .collect();
    let size = (out.iter().map(|x| x * x).sum::<f32>() / out.len().max(1) as f32).sqrt().max(1e-9);
    out.iter().map(|x| (x / size).min(6.0)).collect()
}

/// Beats per minute, and whether one exact tempo fits the whole song.
fn tempo(v: &[f32], per_second: f32) -> (f64, bool) {
    // Roughly: how alike the song is to itself a beat later.
    let middle = ((per_second * 120.0) as usize).min(v.len());
    let part = &v[(v.len() - middle) / 2..][..middle];
    let alike = |lag: f32| {
        let (i, t) = (lag as usize, lag.fract());
        if i + 2 >= part.len() {
            return 0.0;
        }
        let n = part.len() - i - 1;
        (0..n).map(|k| part[k] * (part[k + i] * (1.0 - t) + part[k + i + 1] * t)).sum::<f32>() / n as f32
    };
    let mut rough = (120.0f32, f32::MIN);
    let mut bpm = 70.0f32;
    while bpm < 180.0 {
        let lag = per_second * 60.0 / bpm;
        // People hear a beat near two a second most readily.
        let likely = (-0.5 * ((bpm / 124.0).log2() / 0.45).powi(2)).exp();
        let score = (alike(lag) + 0.6 * alike(lag * 2.0) + 0.5 * alike(lag * 4.0)) * likely;
        if score > rough.1 {
            rough = (bpm, score);
        }
        bpm *= 1.004;
    }
    // Exactly: the steady pulse that stays in step from the first bar to the last.
    let long = v.len() as f64 / per_second as f64;
    let mean = v.iter().sum::<f32>() as f64 / v.len() as f64;
    let in_step = |f: f64| {
        [1.0, 2.0]
            .map(|h| {
                let a = 2.0 * std::f64::consts::PI * f * h / per_second as f64;
                let (s, c) = a.sin_cos();
                let (mut x, mut y, mut re, mut im) = (1.0f64, 0.0f64, 0.0, 0.0);
                for e in v {
                    let e = *e as f64 - mean;
                    re += e * x;
                    im += e * y;
                    (x, y) = (x * c - y * s, x * s + y * c);
                }
                (re * re + im * im).sqrt()
            })
            .iter()
            .sum::<f64>()
    };
    let step = 1.0 / (6.0 * long);
    let search = |centre: f64| {
        let most = (centre * 0.015 / step).ceil() as i64;
        let scores: Vec<f64> = (-most..=most).map(|i| in_step(centre + i as f64 * step)).collect();
        let i = (0..scores.len()).max_by(|a, b| scores[*a].total_cmp(&scores[*b])).unwrap_or(0);
        let mut f = centre + (i as i64 - most) as f64 * step;
        let inside = i > 0 && i + 1 < scores.len();
        if inside {
            let (a, b, c) = (scores[i - 1], scores[i], scores[i + 1]);
            let bend = a - 2.0 * b + c;
            if bend < 0.0 {
                f += 0.5 * (a - c) / bend * step;
            }
        }
        (f, scores[i], inside)
    };
    // Off-beat hi-hats can make a song look alike every beat and a half, but its pulse isn't there.
    let centre = rough.0 as f64 / 60.0;
    let mut found = search(centre);
    let plain = found.1;
    for k in [1.5, 2.0 / 3.0, 4.0 / 3.0, 0.75] {
        if (70.0..180.0).contains(&(centre * k * 60.0)) {
            let other = search(centre * k);
            if other.1 > found.1 && other.1 > plain * 1.5 {
                found = other;
            }
        }
    }
    let (f, _, inside) = found;
    let bpm = f * 60.0;
    // Music made on a computer nearly always has a whole number.
    let whole = bpm.round();
    let near = (bpm - whole).abs() * long / 60.0 < 0.08;
    (if near { whole } else { bpm }, inside)
}

/// Where the beats fall, in steps, and whether they stay there all song.
fn place(v: &[f32], period: f32) -> (f32, bool) {
    const PARTS: usize = 64;
    let fold = |v: &[f32], from: usize| {
        let mut bins = [0.0f32; PARTS];
        for (i, e) in v.iter().enumerate() {
            // Shared between neighbours, or rounding would favour some.
            let at = ((from + i) as f32 / period).fract() * PARTS as f32;
            let t = at.fract();
            bins[at as usize % PARTS] += e * (1.0 - t);
            bins[(at as usize + 1) % PARTS] += e * t;
        }
        let smooth: [f32; PARTS] = std::array::from_fn(|i| {
            (0..5).map(|k| bins[(i + PARTS + k - 2) % PARTS] * [1.0, 2.0, 3.0, 2.0, 1.0][k]).sum()
        });
        let i = (0..PARTS).max_by(|a, b| smooth[*a].total_cmp(&smooth[*b])).unwrap();
        let (a, b, c) = (smooth[(i + PARTS - 1) % PARTS], smooth[i], smooth[(i + 1) % PARTS]);
        let bend = a - 2.0 * b + c;
        let nudge = if bend < 0.0 { 0.5 * (a - c) / bend } else { 0.0 };
        ((i as f32 + nudge) / PARTS as f32, b / (smooth.iter().sum::<f32>() / PARTS as f32).max(1e-9))
    };
    let (at, clear) = fold(v, 0);
    let size = (period * 16.0) as usize;
    let (mut good, mut all) = (0, 0);
    for (n, part) in v.chunks(size.max(1)).enumerate().filter(|(_, p)| p.len() == size) {
        let (here, sharp) = fold(part, n * size);
        // Breaks without drums say nothing either way.
        if sharp > 2.0 {
            let off = ((here - at + 1.5).fract() - 0.5).abs();
            // In a break the loudest thing is often the hi-hat, half way between beats.
            if off < 0.4 {
                all += 1;
                good += (off < 0.1) as usize;
            }
        }
    }
    (at.rem_euclid(1.0) * period, clear > 1.8 && all >= 3 && good * 10 >= all * 8)
}

/// Moves the beat onto the exact moment the drums hit, by laying every beat over the others.
fn line_up(mono: &[f32], rate: f64, about: f64, period: f64) -> f64 {
    // A thousandth of a second each, from 60 before to 60 after.
    const SIDE: i64 = 60;
    let ms = rate / 1000.0;
    let mut sums = [0.0f64; 2 * SIDE as usize];
    let beats = ((mono.len() as f64 / rate - about) / period) as usize;
    for k in 0..beats {
        let from = (about + k as f64 * period) * rate;
        for (i, s) in sums.iter_mut().enumerate() {
            let at = from + (i as i64 - SIDE) as f64 * ms;
            if at >= 0.0 {
                let a = (at as usize).min(mono.len());
                let b = ((at + ms) as usize).min(mono.len());
                *s += mono[a..b].iter().map(|v| v.abs() as f64).sum::<f64>();
            }
        }
    }
    const W: usize = 10;
    let rise = |i: usize| sums[i..i + W].iter().sum::<f64>() - sums[i - W..i].iter().sum::<f64>();
    let best = (W..=sums.len() - W).max_by(|a, b| rise(*a).total_cmp(&rise(*b))).unwrap_or(SIDE as usize);
    about + (best as i64 - SIDE) as f64 / 1000.0
}

fn key(mono: &[f32], rate: f32) -> u8 {
    const N: usize = 8192;
    let mut spectrum = Spectrum::new(N);
    let mut bins = vec![0.0; N / 2];
    let mut notes = [0.0f32; 12];
    // One look in four is plenty.
    for start in (0..mono.len().saturating_sub(N)).step_by(N * 2) {
        spectrum.of(&mono[start..start + N], &mut bins);
        for i in 2..N / 2 - 1 {
            let f = i as f32 * rate / N as f32;
            if (100.0..2000.0).contains(&f) && bins[i] > bins[i - 1] && bins[i] >= bins[i + 1] {
                let note = 12.0 * (f / 440.0).log2() + 9.0;
                notes[(note.round() as i32).rem_euclid(12) as usize] += bins[i].sqrt();
            }
        }
    }
    // How well each note fits a key, from Krumhansl's listening tests.
    const MAJOR: [f32; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
    const MINOR: [f32; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
    let mean = notes.iter().sum::<f32>() / 12.0;
    let fit = |k: usize| {
        let p = if k < 12 { &MAJOR } else { &MINOR };
        let m = p.iter().sum::<f32>() / 12.0;
        let size = p.iter().map(|v| (v - m) * (v - m)).sum::<f32>().sqrt();
        (0..12).map(|i| (notes[(i + k) % 12] - mean) * (p[i] - m)).sum::<f32>() / size
    };
    (0..24).max_by(|a, b| fit(*a).total_cmp(&fit(*b))).unwrap_or(0) as u8
}
