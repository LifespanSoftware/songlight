//! The Home page: only the parts the person wants, in their own order.
use super::*;
use songlight::model::Part;

impl App {
    pub fn home_page(&mut self, ui: &mut Ui, cfg: &mut Config, live: &Live, music: &MusicState, audio: &AudioState) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Home").size(22.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let text = if self.arranging { "Done" } else { "Customise" };
                if ui.add(Button::new(text).min_size(vec2(90.0, 34.0))).on_hover_text("Choose what this page shows").clicked() {
                    self.arranging = !self.arranging;
                }
            });
        });
        ui.add_space(10.0);
        if self.arranging {
            arrange(ui, &mut cfg.home);
            return;
        }
        if cfg.home.is_empty() {
            ui.label(RichText::new("This page is empty. Press Customise to add parts.").color(MUTED));
        }
        for part in cfg.home.clone() {
            if part == Part::Stage {
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 230.0), Sense::click());
                self.stage(ui, rect, &resp, cfg, live);
                ui.add_space(12.0);
                continue;
            }
            Frame::new().fill(PANEL).corner_radius(8.0).inner_margin(Margin::symmetric(18, 14)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.push_id(part.label(), |ui| match part {
                    Part::Stage => {}
                    Part::Music => self.song(ui, cfg, music),
                    Part::Brightness => slider(ui, "Brightness", &mut cfg.brightness),
                    Part::Effects => {
                        ui.label(RichText::new("Automatic effects").color(MUTED));
                        ui.add_space(4.0);
                        effect_choices(ui, cfg, live, audio);
                    }
                    Part::Shows => {
                        ui.label(RichText::new("Light shows").color(MUTED));
                        ui.add_space(4.0);
                        show_choices(ui, cfg);
                    }
                    Part::Colours => {
                        ui.label(RichText::new("One colour").color(MUTED));
                        ui.add_space(4.0);
                        let on = (cfg.mode == Mode::Colour).then(|| cfg.lights.first().map(|l| l.colour)).flatten();
                        if let Some(c) = swatches(ui, on) {
                            cfg.mode = Mode::Colour;
                            cfg.lights.iter_mut().for_each(|l| l.colour = c);
                        }
                    }
                    Part::Tags => {
                        ui.label(RichText::new("DJ tags").color(MUTED));
                        ui.add_space(4.0);
                        self.tag_buttons(ui, cfg);
                    }
                    Part::Dj => {
                        ui.label(RichText::new("DJ").color(MUTED));
                        ui.add_space(4.0);
                        if cfg.dj.source().is_empty() {
                            if ui.button("Choose your music").clicked() {
                                self.page = Page::Dj;
                            }
                        } else {
                            self.dj_controls(ui, cfg);
                        }
                    }
                });
            });
            ui.add_space(12.0);
        }
    }
}

fn arrange(ui: &mut Ui, home: &mut Vec<Part>) {
    ui.label(RichText::new("These show on Home, from top to bottom.").color(MUTED));
    ui.add_space(8.0);
    let (mut swap, mut remove) = (None, None);
    let row = |ui: &mut Ui, part: Part, add: &mut dyn FnMut(&mut Ui)| {
        Frame::new().fill(PANEL).corner_radius(8.0).inner_margin(Margin::symmetric(16, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(part.label());
                ui.label(RichText::new(part.about()).color(MUTED));
                ui.with_layout(Layout::right_to_left(Align::Center), add);
            });
        });
        ui.add_space(6.0);
    };
    for (i, part) in home.iter().enumerate() {
        row(ui, *part, &mut |ui| {
            if ui.button("Remove").clicked() {
                remove = Some(i);
            }
            if ui.add_enabled(i + 1 < home.len(), Button::new("Down")).clicked() {
                swap = Some((i, i + 1));
            }
            if ui.add_enabled(i > 0, Button::new("Up")).clicked() {
                swap = Some((i - 1, i));
            }
        });
    }
    let others: Vec<Part> = Part::ALL.into_iter().filter(|p| !home.contains(p)).collect();
    if let Some((a, b)) = swap {
        home.swap(a, b);
    }
    if let Some(i) = remove {
        home.remove(i);
    }
    if !others.is_empty() {
        ui.add_space(12.0);
        ui.label(RichText::new("More parts").color(MUTED));
        ui.add_space(6.0);
        for part in others {
            row(ui, part, &mut |ui| {
                if ui.button("Add").clicked() {
                    home.push(part);
                }
            });
        }
    }
    ui.add_space(8.0);
    if ui.button("Put back the usual parts").clicked() {
        *home = Part::usual();
    }
}
