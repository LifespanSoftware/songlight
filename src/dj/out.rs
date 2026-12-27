//! Sends the mix to the speakers.
use super::mix::Mixer;
use crate::lock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct Speakers {
    /// The speakers changed or went away, so open them again.
    pub lost: Arc<AtomicBool>,
    #[cfg(all(windows, not(test)))]
    _stream: cpal::Stream,
}

#[cfg(all(windows, not(test)))]
pub fn open(mixer: &Arc<Mutex<Mixer>>) -> Result<Speakers, String> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    let say = |e: cpal::Error| format!("Can't play through this PC's speakers ({e})");
    let device = cpal::default_host().default_output_device().ok_or("This PC has no speakers or headphones to play through")?;
    let config: cpal::StreamConfig = device.default_output_config().map_err(say)?.into();
    let (channels, rate) = (config.channels.max(1) as usize, config.sample_rate);
    let lost = Arc::new(AtomicBool::new(false));
    let (gone, mixer) = (lost.clone(), mixer.clone());
    let mut part: Vec<[f32; 2]> = vec![];
    let stream = device
        .build_output_stream(
            config,
            move |out: &mut [f32], info: &cpal::OutputCallbackInfo| {
                let t = info.timestamp();
                let wait = t.playback.checked_duration_since(t.callback).unwrap_or_default().min(Duration::from_millis(500));
                part.resize(out.len() / channels, [0.0; 2]);
                lock(&mixer).render(&mut part, rate, Instant::now() + wait);
                for (to, from) in out.chunks_exact_mut(channels).zip(&part) {
                    if channels == 1 {
                        to[0] = (from[0] + from[1]) / 2.0;
                    } else {
                        to.fill(0.0);
                        to[..2].copy_from_slice(from);
                    }
                }
            },
            move |e: cpal::Error| {
                use cpal::ErrorKind::*;
                if !matches!(e.kind(), Xrun | RealtimeDenied | DeviceChanged) {
                    gone.store(true, Ordering::Relaxed);
                }
            },
            None,
        )
        .map_err(say)?;
    stream.play().map_err(say)?;
    Ok(Speakers { lost, _stream: stream })
}

/// Elsewhere the mix runs in time but makes no sound, for trying the window. Tests are silent everywhere, because they also run on the owner's PC.
#[cfg(any(test, not(windows)))]
pub fn open(mixer: &Arc<Mutex<Mixer>>) -> Result<Speakers, String> {
    let lost = Arc::new(AtomicBool::new(false));
    let (end, mixer) = (Arc::downgrade(&lost), Arc::downgrade(mixer));
    std::thread::spawn(move || {
        let (start, mut done) = (Instant::now(), 0u64);
        while let (Some(_), Some(m)) = (end.upgrade(), mixer.upgrade()) {
            let due = (start.elapsed().as_secs_f64() * 48000.0) as u64;
            let mut part = vec![[0.0; 2]; (due - done).min(48000) as usize];
            done = due;
            lock(&m).render(&mut part, 48000, Instant::now());
            std::thread::sleep(Duration::from_millis(10));
        }
    });
    Ok(Speakers { lost })
}

impl Speakers {
    pub fn lost(&self) -> bool {
        self.lost.load(Ordering::Relaxed)
    }
}
