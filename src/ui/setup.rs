//! Guided setup: three plain questions, shown the first time the app opens and
//! whenever someone asks for it.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd)]
enum Step {
    Connect,
    Lights,
    Check,
}

pub struct Setup {
    step: Step,
    count: usize,
    channels: Vec<Role>,
    /// The lights before anything was changed, kept if the answers stay the same.
    before: (usize, Vec<Role>),
    /// Someone pressed No on the last step.
    stuck: bool,
}

impl Setup {
    pub fn new(cfg: &Config) -> Self {
        let channels = cfg.lights.first().map_or(PRESETS[5].1.to_vec(), |l| l.channels.clone());
        let count = cfg.lights.len();
        Setup { step: Step::Connect, count: count.max(1), channels: channels.clone(), before: (count, channels), stuck: false }
    }
}

/// A large button with a title and a line about it.
fn card(ui: &mut Ui, on: bool, title: &str, about: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width().min(620.0), 64.0), Sense::click());
    let fill = if on || !resp.hovered() { CONTROL } else { HOVER };
    let edge = if on || resp.has_focus() { Stroke::new(2.0, TEXT) } else { Stroke::NONE };
    ui.painter().rect(r, 8.0, fill, edge, StrokeKind::Inside);
    ui.painter().text(r.left_top() + vec2(18.0, 12.0), Align2::LEFT_TOP, title, FontId::proportional(17.0), TEXT);
    ui.painter().text(r.left_top() + vec2(18.0, 36.0), Align2::LEFT_TOP, about, FontId::proportional(14.0), MUTED);
    resp.widget_info(|| WidgetInfo::selected(egui::Role::RadioButton, true, on, title));
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn main_button(ui: &mut Ui, text: &str) -> bool {
    ui.add(Button::new(RichText::new(text).color(ROOM)).fill(TEXT).min_size(vec2(130.0, 38.0))).clicked()
}

fn note(ui: &mut Ui, text: impl Into<String>) {
    ui.label(RichText::new(text).color(MUTED));
}

impl App {
    /// Draws the guide. Gives it back until the person finishes or leaves.
    pub fn setup_page(&mut self, ui: &mut Ui, mut s: Setup, cfg: &mut Config, live: &Live, music: &MusicState) -> Option<Setup> {
        let mut leave = ui.input(|i| i.key_pressed(Key::Escape));
        let number = s.step as usize + 1;
        ui.horizontal(|ui| {
            note(ui, format!("Set up your lights: step {number} of 3"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(if cfg.set_up { "Close" } else { "Skip" }).on_hover_text("You can come back to this from Lights").clicked() {
                    leave = true;
                }
            });
        });
        // Leaving keeps whatever was already chosen.
        if leave {
            cfg.set_up = true;
            return None;
        }
        ui.add_space(10.0);
        let done = match s.step {
            Step::Connect => self.setup_connect(ui, &mut s, cfg),
            Step::Lights => self.setup_lights(ui, &mut s, cfg),
            Step::Check => self.setup_check(ui, &mut s, cfg, live),
        };
        if !done {
            return Some(s);
        }
        if !cfg.set_up && music.track.is_none() {
            // Something to look at straight away.
            cfg.mode = Mode::Show;
        }
        cfg.set_up = true;
        self.page = Page::Home;
        None
    }

    fn setup_connect(&mut self, ui: &mut Ui, s: &mut Setup, cfg: &mut Config) -> bool {
        heading(ui, "How are your lights connected?", "Not sure? Follow the cable from the lights back to the PC.");
        let out = &mut cfg.output;
        let usb = matches!(out.kind, OutputKind::OpenDmx | OutputKind::DmxPro);
        let net = matches!(out.kind, OutputKind::ArtNet | OutputKind::Sacn);
        if card(ui, usb, "USB adapter", "A cable or small box plugged into this PC, with a round DMX plug for the lights") && !usb {
            out.kind = OutputKind::OpenDmx;
        }
        if card(ui, net, "Network box", "A box on your router or Wi-Fi that sends DMX to the lights") && !net {
            out.kind = OutputKind::ArtNet;
        }
        if card(ui, out.kind == OutputKind::Preview, "Nothing yet", "Try SongLight with lights on the screen, and connect real ones later") {
            out.kind = OutputKind::Preview;
        }
        ui.add_space(14.0);
        if usb {
            // With one adapter there is nothing to ask.
            {
                let mut d = lock(&self.shared.devices);
                let only = match d.ports.iter().filter(|p| p.likely).collect::<Vec<_>>()[..] {
                    [p] if out.port.is_empty() && d.checking().is_none() => Some(p.id.clone()),
                    _ => None,
                };
                if let Some(id) = only {
                    d.choose(&id);
                }
            }
            device_list(ui, &self.shared, out, true, false);
        } else if net {
            device_list(ui, &self.shared, out, false, true);
            ui.add_space(12.0);
            box_address(ui, out);
        }
        ui.add_space(18.0);
        let ready = !usb || !out.port.is_empty();
        ui.add_enabled_ui(ready, |ui| {
            ui.horizontal(|ui| {
                if main_button(ui, "Next") {
                    s.step = Step::Lights;
                }
            });
        });
        false
    }

    fn setup_lights(&mut self, ui: &mut Ui, s: &mut Setup, cfg: &mut Config) -> bool {
        heading(ui, "What lights do you have?", "If your lights aren't all the same, start with one kind and add the rest in Settings, under Lights.");
        let most = 512 / s.channels.len().max(1);
        ui.horizontal(|ui| {
            ui.label("How many lights?");
            ui.add_space(8.0);
            if ui.add_enabled(s.count > 1, Button::new("-").min_size(vec2(38.0, 34.0))).on_hover_text("One fewer").clicked() {
                s.count -= 1;
            }
            ui.add(DragValue::new(&mut s.count).range(1..=most).speed(0.05));
            if ui.add_enabled(s.count < most, Button::new("+").min_size(vec2(38.0, 34.0))).on_hover_text("One more").clicked() {
                s.count += 1;
            }
        });
        ui.add_space(14.0);
        ui.label("What do they use?");
        note(ui, "The light's manual or display says how many channels, for example 7CH. If two fit, pick either: the next step checks it.");
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            for (name, ch) in PRESETS {
                if choice(ui, s.channels == *ch, name).clicked() {
                    s.channels = ch.to_vec();
                }
            }
            if preset_name(&s.channels).is_none() {
                choice(ui, true, "Your own layout");
            }
        });
        s.count = s.count.min(512 / s.channels.len().max(1)).max(1);
        ui.add_space(16.0);

        let same = s.before == (s.count, s.channels.clone());
        let lights = if same { cfg.lights.clone() } else { Config::row_of_lights(s.count, &s.channels) };
        ui.label("Set each light to its number");
        note(ui, "Use the buttons and display on the back of the light. It may show the number as A001 or d001.");
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            for l in lights.iter().take(24) {
                Frame::new().fill(PANEL).corner_radius(8.0).inner_margin(Margin::symmetric(14, 8)).show(ui, |ui| {
                    ui.vertical(|ui| {
                        note(ui, &l.name);
                        ui.label(RichText::new(format!("{:03}", l.address)).size(22.0));
                    });
                });
            }
        });
        if lights.len() > 24 {
            note(ui, "Settings, under Lights, lists the rest.");
        }
        if !same && cfg.set_up && !cfg.lights.is_empty() {
            ui.add_space(8.0);
            ui.label(RichText::new("Next replaces the lights you have now, with their names and colours.").color(WARN));
        }
        ui.add_space(18.0);
        let mut done = false;
        ui.horizontal(|ui| {
            let last = cfg.output.kind == OutputKind::Preview;
            if main_button(ui, if last { "Finish" } else { "Next" }) {
                cfg.lights = lights;
                s.before = (s.count, s.channels.clone());
                s.step = Step::Check;
                s.stuck = false;
                done = last;
            }
            if ui.button("Back").clicked() {
                s.step = Step::Connect;
            }
        });
        done
    }

    fn setup_check(&mut self, ui: &mut Ui, s: &mut Setup, cfg: &mut Config, live: &Live) -> bool {
        heading(ui, "Do your lights work?", "Press each one. That light should turn white for a moment, and the others go dark.");
        ui.horizontal_wrapped(|ui| {
            for (i, l) in cfg.lights.iter().enumerate() {
                if ui.button(format!("Test {}", l.name)).clicked() {
                    *lock(&self.shared.test) = Some((i, Instant::now()));
                }
            }
        });
        ui.add_space(8.0);
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 170.0), Sense::hover());
        self.stage(ui, rect, &resp, cfg, live);
        ui.add_space(8.0);
        if let dmx::Status::Problem(p) = &live.output {
            ui.label(RichText::new(p).color(WARN));
            ui.add_space(8.0);
        }
        if s.stuck {
            Frame::new().fill(PANEL).corner_radius(8.0).inner_margin(Margin::symmetric(16, 12)).show(ui, |ui| {
                ui.label("Try these, testing again after each one:");
                let other = match cfg.output.kind {
                    OutputKind::OpenDmx => Some((OutputKind::DmxPro, "The adapter may be the other kind (DMX USB Pro).")),
                    OutputKind::DmxPro => Some((OutputKind::OpenDmx, "The adapter may be the other kind (Open DMX).")),
                    OutputKind::ArtNet => Some((OutputKind::Sacn, "The box may use sACN and not Art-Net.")),
                    OutputKind::Sacn => Some((OutputKind::ArtNet, "The box may use Art-Net and not sACN.")),
                    OutputKind::Preview => None,
                };
                if let Some((kind, why)) = other {
                    ui.horizontal(|ui| {
                        ui.label(format!("1. {why}"));
                        if ui.button("Switch to it").clicked() {
                            cfg.output.kind = kind;
                            cfg.output.universe = cfg.output.universe.max(1);
                        }
                    });
                }
                ui.label("2. Check each light shows its number and is in DMX mode, not sound or automatic mode.");
                ui.label("3. Wrong colour, or a different light? Go back and pick another channel layout.");
                ui.label("4. Check the DMX cable runs from the adapter to the first light's IN socket.");
            });
            ui.add_space(12.0);
        }
        let mut done = false;
        ui.horizontal(|ui| {
            if main_button(ui, "Yes, finish") {
                done = true;
            }
            if !s.stuck && ui.button("No, help me").clicked() {
                s.stuck = true;
            }
            if ui.button("Back").clicked() {
                s.step = Step::Lights;
            }
        });
        done
    }
}
