//! Choosing a light show, and making your own.
use super::*;
use songlight::own::{Move, Own, LONGEST_NAME, MOST_COLOURS, MOST_SHOWS};

#[derive(Default)]
pub struct Maker {
    /// The show being changed.
    pub open: Option<String>,
    /// Which of its colours is being picked.
    colour: usize,
    /// Delete has been pressed once.
    sure: bool,
}

impl App {
    /// Whether clicking a light in the picture chooses it.
    pub(super) fn picking(&self, cfg: &Config) -> bool {
        cfg.mode == Mode::Colour || cfg.mode == Mode::Show && cfg.own.iter().any(|o| o.each && self.maker.open.as_ref() == Some(&o.id))
    }

    pub(super) fn show_controls(&mut self, ui: &mut Ui, cfg: &mut Config) {
        let editing = cfg.own.iter().position(|o| self.maker.open.as_ref() == Some(&o.id) && o.id == cfg.show);
        ui.horizontal(|ui| {
            slider(ui, "Speed", cfg.pace_mut());
            if cfg.now_showing().follows_beat() {
                ui.add_space(20.0);
                slider(ui, "Beat strength", &mut cfg.beat_strength);
            }
        });
        ui.add_space(10.0);
        if let Some(i) = editing {
            self.edit_show(ui, cfg, i);
            return;
        }
        self.maker = Maker::default();
        let (name, hint, beat) = {
            let s = cfg.now_showing();
            (s.name.to_string(), s.hint.to_string(), s.follows_beat())
        };
        ui.horizontal_wrapped(|ui| {
            let mine = cfg.own.iter().any(|o| o.id == cfg.show);
            if mine && ui.button("Change this show").clicked() {
                self.maker.open = Some(cfg.show.clone());
            }
            let room = cfg.own.len() < MOST_SHOWS;
            let make = ui.add_enabled(room, Button::new(format!("Make your own from {name}")));
            if make.on_hover_text("Copies this show, so you can change its movement and colours").clicked() {
                let own = Own::copy(&cfg.now_showing(), cfg.pace(), &cfg.own);
                cfg.show = own.id.clone();
                self.maker.open = Some(own.id.clone());
                self.selected = None;
                cfg.own.push(own);
            }
        });
        ui.add_space(4.0);
        ui.label(RichText::new(format!("{hint}{}", if beat { ". Keeps a steady pace when there's no music" } else { "" })).color(MUTED));
        ui.add_space(10.0);
        show_choices(ui, cfg);
    }

    fn edit_show(&mut self, ui: &mut Ui, cfg: &mut Config, i: usize) {
        let names: Vec<String> = cfg.lights.iter().map(|l| l.name.clone()).collect();
        let own = &mut cfg.own[i];
        let mut gone = false;
        ui.horizontal(|ui| {
            heading(ui, "Name");
            ui.add(TextEdit::singleline(&mut own.name).background_color(CONTROL).hint_text("My show").char_limit(LONGEST_NAME).desired_width(220.0).margin(Margin::symmetric(8, 8)));
            if ui.button("Done").clicked() {
                self.maker.open = None;
            }
            if ui.button(if self.maker.sure { "Yes, delete it" } else { "Delete" }).clicked() {
                gone = self.maker.sure;
                self.maker.sure = true;
            }
            if self.maker.sure && ui.button("Keep it").clicked() {
                self.maker.sure = false;
            }
        });
        ui.add_space(8.0);
        for (title, beat) in [("On the beat", true), ("Gentle", false)] {
            ui.horizontal_top(|ui| {
                heading(ui, title);
                ui.horizontal_wrapped(|ui| {
                    for m in Move::ALL.into_iter().filter(|m| m.on_the_beat() == beat) {
                        if choice(ui, own.moves.contains(&m), m.label()).on_hover_text(m.hint()).clicked() {
                            own.press(m);
                        }
                    }
                });
            });
            ui.add_space(4.0);
        }
        let about = match own.moves[..] {
            [m] if m.on_the_beat() => format!("{}. Pick more on the beat to take turns", m.hint()),
            [m] => m.hint().to_string(),
            _ => "These take turns, eight bars each".to_string(),
        };
        indented(ui, |ui| ui.label(RichText::new(about).color(MUTED)));
        ui.add_space(10.0);

        ui.horizontal_top(|ui| {
            heading(ui, "Colours");
            if choice(ui, !own.each, "Shared by every light").clicked() {
                own.each = false;
                self.maker.colour = 0;
            }
            let any = !names.is_empty();
            if ui.add_enabled_ui(any, |ui| choice(ui, own.each, "Different for each light")).inner.clicked() && any {
                own.split_up(names.len());
                self.maker.colour = 0;
            }
        });
        ui.add_space(4.0);
        let light = self.selected.unwrap_or(0);
        let each = own.each && !names.is_empty();
        if each {
            // Lights added since the show was made.
            own.split_up(names.len());
            ui.horizontal_top(|ui| {
                heading(ui, "Light");
                ui.horizontal_wrapped(|ui| {
                    for (n, name) in names.iter().enumerate() {
                        let r = choice(ui, light == n, name);
                        stripe(ui, r.rect, &own.lights[n]);
                        if r.clicked() {
                            self.selected = Some(n);
                            self.maker.colour = 0;
                        }
                    }
                });
            });
            ui.add_space(4.0);
        }
        let mut copy = false;
        let still = own.moves == [Move::Still];
        let list = if each { &mut own.lights[light] } else { &mut own.colours };
        self.maker.colour = self.maker.colour.min(list.len() - 1);
        indented(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (n, c) in list.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(vec2(44.0, 34.0), Sense::click());
                    ui.painter().rect_filled(r, 6.0, Color32::from_rgb(c[0], c[1], c[2]));
                    if n == self.maker.colour || resp.has_focus() {
                        ui.painter().rect_stroke(r.expand(2.0), 8.0, Stroke::new(2.0, TEXT), StrokeKind::Outside);
                    }
                    resp.widget_info(|| WidgetInfo::selected(egui::Role::RadioButton, true, n == self.maker.colour, format!("Colour {}", n + 1)));
                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        self.maker.colour = n;
                    }
                }
                ui.add_space(4.0);
                if ui.add_enabled(list.len() < MOST_COLOURS, Button::new("Add a colour")).clicked() {
                    let new = SWATCHES.iter().map(|(_, c)| *c).find(|c| !list.contains(c)).unwrap_or([255; 3]);
                    list.push(new);
                    self.maker.colour = list.len() - 1;
                }
                if list.len() > 1 && ui.button("Remove this one").clicked() {
                    list.remove(self.maker.colour);
                    self.maker.colour = self.maker.colour.min(list.len() - 1);
                }
                if each && names.len() > 1 && ui.button("Copy to every light").clicked() {
                    copy = true;
                }
            });
            ui.add_space(8.0);
            let c = &mut list[self.maker.colour];
            if let Some(new) = swatches(ui, Some(*c)) {
                *c = new;
            }
            ui.add_space(8.0);
            colour_pad(ui, c);
            if each && !still {
                ui.add_space(6.0);
                ui.label(RichText::new("With more than one colour, a light goes through them in order.").color(MUTED));
            }
        });
        if copy {
            let same = own.lights[light].clone();
            own.lights.iter_mut().for_each(|l| l.clone_from(&same));
        }
        if gone {
            cfg.own.remove(i);
            cfg.show = shows::SHOWS[0].id.into();
            self.maker = Maker::default();
        }
    }
}

/// How wide the names beside each row are.
const SIDE: f32 = 92.0;

fn heading(ui: &mut Ui, text: &str) {
    ui.allocate_ui_with_layout(vec2(SIDE, button_height(ui)), Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_width(SIDE);
        ui.label(RichText::new(text).color(MUTED));
    });
}

/// Lines things up with what's beside a heading.
fn indented<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) {
    ui.horizontal_top(|ui| {
        ui.add_space(SIDE + ui.spacing().item_spacing.x);
        ui.vertical(add);
    });
}

/// Colours along the bottom of a button.
fn stripe(ui: &Ui, button: Rect, colours: &[Rgb]) {
    let bar = Rect::from_min_max(pos2(button.left() + 8.0, button.bottom() - 5.0), pos2(button.right() - 8.0, button.bottom() - 2.0));
    let w = bar.width() / colours.len() as f32;
    for (i, c) in colours.iter().enumerate() {
        let at = Rect::from_min_size(pos2(bar.left() + w * i as f32, bar.top()), vec2(w, bar.height()));
        ui.painter().rect_filled(at, 0.0, Color32::from_rgb(c[0], c[1], c[2]));
    }
}

/// Every show, each with its colours along the bottom. People's own come first.
pub fn show_choices(ui: &mut Ui, cfg: &mut Config) {
    let mut picked = None;
    let on = |id: &str| cfg.mode == Mode::Show && cfg.show == id;
    let mut row = |ui: &mut Ui, title: &str, add: &mut dyn FnMut(&mut Ui, &mut Option<String>)| {
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2(72.0, button_height(ui)), Layout::left_to_right(Align::Center), |ui| {
                ui.set_min_width(72.0);
                ui.label(RichText::new(title).color(MUTED));
            });
            ui.horizontal_wrapped(|ui| add(ui, &mut picked));
        });
        ui.add_space(4.0);
    };
    if !cfg.own.is_empty() {
        row(ui, shows::Group::Yours.label(), &mut |ui, picked| {
            for o in &cfg.own {
                let s = o.show();
                let r = choice(ui, on(s.id), s.name).on_hover_text(s.hint);
                stripe(ui, r.rect, &o.all_colours(cfg.lights.len()));
                if r.clicked() {
                    *picked = Some(o.id.clone());
                }
            }
        });
    }
    for g in shows::Group::ALL {
        row(ui, g.label(), &mut |ui, picked| {
            for s in shows::SHOWS.iter().filter(|s| s.group == g) {
                let r = choice(ui, on(s.id), s.name).on_hover_text(s.hint);
                stripe(ui, r.rect, s.colours);
                if r.clicked() {
                    *picked = Some(s.id.into());
                }
            }
        });
    }
    if let Some(id) = picked {
        (cfg.mode, cfg.show) = (Mode::Show, id);
    }
}
