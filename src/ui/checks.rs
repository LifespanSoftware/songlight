//! Uses the window the way a person does: reads what it says, presses its buttons and looks at
//! what changed. Every feature in the window has a check here (see CLAUDE.md). They need no
//! screen, lights or music, and never touch this PC's own settings.
use super::*;
use eframe::egui::epaint::ClippedShape;
use songlight::{dj, model::Part};

/// The smallest window, the usual one and a big one. They match main.rs.
const SIZES: [Vec2; 3] = [vec2(820.0, 620.0), vec2(1060.0, 760.0), vec2(1920.0, 1040.0)];

struct Words {
    text: String,
    at: Rect,
    /// The part of the window it's in, such as a scrolling list.
    seen: Rect,
}

struct Window {
    app: App,
    ctx: Context,
    size: Vec2,
    time: f64,
    words: Vec<Words>,
    /// Where the mouse wheel turns, if not low down in the middle.
    over: Option<Pos2>,
}

fn read(shapes: &[ClippedShape]) -> Vec<Words> {
    fn add(s: &Shape, seen: Rect, out: &mut Vec<Words>) {
        match s {
            Shape::Vec(v) => v.iter().for_each(|s| add(s, seen, out)),
            Shape::Text(t) if !t.galley.text().trim().is_empty() => out.push(Words { text: t.galley.text().into(), at: t.visual_bounding_rect(), seen }),
            _ => {}
        }
    }
    let mut out = vec![];
    shapes.iter().for_each(|s| add(&s.shape, s.clip_rect, &mut out));
    out
}

impl Window {
    fn open(size: Vec2, cfg: Config) -> Self {
        let ctx = Context::default();
        style(&ctx);
        let mut w = Window { app: App::with(Shared::new(cfg)), ctx, size, time: 0.0, words: vec![], over: None };
        w.settle();
        w
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.05;
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)), time: Some(self.time), events, focused: true, ..Default::default() };
        let app = &mut self.app;
        let mut out = self.ctx.run_ui(input, |ui| {
            app.draw(ui);
        });
        // Nothing is drawn, so the pictures have nowhere to go.
        out.textures_delta.clear();
        self.words = read(&out.shapes);
    }

    /// A few frames, as some things take one to find their place.
    fn settle(&mut self) {
        for _ in 0..6 {
            self.frame(vec![]);
        }
    }

    fn click(&mut self, at: Pos2) {
        let press = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![press(true)]);
        self.frame(vec![press(false)]);
        // Out of the way, so no hint covers anything, and not soon enough to be a double click.
        self.frame(vec![Event::PointerGone]);
        self.time += 1.0;
        self.settle();
    }

    fn places(&self, text: &str) -> Vec<Rect> {
        self.words.iter().filter(|w| w.text == text && w.seen.contains(w.at.center())).map(|w| w.at).collect()
    }

    fn says(&self, text: &str) -> bool {
        self.words.iter().any(|w| w.text.contains(text))
    }

    /// Finds these words, scrolling down for them if need be.
    fn find(&mut self, text: &str, nth: usize) -> Pos2 {
        for _ in 0..40 {
            if let Some(r) = self.places(text).get(nth) {
                return r.center();
            }
            let over = self.over.unwrap_or(pos2(self.size.x / 2.0, self.size.y - 60.0));
            self.frame(vec![Event::PointerMoved(over), Event::MouseWheel { unit: MouseWheelUnit::Point, delta: vec2(0.0, -60.0), source: MouseWheelSource::Unknown, phase: TouchPhase::Move, modifiers: Default::default() }]);
            self.settle();
        }
        let seen: Vec<_> = self.words.iter().map(|w| w.text.as_str()).collect();
        panic!("nothing in the window says {text:?}. It says: {seen:?}");
    }

    fn press(&mut self, text: &str) {
        self.press_nth(text, 0);
    }

    fn press_nth(&mut self, text: &str, nth: usize) {
        let at = self.find(text, nth);
        self.click(at);
    }

    /// Opens a page from the bar along the top.
    fn go(&mut self, page: &str) {
        let at = self.words.iter().find(|w| w.text == page && w.at.top() < 56.0).unwrap_or_else(|| panic!("no page called {page}")).at.center();
        self.click(at);
    }

    fn cfg(&self) -> Config {
        lock(&self.app.shared.cfg).clone()
    }

    /// Fails if any words run past the edge of the window.
    fn fits(&self, what: &str) {
        for w in &self.words {
            let shown = w.at.intersect(w.seen);
            if shown.is_positive() {
                let (left, right) = (w.seen.left().max(0.0) - 1.0, w.seen.right().min(self.size.x) + 1.0);
                assert!(w.at.right() <= right && w.at.left() >= left, "{what} at {:?}: {:?} is cut off ({:?})", self.size, w.text, w.at);
            }
        }
    }
}

fn ready() -> Config {
    Config { set_up: true, ..Default::default() }
}

const PAGES: [&str; 7] = ["Home", "Show", "DJ", "Jellyfin", "Phone", "Settings", "About"];

#[test]
fn every_page_opens_and_fits_the_window() {
    for size in SIZES {
        let mut w = Window::open(size, ready());
        for page in PAGES {
            w.go(page);
            assert!(w.words.len() > 10, "{page} is empty");
            w.fits(page);
        }
        w.go("Settings");
        for tab in ["Lights", "Connection", "DJ tags", "Second screen", "Lock"] {
            w.press(tab);
            w.fits(tab);
        }
        w.go("Show");
        for mode in ["Automatic", "Light shows", "Colour"] {
            w.press(mode);
            w.fits(mode);
        }
    }
}

#[test]
fn home_can_be_arranged() {
    let mut w = Window::open(SIZES[1], ready());
    let was = w.cfg().home;
    w.press("Customise");
    w.press_nth(">", 0);
    let moved = w.cfg().home;
    assert_eq!((moved[0], moved[1]), (was[1], was[0]), "> moves a part later");
    w.press_nth("<", 1);
    assert_eq!(w.cfg().home, was, "< moves it back");
    w.press_nth("Remove", 0);
    assert_eq!(w.cfg().home, was[1..], "Remove takes only that part away");
    w.press(was[0].label());
    assert!(w.cfg().home.contains(&was[0]), "it can be added again");
    w.press("Put back the usual page");
    assert_eq!(w.cfg().home, Part::usual());
    w.press("Done");
    assert!(w.says("Customise"));
}

#[test]
fn home_with_every_part_fits_any_window() {
    for size in SIZES {
        let mut w = Window::open(size, Config { home: Part::ALL.to_vec(), ..ready() });
        w.fits("Home with everything");
        assert!(w.places("Customise").len() == 1 && w.app.heights.len() > 3);
        // In a small window the tallest parts scroll by themselves.
        w.over = Some(w.places("Automatic effects")[0].center() + vec2(0.0, 12.0));
        w.press("Chase");
        assert_eq!((w.cfg().mode, w.cfg().effect), (Mode::Auto, Effect::Chase));
    }
}

#[test]
fn brightness_and_speed_sliders_move() {
    let mut w = Window::open(SIZES[1], ready());
    w.go("Show");
    w.press("Automatic");
    for (name, value) in [("Brightness", (|c: &Config| c.brightness) as fn(&Config) -> f32), ("Speed", |c| c.speed)] {
        let at = w.places(name)[0];
        // The slider starts a fixed way along from its name.
        for (x, low) in [(at.left() + 110.0, true), (at.left() + 280.0, false)] {
            w.click(pos2(x, at.center().y));
            let v = value(&w.cfg());
            assert!(if low { v < 0.25 } else { v > 0.75 }, "{name} is {v}");
        }
    }
}

#[test]
fn blackout_turns_off_and_on() {
    let mut w = Window::open(SIZES[0], ready());
    w.press("Blackout");
    assert!(w.app.shared.blackout.load(Ordering::Relaxed));
    w.press("Lights are off. Turn on");
    assert!(!w.app.shared.blackout.load(Ordering::Relaxed));
}

#[test]
fn effects_shows_and_colours_can_be_picked() {
    let mut w = Window::open(SIZES[1], ready());
    w.go("Show");
    w.press("Automatic");
    for e in Effect::ALL {
        w.press(e.label());
        assert_eq!(w.cfg().effect, e);
    }
    w.press("Light shows");
    w.press("Ocean");
    assert_eq!((w.cfg().mode, w.cfg().show.as_str()), (Mode::Show, "ocean"));
    w.press("Colour");
    assert_eq!(w.cfg().mode, Mode::Colour);
}

#[test]
fn a_show_of_your_own_is_made_changed_and_deleted() {
    let mut w = Window::open(SIZES[1], ready());
    w.go("Show");
    w.press("Light shows");
    w.press("Ocean");
    w.press("Make your own from Ocean");
    assert_eq!(w.cfg().own.len(), 1);
    w.press("Different for each light");
    assert!(w.cfg().own[0].each);
    w.press("Done");
    let (id, name) = (w.cfg().own[0].id.clone(), w.cfg().own[0].name.clone());
    assert_eq!(w.cfg().show, id, "the new show plays");
    w.press("Automatic");
    w.press("Light shows");
    w.press("Ocean");
    w.press(&name);
    assert_eq!(w.cfg().show, id, "it can be picked from the list");
    w.press("Change this show");
    w.press("Delete");
    assert_eq!(w.cfg().own.len(), 1, "it asks first");
    w.press("Yes, delete it");
    assert!(w.cfg().own.is_empty() && w.cfg().show != id);
}

#[test]
fn lights_are_added_tested_and_removed() {
    let mut w = Window::open(SIZES[1], ready());
    w.go("Settings");
    let n = w.cfg().lights.len();
    w.press("Add light");
    assert_eq!(w.cfg().lights.len(), n + 1);
    w.press_nth("Test", 0);
    assert!(lock(&w.app.shared.test).is_some());
    w.press_nth("Remove", 0);
    assert_eq!(w.cfg().lights.len(), n);
}

#[test]
fn moving_head_limits_are_shown_only_for_lights_with_pan_and_tilt() {
    let mut w = Window::open(SIZES[1], ready());
    w.go("Settings");
    assert!(!w.says("Pan limits"), "plain lights have no pan");
    lock(&w.app.shared.cfg).lights[0].channels = vec![Role::Pan, Role::Tilt, Role::Dimmer, Role::Red, Role::Green, Role::Blue];
    w.settle();
    assert!(w.says("Pan limits") && w.says("Tilt limits"));
}

#[test]
fn new_people_are_shown_the_guide_once() {
    let mut w = Window::open(SIZES[0], Config::default());
    w.fits("The guide");
    w.press("Skip");
    assert!(w.cfg().set_up && w.says("Customise"));
}

#[test]
fn a_phone_gets_a_code() {
    let mut w = Window::open(SIZES[1], ready());
    w.go("Phone");
    w.press("Let paired phones control the lights");
    assert!(w.cfg().phones.on);
    w.press("Pair a phone");
    let digits = lock(&w.app.shared.remote).code.clone().unwrap().digits;
    let shown: String = w.words.iter().flat_map(|w| w.text.chars()).filter(char::is_ascii_digit).collect();
    assert!(shown.contains(&digits), "the code isn't shown");
    w.fits("The pairing code");
}

#[test]
fn an_error_report_is_shown_before_it_is_sent() {
    let mut w = Window::open(SIZES[1], ready());
    w.go("About");
    for link in ["Contact us", "Privacy policy", "Terms", "Licence"] {
        assert!(w.says(link), "{link} is missing");
    }
    w.press("Report a problem");
    w.find("Send to Lifespan Software", 0);
    assert!(w.says("SongLight error report") && w.says("This is what will be sent"), "the report isn't shown");
    w.press("Cancel");
    assert!(w.app.report.is_none() && *lock(&w.app.shared.report) == songlight::report::Phase::Idle);
}

#[test]
fn dj_asks_for_music_and_controls_the_mix() {
    let mut w = Window::open(SIZES[1], ready());
    w.go("DJ");
    w.fits("DJ");
    // A mix that's playing can be paused, skipped and stopped.
    let mut cfg = ready();
    cfg.dj.folder = "Music".into();
    let mut w = Window::open(SIZES[1], cfg);
    {
        let mut d = lock(&w.app.shared.dj);
        (d.on, d.now) = (true, Some(0));
    }
    w.go("DJ");
    for (button, ask) in [("Pause", dj::Ask::Pause), ("Next song", dj::Ask::Skip), ("Stop", dj::Ask::Stop)] {
        w.press(button);
        assert!(lock(&w.app.shared.dj).asks.contains(&ask), "{button} does nothing");
    }
}

#[test]
fn the_song_is_shown_and_its_buttons_work() {
    use songlight::music::{Control, MusicState, Track};
    let mut w = Window::open(SIZES[1], ready());
    assert!(w.says("Nothing playing"));
    *lock(&w.app.shared.music) = MusicState { track: Some(Track { title: "A Test Song".into(), artist: "Somebody".into(), playing: true, player: "Player".into(), ..Default::default() }), ..Default::default() };
    w.settle();
    assert!(w.says("A Test Song") && w.says("Somebody") && !w.says("Nothing playing"));
    w.press("Pause");
    w.press("Next");
    assert_eq!(*lock(&w.app.shared.controls), [Control::PlayPause, Control::Next]);
}

#[test]
fn jellyfin_albums_are_opened_and_mixed() {
    use songlight::jellyfin::{library::Item, Kind};
    let mut cfg = ready();
    // Signed in, with a key no server would take.
    cfg.dj.jellyfin = serde_json::from_str(r#"{"address":"http://music.example","server":"Music","user":"someone","key":"none"}"#).unwrap();
    cfg.dj.from = dj::From::Jellyfin;
    let mut w = Window::open(SIZES[1], cfg);
    let item = |kind, name: &str| Item { kind, id: name.to_lowercase(), name: name.into(), artist: "A Band".into(), seconds: 200, fits: true, art: None };
    let arrive = |w: &mut Window, items| {
        lock(&w.app.shared.jellyfin).library.items = Arc::new(items);
        w.settle();
    };
    w.go("DJ");
    arrive(&mut w, vec![item(Kind::Album, "Blue"), item(Kind::Album, "Green")]);
    w.fits("The Jellyfin library");
    w.press("Blue");
    arrive(&mut w, vec![item(Kind::Song, "First Song"), item(Kind::Song, "Second Song")]);
    assert!(w.says("First Song"));
    w.press_nth("Mix this", 0);
    assert_eq!(w.cfg().dj.jellyfin.chosen.map(|c| c.name).as_deref(), Some("Blue, A Band"));
    w.press("Blue, A Band  x");
    assert!(w.cfg().dj.jellyfin.chosen.is_none());
}
