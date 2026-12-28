//! The second screen's window, and its part of Settings.
use super::*;
use songlight::screen::{self, Slot};

/// The newest frame, kept on the graphics card for both windows.
pub type Picture = Arc<std::sync::Mutex<Option<(u64, TextureHandle)>>>;

fn window() -> ViewportId {
    ViewportId::from_hash_of("second screen")
}

/// Lets each new frame be drawn as soon as it is ready.
pub fn listen(ctx: &Context, shared: &Shared) {
    let ctx = ctx.clone();
    lock(&shared.screen).wake = Some(Arc::new(move || ctx.request_repaint_of(window())));
}

fn newest(ctx: &Context, shared: &Shared, kept: &Picture) -> Option<TextureHandle> {
    let (count, frame) = {
        let s = lock(&shared.screen);
        (s.count, s.frame.clone())
    };
    let mut kept = lock(kept);
    let Some(f) = frame else {
        *kept = None;
        return None;
    };
    if kept.as_ref().is_none_or(|k| k.0 != count) {
        let image = ColorImage::from_rgba_premultiplied(f.size, &f.dots);
        match kept.as_mut() {
            Some(k) => {
                k.0 = count;
                k.1.set(image, TextureOptions::LINEAR);
            }
            None => *kept = Some((count, ctx.load_texture("second screen", image, TextureOptions::LINEAR))),
        }
    }
    kept.as_ref().map(|k| k.1.clone())
}

/// Draws the picture in the middle, keeping its shape.
fn draw(ui: &Ui, area: Rect, t: &TextureHandle, fill: bool) {
    let size = t.resolution_vec2();
    let (x, y) = (area.width() / size.x, area.height() / size.y);
    let at = Rect::from_center_size(area.center(), size * if fill { x.max(y) } else { x.min(y) });
    ui.painter().with_clip_rect(area).image(t.id(), at, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
}

impl App {
    /// Keeps the second window open while it is wanted.
    pub fn second_screen(&mut self, ctx: &Context, cfg: &mut Config) {
        let monitors = {
            let mut s = lock(&self.shared.screen);
            for (slot, name) in s.added.drain(..) {
                match slot {
                    None => cfg.screen.back = name,
                    Some(id) => drop(cfg.dj.tag.pictures.insert(id, name)),
                }
            }
            s.monitors.clone()
        };
        if !cfg.screen.on {
            return;
        }
        let mut b = ViewportBuilder::default().with_title("SongLight second screen").with_active(false);
        if let Some(id) = &cfg.screen.place {
            // Opens by itself once the screen is plugged in.
            let Some(m) = monitors.iter().find(|m| m.id == *id) else { return };
            b = b.with_monitor(m.index);
        } else {
            b = b.with_inner_size([960.0, 540.0]);
        }
        let (shared, kept) = (self.shared.clone(), self.picture.clone());
        let (fill, whole) = (cfg.screen.fill, cfg.screen.place.is_some());
        ctx.show_viewport_deferred(window(), b, move |ui, _| {
            let ctx = ui.ctx().clone();
            let area = ctx.content_rect();
            ui.painter().rect_filled(area, 0.0, Color32::BLACK);
            if let Some(t) = newest(&ctx, &shared, &kept) {
                draw(ui, area, &t, fill);
            }
            if whole {
                ctx.set_cursor_icon(CursorIcon::None);
            }
            if ctx.input(|i| i.viewport().close_requested() || i.key_pressed(Key::Escape)) {
                lock(&shared.cfg).screen.on = false;
                ctx.request_repaint_of(ViewportId::ROOT);
            }
        });
    }

    /// The Second screen part of Settings.
    pub fn screen_page(&mut self, ui: &mut Ui, cfg: &mut Config) {
        heading(ui, "Second screen", "Loop a GIF, video or picture on a TV or projector plugged into this PC. Each DJ tag can show its own while it plays.");
        let (monitors, problem, refused, copying) = {
            let s = lock(&self.shared.screen);
            (s.monitors.clone(), s.problem.clone(), s.refused.clone(), s.copying)
        };
        if let Some(f) = ui.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).find(|p| p.is_file())) {
            screen::add(&self.shared, None, f);
        }
        if ui.checkbox(&mut cfg.screen.on, "Show the second screen").changed() && cfg.screen.on && cfg.screen.place.is_none() {
            cfg.screen.place = monitors.iter().find(|m| !m.main).map(|m| m.id.clone());
        }
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Show it on").color(MUTED));
            for (i, m) in monitors.iter().enumerate() {
                let name = if m.main { "Main screen".into() } else { format!("Screen {}", i + 1) };
                if choice(ui, cfg.screen.place.as_ref() == Some(&m.id), &format!("{name}, {} x {}", m.size[0], m.size[1])).clicked() {
                    cfg.screen.place = Some(m.id.clone());
                }
            }
            if choice(ui, cfg.screen.place.is_none(), "A window").clicked() {
                cfg.screen.place = None;
            }
        });
        let gone = cfg.screen.place.as_ref().is_some_and(|p| !monitors.iter().any(|m| m.id == *p));
        ui.add_space(4.0);
        if gone {
            ui.label(RichText::new("That screen isn't connected. Plug it in, or hold the Windows key, press P and choose Extend.").color(WARN));
        } else if monitors.len() < 2 {
            ui.label(RichText::new("Only one screen found. Plug in another, then hold the Windows key, press P and choose Extend.").color(MUTED));
        } else {
            ui.label(RichText::new("To close it, untick the box above, or click it and press Esc.").color(MUTED));
        }
        ui.add_space(12.0);
        if cfg.screen.on {
            let area = ui.allocate_exact_size(vec2(320.0, 180.0), Sense::hover()).0;
            ui.painter().rect_filled(area, 6.0, Color32::BLACK);
            match newest(ui.ctx(), &self.shared, &self.picture) {
                Some(t) => draw(ui, area, &t, cfg.screen.fill),
                None => drop(ui.painter().text(area.center(), Align2::CENTER_CENTER, "Nothing to show yet", FontId::proportional(14.0), MUTED)),
            }
            ui.add_space(12.0);
        }
        for text in [&problem, &refused] {
            if !text.is_empty() {
                ui.label(RichText::new(text).color(WARN));
            }
        }
        if copying {
            ui.label(RichText::new("Copying the file").color(MUTED));
        }

        ui.label("All the time");
        ui.add_space(4.0);
        ui.horizontal(|ui| self.file(ui, None, &mut cfg.screen.back, copying));
        ui.checkbox(&mut cfg.screen.fill, "Fill the screen, even if the edges are cut off");
        ui.add_space(18.0);

        ui.label("While a DJ tag plays");
        ui.add_space(4.0);
        let tags: Vec<_> = cfg.dj.tag.buttons().into_iter().map(|(id, name)| (id, name.to_string())).collect();
        if tags.is_empty() {
            ui.label(RichText::new("No tags yet. Add some in Settings, under DJ tags.").color(MUTED));
        }
        for (id, name) in tags {
            ui.horizontal(|ui| {
                let [r, g, b] = cfg.dj.tag.colour(&id);
                let dot = ui.allocate_exact_size(vec2(14.0, 34.0), Sense::hover()).0;
                ui.painter().circle_filled(dot.center(), 6.0, Color32::from_rgb(r, g, b));
                ui.allocate_ui_with_layout(vec2(220.0, 34.0), Layout::left_to_right(Align::Center), |ui| {
                    ui.set_min_width(220.0);
                    ui.add(Label::new(&name).truncate());
                });
                let mut file = cfg.dj.tag.pictures.get(&id).cloned().unwrap_or_default();
                self.file(ui, Some(id.clone()), &mut file, copying);
                if file.is_empty() {
                    cfg.dj.tag.pictures.remove(&id);
                }
            });
        }
        ui.add_space(12.0);
        ui.label(RichText::new("The sound in a video isn't played. SongLight can't check videos for flashing, so choose carefully if anyone there may be sensitive to it.").color(MUTED));
    }

    /// Buttons to choose or remove one file, and its name.
    fn file(&self, ui: &mut Ui, slot: Slot, name: &mut String, busy: bool) {
        #[cfg(windows)]
        if ui.add_enabled(!busy, Button::new("Choose").min_size(vec2(80.0, 34.0))).clicked() {
            dj_pick(&self.shared, slot);
        }
        #[cfg(not(windows))]
        let _ = (slot, busy);
        if name.is_empty() {
            ui.label(RichText::new("Nothing").color(MUTED));
            return;
        }
        if ui.add(Button::new("Remove").min_size(vec2(70.0, 34.0))).on_hover_text("Your original file is kept").clicked() {
            name.clear();
        }
        ui.add(Label::new(&*name).truncate());
    }
}

#[cfg(windows)]
fn dj_pick(shared: &Arc<Shared>, slot: Slot) {
    songlight::dj::pick(shared, songlight::dj::Pick::Picture(slot));
}
