//! The Jellyfin page: a remote control for the person's Jellyfin players.
use super::*;
use songlight::jellyfin::{self, remote::{Do, Found, Player, Repeat, What, When}};

/// What this page remembers between frames.
#[derive(Default)]
pub struct Page {
    words: String,
    /// The words last looked for, and when they were last changed.
    asked: Option<String>,
    typed: Option<Instant>,
    cover: Option<(String, TextureHandle)>,
    /// The sliders, while they are being dragged.
    seek: Option<f32>,
    volume: Option<f32>,
}

fn clock(s: f32) -> String {
    format!("{}:{:02}", s as u32 / 60, s as u32 % 60)
}

impl App {
    pub fn jellyfin_page(&mut self, ui: &mut Ui, cfg: &mut Config) {
        heading(ui, "Jellyfin", "Control the music on your Jellyfin players from here, whether that's a browser, a TV or a phone.");
        if !self.jellyfin_connect(ui, cfg) {
            return;
        }
        ui.add_space(12.0);
        self.jellyfin_remote(ui, cfg);
        ui.add_space(18.0);
        self.jellyfin_find(ui, cfg);
    }

    /// Players, what is playing, and buttons for it.
    pub fn jellyfin_remote(&mut self, ui: &mut Ui, cfg: &mut Config) {
        let j = &mut cfg.dj.jellyfin;
        let (all, now, problem, cover) = {
            let mut st = lock(&self.shared.jellyfin);
            let r = &mut st.remote;
            r.watch();
            (r.players.clone(), r.choose(&j.player).cloned(), r.problem.clone(), r.cover.clone())
        };
        if !problem.is_empty() {
            ui.label(RichText::new(&problem).color(WARN));
            ui.add_space(6.0);
        }
        let (Some(all), Some(p)) = (all.as_ref(), now) else {
            if !problem.is_empty() {
                return;
            }
            if all.is_some() {
                ui.label(RichText::new("No Jellyfin player is open. Play your music in SongLight itself, or open Jellyfin on this PC, a TV or a phone, signed in as the same user, and it appears here.").color(MUTED));
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.add(Button::new("Play in SongLight").min_size(vec2(0.0, button_height(ui)))).on_hover_text("Opens your Jellyfin library on DJ").clicked() {
                        cfg.dj.from = songlight::dj::From::Jellyfin;
                        self.page = super::Page::Dj;
                    }
                    if ui.add(Button::new("Open Jellyfin on this PC").min_size(vec2(0.0, button_height(ui)))).clicked() {
                        ui.ctx().open_url(OpenUrl::new_tab(format!("{}/web/", cfg.dj.jellyfin.address)));
                    }
                });
            } else {
                ui.label(RichText::new("Looking for players").color(MUTED));
            }
            return;
        };
        if all.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                for q in all {
                    if choice(ui, q.device == p.device, &q.name).clicked() {
                        j.player = q.device.clone();
                    }
                }
            });
            ui.add_space(8.0);
        }
        // In a narrow part of Home, the buttons go underneath a smaller picture.
        let wide = ui.available_width() > 420.0;
        ui.horizontal_top(|ui| {
            let r = ui.allocate_exact_size(Vec2::splat(if wide && !is_compact(ui) { 104.0 } else { 60.0 }), Sense::hover()).0;
            let art = p.now.as_ref().and_then(|n| n.art.clone());
            let cover = cover.filter(|c| Some(&c.0) == art.as_ref());
            if self.jelly.cover.as_ref().map(|c| &c.0) != cover.as_ref().map(|c| &c.0) {
                self.jelly.cover = cover.map(|(id, img)| {
                    let px = ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                    (id, ui.ctx().load_texture("jellyfin cover", px, TextureOptions::LINEAR))
                });
            }
            match &self.jelly.cover {
                Some((_, t)) => Image::new(t).corner_radius(4.0).paint_at(ui, r),
                None => drop(ui.painter().rect_filled(r, 4.0, CONTROL)),
            }
            ui.add_space(10.0);
            ui.vertical(|ui| {
                titles(ui, &p);
                if wide {
                    self.jellyfin_buttons(ui, &p);
                }
            });
        });
        if !wide {
            self.jellyfin_buttons(ui, &p);
        }
    }

    fn jellyfin_buttons(&mut self, ui: &mut Ui, p: &Player) {
        let tell = |what| lock(&self.shared.jellyfin).remote.tell(&p.device, what);
        let Some(n) = &p.now else { return };
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            for (text, what) in [("Back", Do::Previous), (if n.paused { "Play" } else { "Pause" }, Do::PlayPause), ("Next", Do::Next), ("Stop", Do::Stop)] {
                if ui.add(Button::new(text).min_size(vec2(if is_compact(ui) { 48.0 } else { 64.0 }, button_height(ui)))).clicked() {
                    tell(what);
                }
            }
            if let Some(on) = p.shuffle {
                if choice(ui, on, "Shuffle").clicked() {
                    tell(Do::Shuffle(!on));
                }
            }
            if let Some(r) = p.repeat {
                if choice(ui, r != Repeat::Off, r.label()).on_hover_text("Press to change between off, everything and this song").clicked() {
                    tell(Do::Repeat(r.next()));
                }
            }
        });
        if n.length > 0.0 {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().slider_width = (ui.available_width() - 110.0).clamp(80.0, 360.0);
                let mut at = self.jelly.seek.unwrap_or_else(|| n.at(Instant::now()));
                let r = ui.add(Slider::new(&mut at, 0.0..=n.length).show_value(false).trailing_fill(true));
                r.widget_info(|| WidgetInfo::slider(true, at as f64, "Place in the song"));
                if let Some(to) = settled(&r, at, &mut self.jelly.seek) {
                    tell(Do::Seek(to));
                }
                ui.label(RichText::new(format!("{} of {}", clock(at), clock(n.length))).color(MUTED));
            });
        }
        if let Some(v) = p.volume {
            ui.horizontal(|ui| {
                ui.spacing_mut().slider_width = (ui.available_width() - 110.0).clamp(80.0, 160.0);
                let mut v = self.jelly.volume.unwrap_or(v);
                let r = ui.add(Slider::new(&mut v, 0.0..=1.0).show_value(false).trailing_fill(true));
                r.widget_info(|| WidgetInfo::slider(true, v as f64, "Volume"));
                if let Some(to) = settled(&r, v, &mut self.jelly.volume) {
                    tell(Do::Volume(to));
                }
                ui.label(RichText::new(format!("Volume {:.0}%", v * 100.0)).color(MUTED));
            });
        }
    }

    fn jellyfin_find(&mut self, ui: &mut Ui, cfg: &Config) {
        let page = &mut self.jelly;
        ui.label(RichText::new("Play something").size(18.0));
        ui.add_space(6.0);
        let edit = TextEdit::singleline(&mut page.words).background_color(CONTROL).hint_text("Find a song, artist, album or playlist");
        if ui.add(edit.desired_width(360.0).margin(Margin::symmetric(8, 8))).changed() {
            page.typed = Some(Instant::now());
        }
        ui.add_space(6.0);
        let mut st = lock(&self.shared.jellyfin);
        let r = &mut st.remote;
        let words = page.words.trim().to_string();
        // Wait for a pause in typing. Another server starts with nothing found.
        let again = page.asked.as_ref() != Some(&words) || (r.found.is_none() && page.typed.is_none_or(|t| t.elapsed() > Duration::from_secs(5)));
        if again && page.typed.is_none_or(|t| t.elapsed() > Duration::from_millis(400)) {
            r.look(&words);
            (page.asked, page.typed) = (Some(words.clone()), Some(Instant::now()));
        }
        let device = r.choose(&cfg.dj.jellyfin.player).map(|p| p.device.clone());
        let mut tell = None;
        match &r.found {
            None => drop(ui.label(RichText::new("Looking").color(MUTED))),
            Some((_, Err(e))) => drop(ui.label(RichText::new(e).color(WARN))),
            Some((w, Ok(all))) if all.is_empty() && *w == words => {
                let text = if w.is_empty() { "No playlists or albums yet. Search for a song instead." } else { "Nothing has that name" };
                ui.label(RichText::new(text).color(MUTED));
            }
            Some((_, Ok(all))) => {
                ScrollArea::vertical().id_salt("jellyfin found").max_height(360.0).auto_shrink([false, true]).show_rows(ui, 34.0, all.len(), |ui, rows| {
                    for f in &all[rows] {
                        ui.push_id(&f.id, |ui| {
                            tell = row(ui, f, device.is_some()).or(tell.take());
                        });
                    }
                });
            }
        }
        if let (Some(d), Some(what)) = (device, tell) {
            r.tell(&d, what);
        }
    }

    /// Connects to a server. True once there is one.
    pub fn jellyfin_connect(&mut self, ui: &mut Ui, cfg: &mut Config) -> bool {
        if let Some(found) = lock(&self.shared.jellyfin).found.take() {
            cfg.dj.jellyfin = found;
        }
        let j = &mut cfg.dj.jellyfin;
        let phase = lock(&self.shared.jellyfin).phase.clone();
        if !j.connected() {
            match phase {
                jellyfin::Phase::Code(code) => {
                    Frame::new().fill(PANEL).corner_radius(8.0).inner_margin(Margin::symmetric(24, 18)).show(ui, |ui| {
                        ui.label("In Jellyfin, press your user picture, then Quick Connect, and type");
                        ui.label(RichText::new(code).size(48.0));
                        if let Ok(a) = jellyfin::tidy(&self.server) {
                            ui.hyperlink_to("Open that page", format!("{a}/web/#/quickconnect"));
                        }
                    });
                    ui.add_space(8.0);
                    if ui.button("Cancel").clicked() {
                        lock(&self.shared.jellyfin).cancel();
                    }
                }
                phase => {
                    let busy = phase == jellyfin::Phase::Finding;
                    ui.label(RichText::new("The address you use to open Jellyfin.").color(MUTED));
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let r = ui.add(TextEdit::singleline(&mut self.server).background_color(CONTROL).hint_text("192.168.1.20:8096").desired_width(280.0).margin(Margin::symmetric(8, 8)));
                        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                        let b = ui.add_enabled(!busy && !self.server.trim().is_empty(), Button::new(if busy { "Connecting" } else { "Connect" }).min_size(vec2(90.0, 34.0)));
                        if (enter || b.clicked()) && !busy {
                            jellyfin::connect(&self.shared, &self.server);
                        }
                    });
                    if let jellyfin::Phase::Failed(e) = phase {
                        ui.add_space(4.0);
                        ui.label(RichText::new(e).color(WARN));
                    }
                }
            }
            return false;
        }

        ui.horizontal(|ui| {
            ui.label(format!("Connected to {} as {}", j.server, j.user));
            if ui.button("Disconnect").clicked() {
                jellyfin::disconnect(j);
                self.server = j.address.clone();
                *j = Default::default();
            }
        });
        j.connected()
    }
}

/// What is playing, and where.
fn titles(ui: &mut Ui, p: &Player) {
    let mut from = p.name.clone();
    match &p.now {
        None => drop(ui.label(RichText::new("Nothing playing").size(20.0))),
        Some(n) => {
            ui.add(Label::new(RichText::new(&n.title).size(20.0)).truncate());
            if !n.artist.is_empty() {
                ui.add(Label::new(RichText::new(&n.artist).color(MUTED)).truncate());
            }
            if n.paused {
                from += ", paused";
            }
        }
    }
    ui.add(Label::new(RichText::new(from).size(13.0).color(MUTED)).truncate());
}

/// One thing to play. Says so when a button is pressed.
fn row(ui: &mut Ui, f: &Found, ready: bool) -> Option<Do> {
    let mut out = None;
    ui.horizontal(|ui| {
        ui.set_height(34.0);
        for (text, when, hint) in [("Play", When::Now, "Plays now, instead of what's on"), ("Play next", When::Next, "Plays after this song"), ("Add to end", When::Last, "Plays after everything already waiting")] {
            let b = ui.add_enabled(ready, Button::new(text).min_size(vec2(54.0, 30.0)));
            if b.on_hover_text(hint).on_disabled_hover_text("Open a Jellyfin player first").clicked() {
                out = Some(Do::Play { id: f.id.clone(), when });
            }
        }
        ui.allocate_ui_with_layout(vec2(64.0, 34.0), Layout::left_to_right(Align::Center), |ui| {
            ui.set_min_width(64.0);
            ui.label(RichText::new(f.what.label()).color(MUTED));
        });
        let name = if f.artist.is_empty() || f.what == What::Artist { f.name.clone() } else { format!("{}, {}", f.name, f.artist) };
        ui.add(Label::new(name).truncate());
    });
    out
}

/// Where a slider was left. Sending every step of a drag would swamp the player.
fn settled(r: &Response, v: f32, held: &mut Option<f32>) -> Option<f32> {
    if r.dragged() {
        *held = Some(v);
        return None;
    }
    let done = r.drag_stopped() || r.changed();
    *held = None;
    done.then_some(v)
}
