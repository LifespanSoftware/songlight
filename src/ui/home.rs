//! The Home page: only the parts the person wants, where they want them.
use super::*;
use songlight::model::Part;
use songlight::tiles::{self, Size, GAP};

/// Height of a part while the page is being arranged.
const CARD: f32 = 128.0;

/// Space above and below what is in a part.
const EDGE: f32 = 8.0;

/// Smaller writing and buttons, so more fits on the page.
fn compact(ui: &mut Ui) {
    let s = ui.style_mut();
    for (t, size) in [(TextStyle::Body, 14.0), (TextStyle::Button, 14.0)] {
        s.text_styles.insert(t, FontId::proportional(size));
    }
    s.spacing.item_spacing = vec2(6.0, 5.0);
    s.spacing.button_padding = vec2(10.0, 4.0);
    s.spacing.interact_size.y = 26.0;
}

impl App {
    pub fn home_page(&mut self, ui: &mut Ui, cfg: &mut Config, live: &Live, music: &MusicState, audio: &AudioState) {
        let tall = ui.available_height();
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            Frame::new().inner_margin(Margin::symmetric(if self.arranging { 24 } else { 16 }, 10)).show(ui, |ui| {
                let top = ui.cursor().top();
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Home").size(20.0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let text = if self.arranging { "Done" } else { "Customise" };
                        if ui.add(Button::new(text).min_size(vec2(90.0, 30.0))).on_hover_text("Choose what this page shows, and where").clicked() {
                            self.arranging = !self.arranging;
                        }
                    });
                });
                ui.add_space(2.0);
                if self.arranging {
                    arrange(ui, cfg);
                    return;
                }
                if cfg.home.is_empty() {
                    ui.label(RichText::new("This page is empty. Press Customise to add parts.").color(MUTED));
                }
                let left = tall - (ui.cursor().top() - top) - 20.0;
                self.tiles(ui, cfg, live, music, audio, left);
            });
        });
    }

    /// Draws every part. The lights take whatever height the others leave, so the page fills
    /// the window. When there is too much for it, the tallest parts scroll.
    fn tiles(&mut self, ui: &mut Ui, cfg: &mut Config, live: &Live, music: &MusicState, audio: &AudioState, tall: f32) {
        let parts = sized(cfg);
        let rows = tiles::rows(&parts, ui.available_width());
        // Heights come from the last time each was drawn.
        let mut heights: Vec<f32> = rows.iter().map(|r| r.iter().map(|t| self.heights.get(&parts[t.0].0).copied().unwrap_or(60.0)).fold(0.0, f32::max)).collect();
        let lights = rows.iter().position(|r| r.iter().any(|t| parts[t.0].0 == Part::Stage));
        if let Some(i) = lights {
            heights[i] = heights[i].max(120.0);
        }
        tiles::fit(&mut heights, tall, lights);
        ui.spacing_mut().item_spacing.y = 0.0;
        for (r, row) in rows.iter().enumerate() {
            if r > 0 {
                ui.add_space(GAP);
            }
            let (space, _) = ui.allocate_exact_size(vec2(ui.available_width(), heights[r]), Sense::hover());
            for &(i, x, w) in row {
                let part = parts[i].0;
                let rect = Rect::from_min_size(pos2(space.left() + x, space.top()), vec2(w, heights[r]));
                if part == Part::Stage {
                    let resp = ui.interact(rect, ui.scope_id().with("home stage"), Sense::click());
                    self.stage(ui, rect, &resp, cfg, live);
                    continue;
                }
                ui.painter().rect_filled(rect, 8.0, PANEL);
                let inside = UiBuilder::new().id_salt(part.label()).max_rect(rect.shrink2(vec2(12.0, EDGE))).layout(Layout::top_down(Align::Min));
                let mut ui = ui.new_child(inside);
                compact(&mut ui);
                let shown = ScrollArea::vertical().auto_shrink(false).show(&mut ui, |ui| self.part(ui, part, cfg, live, music, audio));
                let height = shown.content_size.y.ceil() + EDGE * 2.0;
                if self.heights.insert(part, height).is_none_or(|was| (was - height).abs() > 0.5) {
                    ui.ctx().request_repaint();
                }
            }
        }
    }

    fn part(&mut self, ui: &mut Ui, part: Part, cfg: &mut Config, live: &Live, music: &MusicState, audio: &AudioState) {
        match part {
            Part::Stage => {}
            Part::Music => {
                self.song(ui, cfg, music);
                self.dj_strip(ui, cfg, music.track.is_some());
            }
            Part::Brightness => slider(ui, "Brightness", &mut cfg.brightness),
            Part::Effects => {
                let title = RichText::new("Automatic effects").color(MUTED);
                if ui.available_width() > 460.0 {
                    ui.horizontal(|ui| {
                        ui.label(title);
                        ui.add_space(20.0);
                        slider(ui, "Brightness", &mut cfg.brightness);
                    });
                } else {
                    ui.label(title);
                    slider(ui, "Brightness", &mut cfg.brightness);
                }
                effect_choices(ui, cfg, live, audio);
            }
            Part::Shows => {
                ui.label(RichText::new("Light shows").color(MUTED));
                show_choices(ui, cfg);
            }
            Part::Colours => {
                ui.label(RichText::new("One colour").color(MUTED));
                let on = (cfg.mode == Mode::Colour).then(|| cfg.lights.first().map(|l| l.colour)).flatten();
                if let Some(c) = swatches(ui, on) {
                    cfg.mode = Mode::Colour;
                    cfg.lights.iter_mut().for_each(|l| l.colour = c);
                }
            }
            Part::Tags => {
                self.tag_panel(ui, cfg);
            }
            Part::Jellyfin => {
                ui.label(RichText::new("Jellyfin").color(MUTED));
                if cfg.dj.jellyfin.connected() {
                    self.jellyfin_remote(ui, cfg);
                } else if ui.button("Connect to Jellyfin").clicked() {
                    self.page = Page::Jellyfin;
                }
            }
            Part::Dj => {
                ui.label(RichText::new("DJ").color(MUTED));
                if cfg.dj.source().is_empty() {
                    if ui.button("Choose your music").clicked() {
                        self.page = Page::Dj;
                    }
                } else {
                    self.dj_controls(ui, cfg);
                }
            }
        }
    }
}

fn sized(cfg: &Config) -> Vec<(Part, Size)> {
    cfg.home.iter().map(|p| (*p, cfg.home_sizes.get(p).copied().unwrap_or_default())).collect()
}

/// The page as cards to drag about.
fn arrange(ui: &mut Ui, cfg: &mut Config) {
    ui.label(RichText::new("Drag a part to move it, and choose how wide it is. Your lights grow or shrink so the page fits the window.").color(MUTED));
    ui.add_space(10.0);
    let parts = sized(cfg);
    let (mut held, mut let_go, mut step, mut remove) = (None, false, None, None);
    let (mut rects, mut places) = (vec![], vec![]);
    for row in tiles::rows(&parts, ui.available_width()) {
        let (space, _) = ui.allocate_exact_size(vec2(ui.available_width(), CARD), Sense::hover());
        let mut middles = vec![];
        for (i, x, w) in row {
            let (part, size) = parts[i];
            let rect = Rect::from_min_size(pos2(space.left() + x, space.top()), vec2(w, CARD));
            let grab = ui.interact(rect, ui.scope_id().with(("home part", part.label())), Sense::drag()).on_hover_cursor(CursorIcon::Grab);
            // Pressing a button on the card picks the card up too, so wait until it really moves.
            if (grab.dragged() && ui.input(|i| i.pointer.is_decidedly_dragging())) || grab.drag_stopped() {
                (held, let_go) = (Some(i), grab.drag_stopped());
            }
            ui.painter().rect(rect, 8.0, PANEL, Stroke::new(1.0, if grab.hovered() { MUTED } else { LINE }), StrokeKind::Inside);
            let mut ui = ui.new_child(UiBuilder::new().id_salt(part.label()).max_rect(rect.shrink2(vec2(16.0, 12.0))).layout(Layout::top_down(Align::Min)));
            if held == Some(i) {
                ui.set_opacity(0.35);
            }
            // Not selectable, so dragging the words moves the card.
            ui.add(Label::new(part.label()).selectable(false));
            ui.horizontal(|ui| {
                for s in Size::ALL {
                    if choice(ui, s == size, s.label()).on_hover_text(s.hint()).clicked() {
                        cfg.home_sizes.insert(part, s);
                    }
                }
            });
            ui.horizontal(|ui| {
                let small = |t: &str| Button::new(t).min_size(vec2(34.0, 34.0));
                if ui.add_enabled(i > 0, small("<")).on_hover_text("Move earlier").clicked() {
                    step = Some((i, i - 1));
                }
                if ui.add_enabled(i + 1 < parts.len(), small(">")).on_hover_text("Move later").clicked() {
                    step = Some((i, i + 2));
                }
                if ui.add(small("Remove")).clicked() {
                    remove = Some(i);
                }
            });
            rects.push(rect);
            middles.push((i, rect.center().x));
        }
        places.push((space.bottom(), middles));
        ui.add_space(GAP - ui.spacing().item_spacing.y);
    }

    if let (Some(from), Some(at)) = (held, ui.ctx().pointer_latest_pos()) {
        let to = tiles::drop_place(&places, at.x, at.y);
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        if let_go {
            // A button pressed on the card counts, not the drop that comes with it.
            if step.is_none() && remove.is_none() {
                step = Some((from, to));
            }
        } else {
            // A line where it would go: after the last part of a row, or before any other.
            let row_end = places.iter().filter_map(|p| p.1.last()).any(|l| l.0 + 1 == to) && rects[to - 1].y_range().expand(GAP).contains(at.y);
            let (x, r) = if row_end || to == rects.len() { (rects[to - 1].right() + GAP / 2.0, rects[to - 1]) } else { (rects[to].left() - GAP / 2.0, rects[to]) };
            let top = ui.ctx().layer_painter(LayerId::new(Order::Tooltip, Id::unique("home drag")));
            top.vline(x, r.y_range(), Stroke::new(4.0, TEXT));
            let name = top.layout_no_wrap(parts[from].0.label().into(), FontId::proportional(15.0), ROOM);
            let size = name.size() + vec2(24.0, 16.0);
            let tag = Rect::from_min_size((at + vec2(14.0, 14.0)).min(ui.ctx().content_rect().max - size), size);
            top.rect_filled(tag, 8.0, TEXT);
            top.galley(tag.min + vec2(12.0, 8.0), name, ROOM);
            // Scroll when held near the top or bottom.
            let view = ui.clip_rect();
            let pull = (view.top() + 50.0 - at.y).max(0.0) - (at.y - view.bottom() + 50.0).max(0.0);
            if pull != 0.0 {
                ui.scroll_with_delta(vec2(0.0, pull * 0.25));
                ui.ctx().request_repaint();
            }
        }
    }
    if let Some((from, to)) = step {
        tiles::shift(&mut cfg.home, from, to);
    } else if let Some(i) = remove {
        cfg.home.remove(i);
    }

    let others: Vec<Part> = Part::ALL.into_iter().filter(|p| !cfg.home.contains(p) && p.inside().is_none_or(|q| !cfg.home.contains(&q))).collect();
    if !others.is_empty() {
        ui.add_space(8.0);
        ui.label(RichText::new("Add more").color(MUTED));
        ui.horizontal_wrapped(|ui| {
            for part in others {
                if ui.add(Button::new(part.label()).min_size(vec2(90.0, 38.0))).on_hover_text(part.about()).clicked() {
                    cfg.home.push(part);
                    Part::tidy(&mut cfg.home);
                }
            }
        });
    }
    ui.add_space(12.0);
    if ui.button("Put back the usual page").clicked() {
        (cfg.home, cfg.home_sizes) = (Part::usual(), Part::usual_sizes());
    }
}
