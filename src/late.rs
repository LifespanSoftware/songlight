//! Holds the music back a little, for speakers that play late.
use crate::audio::AudioState;
use crate::music::Track;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// The longest wait, in thousandths of a second.
pub const MOST: u32 = 1000;

type Moment = (Option<Track>, AudioState);

#[derive(Default)]
pub struct Late {
    past: VecDeque<(Instant, Moment)>,
}

impl Late {
    /// Takes in what is happening now, and gives back what happened `wait` thousandths of a second ago.
    pub fn pass(&mut self, at: Instant, now: Moment, wait: u32) -> Moment {
        // Keep the longest wait, so moving the slider works straight away.
        self.past.push_back((at, now));
        let ago = |t: Instant| at.saturating_duration_since(t);
        while self.past.get(1).is_some_and(|p| ago(p.0) >= Duration::from_millis(MOST.into())) {
            self.past.pop_front();
        }
        let wait = Duration::from_millis(wait.min(MOST).into());
        let (_, then) = self.past.iter().rev().find(|p| ago(p.0) >= wait).unwrap_or(&self.past[0]);
        then.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beats_come_back_as_late_as_asked() {
        for wait in [0, 25, 200, 1000, 5000] {
            let (mut late, start) = (Late::default(), Instant::now());
            let mut seen = None;
            for i in 0..200u64 {
                // The only beat is a second in.
                let a = AudioState { beats: (i >= 40) as u64, ..Default::default() };
                let (_, a) = late.pass(start + Duration::from_millis(i * 25), (None, a), wait);
                if a.beats == 1 && seen.is_none() {
                    seen = Some(i * 25);
                }
            }
            assert_eq!(seen, Some(1000 + wait.min(MOST) as u64), "{wait}");
            assert!(late.past.len() <= 42);
        }
    }
}
