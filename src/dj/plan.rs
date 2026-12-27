//! Chooses what to play next.
use super::analyse::Facts;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Style {
    #[default]
    Clubbing,
    Party,
    Chill,
}

impl Style {
    pub const ALL: [Style; 3] = [Style::Clubbing, Style::Party, Style::Chill];
    pub fn label(self) -> &'static str {
        ["Clubbing", "House party", "Chill"][self as usize]
    }
    pub fn hint(self) -> &'static str {
        [
            "Starts steady and builds to a peak, with long blends. Best with house, techno, trance and dance music",
            "Livelier from the start, with quicker changes and any kind of music",
            "Slower, gentler songs with long, soft blends",
        ][self as usize]
    }
    fn tempo(self) -> (f64, f64) {
        [(118.0, 140.0), (95.0, 135.0), (70.0, 115.0)][self as usize]
    }
    /// Beats two songs play together.
    pub fn blend(self) -> u32 {
        [32, 16, 32][self as usize]
    }
    /// How lively the music should be this many minutes in, 0 to 1.
    pub fn energy(self, minutes: f32) -> f32 {
        let wave = 0.1 * (minutes / 6.0).sin();
        match self {
            Style::Clubbing => 0.35 + 0.5 * (minutes / 45.0).min(1.0) + wave,
            Style::Party => 0.6 + 0.2 * (minutes / 30.0).min(1.0) + wave,
            Style::Chill => 0.2 + wave,
        }
    }
}

/// The most a song is sped up or slowed down. More starts to sound wrong.
const STRETCH: f64 = 0.06;

/// How much faster `next` must play to keep `beat` beats a minute. `None` means they can't be matched.
/// Half and double time count as the same beat.
pub fn stretch(beat: f64, next: &Facts) -> Option<f64> {
    [1.0, 2.0, 0.5].map(|k| beat * k / next.bpm).into_iter().find(|r| (r - 1.0).abs() <= STRETCH && next.steady)
}

/// 0 when two keys sound good together, 1 when they clash.
fn clash(a: u8, b: u8) -> f32 {
    // Places round the circle of fifths, where neighbours share most of their notes.
    let place = |k: u8| {
        let major = if k < 12 { k } else { (k - 12 + 3) % 12 };
        (major as i32 * 7) % 12
    };
    let d = (place(a) - place(b)).rem_euclid(12);
    match (d.min(12 - d), (a < 12) == (b < 12)) {
        (0, _) => 0.0,
        (1, true) => 0.1,
        (1, false) | (2, _) => 0.5,
        _ => 1.0,
    }
}

pub struct Choice<'a> {
    pub facts: &'a Facts,
    pub artist: &'a str,
}

/// Picks the next song, as a place in the list. `played` is oldest first. `luck` is between 0 and 1 for each song.
pub fn next(songs: &[Option<Choice>], played: &[usize], style: Style, minutes: f32, luck: impl Fn(usize) -> f32) -> Option<usize> {
    let known: Vec<usize> = (0..songs.len()).filter(|&i| songs[i].is_some()).collect();
    let current = played.last().copied();
    let mut free: Vec<usize> = known.iter().copied().filter(|i| !played.contains(i)).collect();
    if free.is_empty() {
        // Everything has been played, so start again with what was heard longest ago.
        let mut old: Vec<usize> = known.iter().copied().filter(|i| Some(*i) != current).collect();
        old.sort_by_key(|i| played.iter().rposition(|p| p == i));
        free = old[..old.len().div_ceil(2)].to_vec();
    }
    // Energy only means something beside the other songs, so go by rank.
    let mut order = known.clone();
    let energy = |i: usize| songs[i].as_ref().unwrap().facts.energy;
    order.sort_by(|a, b| energy(*a).total_cmp(&energy(*b)));
    let rank = |i: usize| order.iter().position(|x| *x == i).unwrap() as f32 / (order.len().max(2) - 1) as f32;

    let (slow, fast) = style.tempo();
    let cost = |i: usize| {
        let s = songs[i].as_ref().unwrap();
        let mut c = 1.6 * (rank(i) - style.energy(minutes)).abs() + 0.3 * luck(i);
        let off = [1.0, 2.0, 0.5].map(|k| (slow - s.facts.bpm * k).max(s.facts.bpm * k - fast).max(0.0)).into_iter().fold(f64::MAX, f64::min);
        c += (off / 12.0).min(2.0) as f32;
        if let Some(now) = current.and_then(|n| songs[n].as_ref()) {
            c += match stretch(now.facts.bpm, s.facts).filter(|_| now.facts.steady) {
                Some(r) => ((r - 1.0).abs() / STRETCH * 0.8) as f32,
                None => 2.5,
            };
            c += 0.6 * clash(now.facts.key, s.facts.key);
            if !s.artist.is_empty() && s.artist == now.artist {
                c += 0.8;
            }
        }
        c
    };
    free.into_iter().min_by(|a, b| cost(*a).total_cmp(&cost(*b)))
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn facts(bpm: f64, key: u8, energy: f32) -> Facts {
        Facts { seconds: 200.0, bpm, first: 0.0, steady: true, key, energy, gain: 1.0, begins: 0, ends: 400, bass_in: 32, bass_out: 368, drops: vec![], levels: vec![] }
    }

    fn set(all: &[Facts], style: Style, count: usize) -> Vec<usize> {
        let songs: Vec<_> = all.iter().map(|f| Some(Choice { facts: f, artist: "" })).collect();
        let mut played = vec![];
        for n in 0..count {
            let i = next(&songs, &played, style, n as f32 * 4.0, |_| 0.0).unwrap();
            played.push(i);
        }
        played
    }

    #[test]
    fn a_club_night_builds_and_keeps_its_tempo() {
        let all: Vec<Facts> = (0..30).map(|i| facts(if i % 5 == 4 { 90.0 } else { 122.0 + (i % 7) as f64 }, 9, i as f32)).collect();
        let order = set(&all, Style::Clubbing, 30);
        let mut once = order.clone();
        once.sort();
        assert_eq!(once, (0..30).collect::<Vec<_>>(), "every song once");
        assert!(order[..12].iter().all(|i| i % 5 != 4), "slow songs wait: {order:?}");
        let avg = |p: &[usize]| p.iter().sum::<usize>() as f32 / p.len() as f32;
        assert!(avg(&order[8..14]) > avg(&order[..4]) + 4.0, "{order:?}");
    }

    #[test]
    fn songs_come_round_again_but_never_twice_running() {
        let all: Vec<Facts> = (0..4).map(|i| facts(124.0, 0, i as f32)).collect();
        let order = set(&all, Style::Party, 20);
        assert!(order.windows(2).all(|w| w[0] != w[1]), "{order:?}");
        assert_eq!(set(&all[..1], Style::Party, 1), [0]);
        let one = [Some(Choice { facts: &all[0], artist: "" })];
        assert_eq!(next(&one, &[0], Style::Party, 0.0, |_| 0.0), None);
    }

    #[test]
    fn beats_and_keys_that_go_together() {
        assert_eq!(stretch(128.0, &facts(64.0, 0, 0.0)), Some(1.0));
        assert!(stretch(128.0, &facts(124.0, 0, 0.0)).is_some());
        assert!(stretch(128.0, &facts(105.0, 0, 0.0)).is_none());
        assert_eq!(clash(0, 21), 0.0, "C major and A minor");
        assert_eq!(clash(0, 7), 0.1, "C and G");
        assert_eq!(clash(0, 6), 1.0, "C and F#");
    }
}
