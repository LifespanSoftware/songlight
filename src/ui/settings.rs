//! Lights, Connection and DJ tags, which can be locked against accidental changes.
use super::*;
use songlight::guard::{ask_hello, valid_pin, Answer, Door, Hello, Lock};
use std::sync::Mutex;

#[derive(PartialEq, Clone, Copy)]
pub enum Tab {
    Lights,
    Connection,
    Tags,
    Screen,
    Lock,
}

/// What the lock needs while the app is open. Nothing here is saved.
#[derive(Default)]
pub struct Gate {
    door: Door,
    pin: String,
    again: String,
    note: String,
    hello: Arc<Mutex<Hello>>,
}

impl App {
    pub fn settings_page(&mut self, ui: &mut Ui, cfg: &mut Config, live: &Live, music: &MusicState) {
        let now = Instant::now();
        self.hear_hello(cfg, now);
        if !self.gate.door.is_open(&cfg.lock, now) {
            self.locked(ui, cfg, now);
            return;
        }
        if cfg.lock != Lock::Off {
            self.gate.door.keep_open(now);
        }
        ui.horizontal(|ui| {
            for (t, name) in [(Tab::Lights, "Lights"), (Tab::Connection, "Connection"), (Tab::Tags, "DJ tags"), (Tab::Screen, "Second screen"), (Tab::Lock, "Lock")] {
                if choice(ui, self.tab == t, name).clicked() {
                    self.tab = t;
                    self.gate.note.clear();
                }
            }
            if cfg.lock != Lock::Off {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(Button::new("Lock now").min_size(vec2(90.0, 34.0))).clicked() {
                        self.gate.door.close();
                        self.gate.note.clear();
                    }
                });
            }
        });
        ui.add_space(16.0);
        match self.tab {
            Tab::Lights => self.lights_page(ui, cfg),
            Tab::Connection => self.connection_page(ui, cfg, live, music),
            Tab::Tags => self.tags_page(ui, cfg),
            Tab::Screen => self.screen_page(ui, cfg),
            Tab::Lock => self.lock_page(ui, cfg),
        }
    }

    /// Acts on Windows Hello's answer, if one has come.
    fn hear_hello(&mut self, cfg: &mut Config, now: Instant) {
        let g = &mut self.gate;
        let mut h = lock(&g.hello);
        let Hello::Done(answer) = h.clone() else { return };
        *h = Hello::Idle;
        let opening = cfg.lock == Lock::Hello && !g.door.is_open(&cfg.lock, now);
        g.note = match answer {
            Answer::Yes => {
                cfg.lock = Lock::Hello;
                g.door.keep_open(now);
                String::new()
            }
            Answer::Missing if opening => {
                // Never shut someone out because Windows changed.
                cfg.lock = Lock::Off;
                "Windows Hello isn't set up on this PC any more, so the lock is off".into()
            }
            Answer::Missing => "Windows Hello isn't set up on this PC. Add it in Windows Settings, under Accounts, Sign-in options".into(),
            Answer::No(why) => why,
        };
        if cfg.lock == Lock::Off && opening {
            self.tab = Tab::Lock;
        }
    }

    fn locked(&mut self, ui: &mut Ui, cfg: &Config, now: Instant) {
        heading(ui, "Settings are locked", "This keeps your lights and connection from being changed by accident. Everything else still works.");
        let g = &mut self.gate;
        if cfg.lock == Lock::Hello {
            let asking = *lock(&g.hello) == Hello::Asking;
            if ui.add_enabled(!asking, main_button("Unlock with Windows Hello")).clicked() {
                g.note.clear();
                ask_hello(&g.hello, "Unlock SongLight's settings");
            }
        } else {
            let wait = g.door.waiting(now);
            let mut go = false;
            ui.add_enabled_ui(wait == 0, |ui| {
                ui.horizontal(|ui| {
                    let r = pin_box(ui, &mut g.pin, "PIN");
                    go = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    if ui.memory(|m| m.focused().is_none()) {
                        r.request_focus();
                    }
                    go |= ui.add_enabled(valid_pin(&g.pin), main_button("Unlock")).clicked();
                });
            });
            if go && !g.pin.is_empty() {
                let right = g.door.try_pin(&cfg.lock, &g.pin, now);
                g.pin.clear();
                g.note = if right { String::new() } else { "That isn't the PIN".into() };
            }
            if wait > 0 {
                g.note = format!("Too many tries. Wait {wait} seconds");
            } else if g.note.starts_with("Too many") {
                g.note.clear();
            }
        }
        ui.add_space(8.0);
        if !g.note.is_empty() {
            ui.label(RichText::new(&g.note).color(WARN));
            ui.add_space(8.0);
        }
        if matches!(cfg.lock, Lock::Pin { .. }) {
            CollapsingHeader::new("Forgotten the PIN?").show(ui, |ui| {
                ui.label(RichText::new("Close SongLight, press Windows and R together, type %APPDATA%\\SongLight and press Enter. Delete settings.json. SongLight then starts afresh, so your lights need setting up again.").color(MUTED));
            });
        }
    }

    fn lock_page(&mut self, ui: &mut Ui, cfg: &mut Config) {
        heading(ui, "Lock", "Asks for a PIN or Windows Hello before anyone can open Settings, so your lights and connection aren't changed by accident. It locks again five minutes after you leave, and when SongLight closes.");
        let g = &mut self.gate;
        let is = match cfg.lock {
            Lock::Off => "The lock is off.",
            Lock::Pin { .. } => "Locked with a PIN.",
            Lock::Hello => "Locked with Windows Hello.",
        };
        ui.horizontal(|ui| {
            ui.label(is);
            if cfg.lock != Lock::Off && ui.button("Turn off").clicked() {
                cfg.lock = Lock::Off;
                g.note.clear();
            }
        });
        ui.add_space(18.0);
        ui.label(RichText::new(if matches!(cfg.lock, Lock::Pin { .. }) { "Change the PIN" } else { "Use a PIN" }).size(18.0));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            pin_box(ui, &mut g.pin, "4 to 8 numbers");
            pin_box(ui, &mut g.again, "Same again");
            let ok = valid_pin(&g.pin) && g.pin == g.again;
            if ui.add_enabled(ok, Button::new("Save PIN").min_size(vec2(90.0, 34.0))).clicked() {
                cfg.lock = Lock::pin(&g.pin);
                g.door.keep_open(Instant::now());
                (g.pin, g.again, g.note) = Default::default();
            }
        });
        if valid_pin(&g.pin) && g.again.len() >= g.pin.len() && g.again != g.pin {
            ui.label(RichText::new("The two PINs are different").color(WARN));
        }
        if cfg.lock != Lock::Hello {
            ui.add_space(18.0);
            ui.label(RichText::new("Use Windows Hello").size(18.0));
            ui.label(RichText::new("Your face, fingerprint or Windows PIN, as when you sign in to this PC.").color(MUTED));
            ui.add_space(6.0);
            let asking = *lock(&g.hello) == Hello::Asking;
            if ui.add_enabled(!asking, Button::new("Turn on Windows Hello").min_size(vec2(0.0, 34.0))).clicked() {
                g.note.clear();
                ask_hello(&g.hello, "Lock SongLight's settings with Windows Hello");
            }
        }
        if !g.note.is_empty() {
            ui.add_space(8.0);
            ui.label(RichText::new(&g.note).color(WARN));
        }
    }
}

fn main_button(text: &str) -> Button<'_> {
    Button::new(RichText::new(text).color(ROOM)).fill(TEXT).min_size(vec2(110.0, 34.0))
}

fn pin_box(ui: &mut Ui, text: &mut String, hint: &str) -> Response {
    let r = ui.add(TextEdit::singleline(text).password(true).background_color(CONTROL).hint_text(hint).desired_width(130.0).margin(Margin::symmetric(8, 8)));
    text.retain(|c| c.is_ascii_digit());
    text.truncate(8);
    r
}
