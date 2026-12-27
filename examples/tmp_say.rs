use songlight::{dj::tag, lock, model::Config, Shared}; use std::{thread, time::Duration};
fn main() {
    let mut c = Config::default(); c.dj.tag.on = true; c.dj.tag.recorded = true; let sh = Shared::new(c);
    let s = sh.clone(); thread::spawn(move || tag::run(s));
    tag::add(&sh, ["tada.wav", "chimes.wav", "tada.wav", "none.wav"].map(|f| format!("C:\\Windows\\Media\\{f}").into()).to_vec());
    thread::sleep(Duration::from_secs(3));
    let show = |w: &str| { thread::sleep(Duration::from_secs(4)); let t = lock(&sh.tag); println!("RESULT {w} {:?} problem {:?} refused {:?}", t.sounds.iter().map(|s| (&s.0, s.1.frames.len() as f32 / s.1.rate as f32)).collect::<Vec<_>>(), t.problem, t.refused); };
    let added = std::mem::take(&mut lock(&sh.tag).added); lock(&sh.cfg).dj.tag.recordings = added; show("own");
    lock(&sh.cfg).dj.tag.recorded = false; show("spoken");
}
