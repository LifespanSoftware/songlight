//! Listens to what the PC is playing and finds the beat.
use std::collections::VecDeque;

#[derive(Clone, Debug, Default)]
pub struct AudioState {
    /// True while the PC's sound is being read successfully.
    pub working: bool,
    pub problem: String,
    /// Loudness now, 0 to 1, relative to the recent peak.
    pub level: f32,
    /// How lively the last few seconds were, 0 to 1.
    pub energy: f32,
    /// Counts up by one on every beat.
    pub beats: u64,
    pub bpm: Option<f32>,
    /// Counts up by one when the beat comes back after a break without it.
    pub drops: u64,
    /// Climbs from 0 to 1 in the bars before a drop, when it is known one is coming.
    pub build: f32,
}

/// Beats closer than this are ignored, so lights never flash more than three times a second.
pub const MIN_GAP: f32 = 0.334;

pub struct Detector {
    hop: usize,
    dt: f32,
    a: f32,
    low: [f32; 2],
    sum_low: f32,
    sum_all: f32,
    n: usize,
    peak_low: f32,
    peak_all: f32,
    recent: VecDeque<f32>,
    rises: VecDeque<f32>,
    since: f32,
    gaps: VecDeque<f32>,
    avg: f32,
    rate: f32,
    /// Bass over the last half second, and usually.
    bass_now: f32,
    bass_usual: f32,
    /// Seconds the bass has been missing while other sound carries on.
    lull: f32,
    /// Seconds with almost no sound at all.
    quiet: f32,
    /// Beats since the music started.
    run: u32,
    pub state: AudioState,
}

impl Detector {
    pub fn new(sample_rate: u32) -> Self {
        let sr = sample_rate.max(8000) as f32;
        let hop = (sr * 0.01) as usize;
        Detector {
            hop,
            dt: hop as f32 / sr,
            a: 1.0 - (-2.0 * std::f32::consts::PI * 140.0 / sr).exp(),
            low: [0.0; 2],
            sum_low: 0.0,
            sum_all: 0.0,
            n: 0,
            peak_low: 0.0,
            peak_all: 0.0,
            recent: VecDeque::from(vec![0.0; 4]),
            rises: VecDeque::new(),
            since: 9.0,
            gaps: VecDeque::new(),
            avg: 0.0,
            rate: 0.0,
            bass_now: 0.0,
            bass_usual: 0.0,
            lull: 0.0,
            quiet: 0.0,
            run: 0,
            state: AudioState { working: true, ..Default::default() },
        }
    }

    pub fn push(&mut self, sample: f32) {
        let s = if sample.is_finite() { sample } else { 0.0 };
        self.low[0] += (s - self.low[0]) * self.a;
        self.low[1] += (self.low[0] - self.low[1]) * self.a;
        self.sum_low += self.low[1] * self.low[1];
        self.sum_all += s * s;
        self.n += 1;
        if self.n == self.hop {
            let (l, all) = ((self.sum_low / self.hop as f32).sqrt(), (self.sum_all / self.hop as f32).sqrt());
            (self.n, self.sum_low, self.sum_all) = (0, 0.0, 0.0);
            self.hop(l, all);
        }
    }

    /// Takes the loudness of the bass, and of everything, over the next hundredth of
    /// a second. Phones send these instead of sound.
    pub fn hop(&mut self, low: f32, all: f32) {
        let ok = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        let (low, all) = (ok(low), ok(all));
        // Recent peaks set the scale, so the Spotify volume slider does not matter.
        let fall = (-self.dt / 8.0).exp();
        self.peak_low = (self.peak_low * fall).max(low);
        self.peak_all = (self.peak_all * fall).max(all);
        let silent = self.peak_all < 0.0005;
        let x = if silent { 0.0 } else { low / self.peak_low.max(1e-5) };
        let level = if silent { 0.0 } else { all / self.peak_all };

        // A beat is a sudden rise in bass compared with 40 ms ago.
        let before = self.recent.pop_front().unwrap_or(0.0);
        self.recent.push_back(x);
        let rise = (x - before).max(0.0);
        let mean = self.rises.iter().sum::<f32>() / self.rises.len().max(1) as f32;
        self.rises.push_back(rise);
        if self.rises.len() > 150 {
            self.rises.pop_front();
        }
        self.since += self.dt;
        self.follow_bass(low, if silent { 0.0 } else { level });
        if !silent && rise > 0.16 + mean * 1.6 && x > 0.35 && self.since >= MIN_GAP {
            if self.since < 2.0 {
                self.gaps.push_back(self.since);
                if self.gaps.len() > 16 {
                    self.gaps.pop_front();
                }
            } else {
                self.gaps.clear();
            }
            self.since = 0.0;
            self.state.beats += 1;
            if self.lull > 1.5 {
                self.state.drops += 1;
            }
            self.lull = 0.0;
            self.run += 1;
            self.rate += 0.25;
        }
        self.rate *= (-self.dt / 4.0).exp();
        self.avg += (level - self.avg) * (self.dt / 5.0).min(1.0);

        let s = &mut self.state;
        s.level += (level - s.level) * if level > s.level { 0.6 } else { 0.12 };
        // `rate` settles near the number of beats per second.
        s.energy = if silent { 0.0 } else { (self.avg * 0.9 + (self.rate / 2.1).min(1.0) * 0.45).clamp(0.0, 1.0) };
        s.bpm = if self.since > 3.0 { None } else { tempo(&self.gaps) };
    }

    /// Notices when the bass goes away in the middle of a song.
    fn follow_bass(&mut self, low: f32, level: f32) {
        self.bass_now += (low - self.bass_now) * (self.dt / 0.5).min(1.0);
        self.quiet = if level < 0.03 { self.quiet + self.dt } else { 0.0 };
        if self.quiet > 0.8 {
            // A pause or a new song, not a break.
            (self.lull, self.run, self.bass_usual) = (0.0, 0, 0.0);
        } else if self.run >= 12 && self.bass_now < self.bass_usual * 0.4 {
            self.lull += self.dt;
            if self.lull > 45.0 {
                // The song has settled into something quieter.
                (self.lull, self.run, self.bass_usual) = (0.0, 0, self.bass_now);
            }
        } else {
            self.bass_usual += (self.bass_now - self.bass_usual) * (self.dt / 4.0).min(1.0);
            if self.bass_now > self.bass_usual * 0.7 {
                self.lull = 0.0;
            }
        }
    }
}

/// Tempo from the usual gap between beats, if they are regular.
fn tempo(gaps: &VecDeque<f32>) -> Option<f32> {
    if gaps.len() < 6 {
        return None;
    }
    let mut g: Vec<f32> = gaps.iter().copied().collect();
    g.sort_by(f32::total_cmp);
    let mid = g[g.len() / 2];
    let close: Vec<f32> = g.iter().copied().filter(|x| (x / mid - 1.0).abs() < 0.08).collect();
    if close.len() * 10 < g.len() * 6 {
        return None;
    }
    Some(60.0 / (close.iter().sum::<f32>() / close.len() as f32))
}

#[cfg(windows)]
pub use win::run;

#[cfg(windows)]
mod win {
    use super::*;
    use crate::{lock, Shared};
    use std::sync::Arc;
    use std::time::{Duration, Instant};
    use windows::Win32::Media::Audio::*;
    use windows::Win32::System::Com::*;

    // Loopback means hearing what goes to the speakers.
    const FLOW: EDataFlow = if cfg!(feature = "capture-test") { eCapture } else { eRender };
    const FLAGS: u32 = if cfg!(feature = "capture-test") { 0 } else { AUDCLNT_STREAMFLAGS_LOOPBACK };

    pub fn run(shared: Arc<Shared>) {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        while !shared.stopping() {
            if let Err(e) = unsafe { listen(&shared) } {
                let mut a = lock(&shared.audio);
                a.working = false;
                a.level = 0.0;
                a.bpm = None;
                a.problem = format!("Can't hear the PC's sound ({})", crate::why(&e));
            }
            std::thread::sleep(Duration::from_millis(700));
        }
    }

    unsafe fn device_id(d: &IMMDevice) -> windows::core::Result<String> {
        let p = d.GetId()?;
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const _));
        Ok(s)
    }

    /// Returns Ok when the default speakers change, so the caller can start again.
    unsafe fn listen(shared: &Shared) -> windows::core::Result<()> {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let dev = all.GetDefaultAudioEndpoint(FLOW, eMultimedia)?;
        let id = device_id(&dev)?;
        let client: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
        let fmt = client.GetMixFormat()?;
        let (channels, rate, bits) = ((*fmt).nChannels as usize, (*fmt).nSamplesPerSec, (*fmt).wBitsPerSample);
        let started = client.Initialize(AUDCLNT_SHAREMODE_SHARED, FLAGS, 2_000_000, 0, fmt, None);
        CoTaskMemFree(Some(fmt as *const _));
        started?;
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;

        let mut det = Detector::new(rate);
        // Keep counting from where the last device stopped.
        det.state.beats = lock(&shared.audio).beats;
        let mut heard = Instant::now();
        let mut checked = Instant::now();
        while !shared.stopping() {
            std::thread::sleep(Duration::from_millis(5));
            while capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
                capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let quiet = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null();
                for f in 0..frames as usize {
                    let mut sum = 0.0;
                    if !quiet {
                        // The first two channels are left and right.
                        for c in 0..channels.min(2) {
                            let i = f * channels + c;
                            sum += match bits {
                                32 => (data as *const f32).add(i).read_unaligned(),
                                16 => (data as *const i16).add(i).read_unaligned() as f32 / 32768.0,
                                _ => 0.0,
                            };
                        }
                    }
                    det.push(sum / channels.clamp(1, 2) as f32);
                }
                capture.ReleaseBuffer(frames)?;
                heard = Instant::now();
            }
            // Windows sends nothing at all while nothing plays, so fill in the silence.
            if heard.elapsed() > Duration::from_millis(80) {
                let missing = (heard.elapsed().as_secs_f32() * rate as f32) as usize;
                (0..missing.min(rate as usize)).for_each(|_| det.push(0.0));
                heard = Instant::now();
            }
            *lock(&shared.audio) = det.state.clone();
            if checked.elapsed() > Duration::from_secs(2) {
                checked = Instant::now();
                if device_id(&all.GetDefaultAudioEndpoint(FLOW, eMultimedia)?)? != id {
                    break;
                }
            }
        }
        let _ = client.Stop();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A kick drum over a bass line and hiss.
    fn song(bpm: f32, secs: f32, gain: f32, sr: u32) -> Vec<f32> {
        let mut seed = 1u32;
        let gap = 60.0 / bpm;
        (0..(secs * sr as f32) as usize)
            .map(|i| {
                let t = i as f32 / sr as f32;
                let k = t % gap;
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let hiss = (seed >> 16) as f32 / 65536.0 - 0.5;
                let kick = (-k * 18.0).exp() * (6.283 * (50.0 * k + 6.0 * (1.0 - (-k * 40.0).exp()))).sin();
                let bass = 0.22 * (6.283 * 82.0 * t).sin() + 0.1 * (6.283 * 440.0 * t).sin();
                gain * (kick * 0.8 + bass + hiss * 0.12)
            })
            .collect()
    }

    fn listen(s: &[f32], sr: u32) -> AudioState {
        let mut d = Detector::new(sr);
        s.iter().for_each(|&x| d.push(x));
        d.state
    }

    #[test]
    fn finds_the_tempo_at_any_volume() {
        for (bpm, gain, sr) in [(90.0, 1.0, 48000), (120.0, 0.05, 44100), (128.0, 0.5, 48000), (174.0, 0.8, 96000)] {
            let s = listen(&song(bpm, 20.0, gain, sr), sr);
            let want = 20.0 * bpm / 60.0;
            assert!((s.beats as f32 - want).abs() <= want * 0.06 + 1.0, "{bpm}: {} beats, wanted {want}", s.beats);
            assert!((s.bpm.unwrap() - bpm).abs() < 2.0, "{bpm}: {:?}", s.bpm);
            assert!(s.energy > 0.35, "{}", s.energy);
        }
    }

    #[test]
    fn silence_and_steady_tones_have_no_beat() {
        assert_eq!(listen(&vec![0.0; 480000], 48000).beats, 0);
        let hum: Vec<f32> = (0..480000).map(|i| 0.4 * (i as f32 * 0.0105).sin()).collect();
        assert!(listen(&hum, 48000).beats <= 1);
    }

    #[test]
    fn a_drop_is_the_beat_coming_back() {
        let sr = 48000;
        let beat = song(125.0, 12.0, 0.6, sr);
        let pad = |secs: f32, gain: f32| (0..(secs * sr as f32) as usize).map(move |i| gain * (6.283 * 700.0 * i as f32 / sr as f32).sin());
        let with = |gap: Vec<f32>| listen(&[beat.clone(), gap, beat.clone()].concat(), sr).drops;
        assert_eq!(with(pad(6.0, 0.15).collect()), 1, "a break with the tune still going");
        assert_eq!(with(pad(6.0, 0.0).collect()), 0, "a gap between songs");
        assert_eq!(with(pad(0.7, 0.15).collect()), 0, "one missed beat");
        assert_eq!(listen(&song(125.0, 30.0, 0.6, sr), sr).drops, 0, "a steady song");
    }

    #[test]
    fn never_flashes_more_than_three_times_a_second() {
        assert!(listen(&song(400.0, 10.0, 0.8, 48000), 48000).beats <= 30);
    }
}
