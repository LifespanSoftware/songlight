use songlight::{dj::tag, lock, model::Config, Shared}; use std::{thread, time::Duration};
fn main() {
    let mut c = Config::default(); c.dj.tag.on = true; let sh = Shared::new(c);
    let s = sh.clone(); thread::spawn(move || tag::run(s));
    let show = |w: &str| { thread::sleep(Duration::from_secs(6)); let t = lock(&sh.tag); println!("RESULT {w} voices {:?} sound {:?} problem {:?}", t.voices, t.sound.as_ref().map(|s| (s.rate, s.frames.len() as f32 / s.rate as f32)), t.problem); };
    show("usual"); let last = lock(&sh.tag).voices.last().cloned().unwrap_or_default();
    { let mut c = lock(&sh.cfg); c.dj.tag.voice = last; c.dj.tag.words = "DJ Café & friends <3 in the mix".into(); } show("other voice");
    { let mut c = lock(&sh.cfg); c.dj.tag.recorded = true; c.dj.tag.recording = "C:\\Windows\\Media\\tada.wav".into(); } show("recording");
    lock(&sh.cfg).dj.tag.recording = "C:\\nothing.wav".into(); show("missing");
}
