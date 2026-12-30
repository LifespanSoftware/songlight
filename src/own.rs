//! Light shows people make themselves.
use crate::model::Rgb;
use crate::shows::{Group, Motion, Show};
use serde::{Deserialize, Serialize};
use std::mem::discriminant;

/// The most colours in one list, so they still fit on the page.
pub const MOST_COLOURS: usize = 8;
pub const MOST_SHOWS: usize = 60;
pub const LONGEST_NAME: usize = 30;

/// How a show moves. Kept in settings, so never rename one.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Move {
    // On the beat.
    Step,
    Pulse,
    Chase,
    Split,
    Bounce,
    Fill,
    Burst,
    Sides,
    Mirror,
    // In their own time.
    Still,
    Drift,
    Wave,
    Breathe,
    Flicker,
    Twinkle,
    Comet,
    Storm,
}

impl Move {
    pub const ALL: [Move; 17] = [
        Move::Step,
        Move::Pulse,
        Move::Chase,
        Move::Split,
        Move::Bounce,
        Move::Fill,
        Move::Burst,
        Move::Sides,
        Move::Mirror,
        Move::Still,
        Move::Drift,
        Move::Wave,
        Move::Breathe,
        Move::Flicker,
        Move::Twinkle,
        Move::Comet,
        Move::Storm,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Move::Step => "Swap",
            Move::Pulse => "Pulse",
            Move::Chase => "Chase",
            Move::Split => "Split",
            Move::Bounce => "Bounce",
            Move::Fill => "Fill",
            Move::Burst => "Burst",
            Move::Sides => "Sides",
            Move::Mirror => "Mirror",
            Move::Still => "Still",
            Move::Drift => "Drift",
            Move::Wave => "Wave",
            Move::Breathe => "Breathe",
            Move::Flicker => "Flicker",
            Move::Twinkle => "Twinkle",
            Move::Comet => "Comet",
            Move::Storm => "Storm",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Move::Step => "Every light changes to its next colour on the beat",
            Move::Pulse => "All lights swell together on the beat",
            Move::Chase => "A bright light steps along on the beat",
            Move::Split => "Alternate lights swap colours",
            Move::Bounce => "One light runs back and forth",
            Move::Fill => "Lights come on one by one, then start again",
            Move::Burst => "One light at a time flares and fades",
            Move::Sides => "The two halves of the room take turns",
            Move::Mirror => "Opens out from the middle to both ends",
            Move::Still => "The lights hold their first colour",
            Move::Drift => "Colours cross the lights slowly",
            Move::Wave => "Colours cross slowly while the brightness rolls along",
            Move::Breathe => "All lights fade slowly in and out",
            Move::Flicker => "Flickers like a flame, between the first two colours",
            Move::Twinkle => "The first colour, with sparkles of the second",
            Move::Comet => "A bright light glides across with a glowing tail",
            Move::Storm => "Dim and drifting, with a flash of the last colour now and then",
        }
    }

    pub(crate) fn motion(self) -> Motion {
        match self {
            Move::Step => Motion::Step,
            Move::Pulse => Motion::Pulse,
            Move::Chase => Motion::Chase,
            Move::Split => Motion::Split,
            Move::Bounce => Motion::Bounce,
            Move::Fill => Motion::Fill,
            Move::Burst => Motion::Burst,
            Move::Sides => Motion::Sides,
            Move::Mirror => Motion::Mirror,
            Move::Still => Motion::Still,
            Move::Drift => Motion::Drift(7.0),
            Move::Wave => Motion::Wave(9.0),
            Move::Breathe => Motion::Breathe,
            Move::Flicker => Motion::Flicker(0.6),
            Move::Twinkle => Motion::Twinkle,
            Move::Comet => Motion::Comet(4.0),
            Move::Storm => Motion::Storm,
        }
    }

    pub fn on_the_beat(self) -> bool {
        self.motion().on_the_beat()
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Own {
    pub id: String,
    pub name: String,
    /// Several on the beat, taken in turn, or one that isn't.
    #[serde(deserialize_with = "known_moves")]
    pub moves: Vec<Move>,
    pub colours: Vec<Rgb>,
    /// Lights have colours of their own.
    pub each: bool,
    /// Those colours, in the same order as the lights. A light without any uses the show's.
    pub lights: Vec<Vec<Rgb>>,
    /// 0 to 1.
    pub speed: f32,
}

impl Default for Own {
    fn default() -> Self {
        Own { id: String::new(), name: String::new(), moves: vec![Move::Step], colours: vec![[255, 0, 0], [0, 0, 255]], each: false, lights: vec![], speed: 0.5 }
    }
}

/// Leaves out moves this version doesn't have.
fn known_moves<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Move>, D::Error> {
    Ok(Vec::<serde_json::Value>::deserialize(d)?.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect())
}

impl Own {
    /// A copy of a show, to change. `have` are the ones made already.
    pub fn copy(of: &Show, speed: f32, have: &[Own]) -> Own {
        let same = |a: &Motion| Move::ALL.into_iter().find(|m| discriminant(&m.motion()) == discriminant(a));
        let mut moves: Vec<Move> = vec![];
        for m in of.motions.iter().filter_map(same) {
            if !moves.contains(&m) {
                moves.push(m);
            }
        }
        let free = |id: &String| have.iter().all(|o| o.id != *id);
        let unused = |name: &String| have.iter().all(|o| o.name != *name);
        Own {
            id: (1..).map(|i| format!("own-{i}")).find(free).unwrap_or_default(),
            name: std::iter::once("My show".to_string()).chain((2..).map(|i| format!("My show {i}"))).find(unused).unwrap_or_default(),
            moves,
            colours: of.colours.iter().copied().take(MOST_COLOURS).collect(),
            each: !of.lights.is_empty(),
            lights: of.lights.to_vec(),
            speed,
        }
    }

    pub fn show(&self) -> Show<'_> {
        let name = if self.name.trim().is_empty() { "My show" } else { self.name.trim() };
        Show {
            id: &self.id,
            name,
            hint: self.moves.first().map_or("", |m| if self.moves.len() > 1 { "Your own show, with several movements in turn" } else { m.hint() }),
            group: Group::Yours,
            colours: &self.colours,
            motions: self.moves.iter().map(|m| m.motion()).collect::<Vec<_>>().into(),
            lights: if self.each { &self.lights } else { &[] },
        }
    }

    /// Turns a movement on or off. There is always at least one, and one that keeps its own time is on its own.
    pub fn press(&mut self, m: Move) {
        if !m.on_the_beat() || self.moves.iter().any(|o| !o.on_the_beat()) {
            self.moves = vec![m];
        } else if !self.moves.contains(&m) {
            self.moves.push(m);
        } else if self.moves.len() > 1 {
            self.moves.retain(|o| *o != m);
        }
    }

    /// Gives lights their own colours, starting with one each from the show's.
    pub fn split_up(&mut self, lights: usize) {
        self.each = true;
        self.lights.resize(self.lights.len().max(lights), vec![]);
        for (i, l) in self.lights.iter_mut().enumerate().filter(|(_, l)| l.is_empty()) {
            l.push(self.colours[i % self.colours.len()]);
        }
    }

    /// Every colour it uses, once each, for showing beside its name.
    pub fn all_colours(&self, lights: usize) -> Vec<Rgb> {
        if !self.each {
            return self.colours.clone();
        }
        let mut all: Vec<Rgb> = vec![];
        for l in 0..lights {
            for c in self.lights.get(l).filter(|l| !l.is_empty()).unwrap_or(&self.colours) {
                if !all.contains(c) {
                    all.push(*c);
                }
            }
        }
        all.truncate(MOST_COLOURS);
        if all.is_empty() { self.colours.clone() } else { all }
    }

    /// Puts right anything that couldn't be played.
    pub fn clean(&mut self) {
        let usual = Own::default();
        self.name = self.name.chars().filter(|c| !c.is_control()).take(LONGEST_NAME).collect();
        self.speed = if self.speed.is_finite() { self.speed.clamp(0.0, 1.0) } else { usual.speed };
        let mut moves = vec![];
        for &m in &self.moves {
            if !moves.contains(&m) && moves.iter().all(|o: &Move| o.on_the_beat() && m.on_the_beat()) {
                moves.push(m);
            }
        }
        self.moves = if moves.is_empty() { usual.moves } else { moves };
        if self.colours.is_empty() {
            self.colours = usual.colours;
        }
        self.colours.truncate(MOST_COLOURS);
        self.lights.truncate(512);
        self.lights.iter_mut().for_each(|l| l.truncate(MOST_COLOURS));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Config, Mode};
    use crate::shows::{find, SHOWS};

    #[test]
    fn every_ready_made_show_can_be_copied() {
        let mut have = vec![];
        for s in SHOWS {
            let own = Own::copy(s, 0.7, &have);
            let mut clean = own.clone();
            clean.clean();
            assert_eq!(clean, own, "{}", s.id);
            assert_eq!(own.show().follows_beat(), s.follows_beat());
            assert_eq!(own.show().colours, s.colours);
            assert!(find(&own.id).is_none());
            have.push(own);
        }
        assert_eq!((have[0].id.as_str(), have[1].id.as_str()), ("own-1", "own-2"));
        assert_eq!((have[0].name.as_str(), have[1].name.as_str()), ("My show", "My show 2"));
    }

    #[test]
    fn movements_mix_only_when_they_follow_the_beat() {
        let mut o = Own::default();
        o.press(Move::Step);
        assert_eq!(o.moves, [Move::Step], "always one left");
        o.press(Move::Chase);
        assert_eq!(o.moves, [Move::Step, Move::Chase]);
        o.press(Move::Step);
        assert_eq!(o.moves, [Move::Chase]);
        o.press(Move::Wave);
        assert_eq!(o.moves, [Move::Wave]);
        o.press(Move::Burst);
        assert_eq!(o.moves, [Move::Burst]);
    }

    #[test]
    fn settings_from_elsewhere_are_put_right() {
        let text = r#"{"mode":"Show","show":"own-1","own":[{"id":"own-1","moves":["Wave","Newer","Step"],"colours":[],"speed":7}]}"#;
        let c = serde_json::from_str::<Config>(text).unwrap().cleaned();
        assert_eq!((c.own[0].moves.as_slice(), c.own[0].colours.len(), c.own[0].speed), ([Move::Wave].as_slice(), 2, 1.0));
        assert_eq!(c.now_showing().id, "own-1");
        let again: Config = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(again.own, c.own);
    }

    #[test]
    fn the_speed_goes_with_the_show() {
        let mut c = Config { own: vec![Own { id: "own-1".into(), ..Default::default() }], show: "own-1".into(), speed: 0.2, mode: Mode::Show, ..Default::default() };
        *c.pace_mut() = 0.9;
        assert_eq!((c.pace(), c.speed, c.own[0].speed), (0.9, 0.2, 0.9));
        c.show = "ocean".into();
        assert_eq!(c.pace(), 0.2);
        (c.show, c.mode) = ("own-1".into(), Mode::Auto);
        *c.pace_mut() = 0.4;
        assert_eq!((c.pace(), c.own[0].speed), (0.4, 0.9));
    }

    #[test]
    fn taking_a_light_away_keeps_the_others_colours() {
        let mut o = Own { id: "own-1".into(), colours: vec![[255, 0, 0], [0, 255, 0], [0, 0, 255]], ..Default::default() };
        o.split_up(3);
        let mut c = Config { own: vec![o], ..Default::default() };
        c.remove_light(1);
        assert_eq!(c.own[0].lights, [vec![[255, 0, 0]], vec![[0, 0, 255]]]);
        assert_eq!(c.lights.len(), 3);
        assert_eq!(c.own[0].all_colours(2), [[255, 0, 0], [0, 0, 255]]);
    }
}
