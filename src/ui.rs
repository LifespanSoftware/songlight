mod bar;
mod dj;
mod home;
mod jellyfin;
mod library;
mod screen;
mod settings;
mod setup;

use eframe::egui::{self, *};
use songlight::model::{preset_name, Config, Effect, Follow, Light, Mode, Output, OutputKind, Rgb, Role, PRESETS};
use songlight::update::{self, Ask, Phase, Updates};
use songlight::{audio::AudioState, devices, dmx, palette, engine::Look, lock, music::MusicState, remote, shows, Live, Shared};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

// The room is dark and the lights supply the colour, so controls stay neutral.
const ROOM: Color32 = Color32::from_rgb(13, 13, 16);
const PANEL: Color32 = Color32::from_rgb(24, 24, 28);
const CONTROL: Color32 = Color32::from_rgb(43, 43, 50);
const HOVER: Color32 = Color32::from_rgb(58, 58, 67);
const LINE: Color32 = Color32::from_rgb(52, 52, 60);
const TEXT: Color32 = Color32::from_rgb(236, 234, 229);
const MUTED: Color32 = Color32::from_rgb(164, 162, 160);
const WARN: Color32 = Color32::from_rgb(255, 168, 92);

#[derive(PartialEq, Clone, Copy)]
enum Page {
    Home,
    Show,
    Dj,
    Jellyfin,
    Phone,
    Settings,
    About,
}

pub struct App {
    shared: Arc<Shared>,
    page: Page,
    saved: Config,
    save_check: Instant,
    save_problem: Option<String>,
    cover: Option<(u64, TextureHandle)>,
    selected: Option<usize>,
    open_channels: Option<usize>,
    pair_when_ready: bool,
    setup: Option<setup::Setup>,
    tab: settings::Tab,
    gate: settings::Gate,
    /// Choosing what Home shows.
    arranging: bool,
    /// How tall each part of Home was when last drawn.
    heights: std::collections::BTreeMap<songlight::model::Part, f32>,
    /// What the second screen is showing.
    picture: screen::Picture,
    jelly: jellyfin::Page,
    /// The Jellyfin address being typed.
    server: String,
    /// Choosing what to play from Jellyfin, and the words to look for.
    shelf: library::Shelf,
}

impl App {
    pub fn new(cc: &eframe::CreationContext, shared: Arc<Shared>) -> Self {
        style(&cc.egui_ctx);
        bar::darken();
        screen::listen(&cc.egui_ctx, &shared);
        let saved = lock(&shared.cfg).clone();
        App {
            setup: (!saved.set_up).then(|| setup::Setup::new(&saved)),
            shared,
            page: Page::Home,
            tab: settings::Tab::Lights,
            gate: Default::default(),
            arranging: false,
            heights: Default::default(),
            picture: Default::default(),
            jelly: Default::default(),
            server: String::new(),
            shelf: Default::default(),
            saved,
            save_check: Instant::now(),
            save_problem: None,
            cover: None,
            selected: None,
            open_channels: None,
            pair_when_ready: false,
        }
    }

    fn save(&mut self, cfg: &Config) {
        if *cfg != self.saved {
            self.save_problem = cfg.save().err().map(|e| format!("Settings could not be saved ({e})"));
            self.saved = cfg.clone();
        }
    }
}

impl eframe::App for App {
    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        ROOM.to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        ui.ctx().request_repaint_after(Duration::from_millis(33));
        lock(&self.shared.dj).asks.append(&mut self.shelf.then);
        let before = lock(&self.shared.cfg).clone();
        let mut cfg = before.clone();
        let live = lock(&self.shared.live).clone();
        let (music, audio) = self.shared.now();
        self.selected = self.selected.filter(|&i| i < cfg.lights.len());

        if let Some(out) = lock(&self.shared.devices).take_answer() {
            // Keeps the address of a network box, for changing back.
            (cfg.output.kind, cfg.output.port) = (out.kind, out.port);
        }

        self.second_screen(&ui.ctx().clone(), &mut cfg);
        if let Some(s) = self.setup.take() {
            CentralPanel::default().frame(Frame::new().fill(ROOM)).show(ui, |ui| page(ui, |ui| self.setup = self.setup_page(ui, s, &mut cfg, &live, &music)));
        } else {
            self.pages(ui, &mut cfg, &live, &music, &audio);
        }

        if lock(&self.shared.update).restart {
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        }
        if cfg != before {
            *lock(&self.shared.cfg) = cfg.clone();
        }
        if self.save_check.elapsed() > Duration::from_secs(1) {
            self.save_check = Instant::now();
            self.save(&cfg);
            // Again, because Windows forgets when its theme changes, and new windows need it.
            bar::darken();
        }
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        let cfg = lock(&self.shared.cfg).clone();
        self.save(&cfg);
    }
}

impl App {
    fn pages(&mut self, ui: &mut Ui, cfg: &mut Config, live: &Live, music: &MusicState, audio: &AudioState) {
        Panel::top("bar")
            .frame(Frame::new().fill(PANEL).inner_margin(Margin::symmetric(20, 12)))
            .show(ui, |ui| self.bar(ui, live));
        CentralPanel::default().frame(Frame::new().fill(ROOM)).show(ui, |ui| match self.page {
            Page::Show => self.show_page(ui, cfg, live, music, audio),
            Page::Dj => page(ui, |ui| self.dj_page(ui, cfg)),
            Page::Jellyfin => page(ui, |ui| self.jellyfin_page(ui, cfg)),
            Page::Home => self.home_page(ui, cfg, live, music, audio),
            Page::Settings => page(ui, |ui| self.settings_page(ui, cfg, live, music)),
            Page::Phone => page(ui, |ui| self.phone_page(ui, cfg)),
            Page::About => page(ui, |ui| self.about_page(ui, cfg)),
        });
    }

    fn bar(&mut self, ui: &mut Ui, live: &Live) {
        ui.horizontal(|ui| {
            for (p, name) in [(Page::Home, "Home"), (Page::Show, "Show"), (Page::Dj, "DJ"), (Page::Jellyfin, "Jellyfin"), (Page::Phone, "Phone"), (Page::Settings, "Settings"), (Page::About, "About")] {
                if choice(ui, self.page == p, name).clicked() {
                    self.page = p;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let dark = self.shared.blackout.load(Ordering::Relaxed);
                let text = if dark { "Lights are off. Turn on" } else { "Blackout" };
                let b = Button::new(RichText::new(text).color(if dark { ROOM } else { TEXT }))
                    .fill(if dark { WARN } else { CONTROL })
                    .min_size(vec2(100.0, 34.0));
                if ui.add(b).on_hover_text("Turn every light off or back on (B)").clicked()
                    || (!ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_pressed(Key::B)))
                {
                    self.shared.blackout.store(!dark, Ordering::Relaxed);
                }
                let u = lock(&self.shared.update).clone();
                if let (Phase::Found | Phase::Ready(_), Some(r)) = (&u.phase, &u.release) {
                    let text = format!("Version {} is ready", r.version);
                    if self.page != Page::About && ui.button(text).on_hover_text("See what's new").clicked() {
                        self.page = Page::About;
                    }
                }
                ui.add_space(12.0);
                let adapter = lock(&self.shared.devices).ports.iter().any(|p| p.likely);
                let (text, colour) = match &live.output {
                    dmx::Status::Preview if adapter => ("USB adapter found. Choose it here".to_string(), TEXT),
                    dmx::Status::Preview => ("Preview only, nothing connected".to_string(), MUTED),
                    dmx::Status::Sending(to) => (format!("Sending to {to}"), TEXT),
                    dmx::Status::Problem(p) => (p.clone(), WARN),
                };
                let (text, colour) = self.save_problem.clone().map_or((text, colour), |p| (p, WARN));
                let l = Label::new(RichText::new(text).color(colour)).truncate().sense(Sense::click());
                if ui.add(l).on_hover_text("Open Connection").clicked() {
                    (self.page, self.tab) = (Page::Settings, settings::Tab::Connection);
                }
            });
        });
    }

    fn show_page(&mut self, ui: &mut Ui, cfg: &mut Config, live: &Live, music: &MusicState, audio: &AudioState) {
        let controls = if cfg.dj.tag.is_empty() { 330.0 } else { 430.0 };
        let height = (ui.available_height() - controls).max(180.0);
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
        self.stage(ui, rect, &resp, cfg, live);

        let area = ui.available_rect_before_wrap();
        ui.painter().rect_filled(area, 0.0, PANEL);
        Frame::new().inner_margin(Margin { left: 24, right: 24, top: 18, bottom: 12 }).show(ui, |ui| {
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.horizontal(|ui| {
                    if choice(ui, cfg.mode == Mode::Auto, "Automatic").clicked() {
                        cfg.mode = Mode::Auto;
                    }
                    if choice(ui, cfg.mode == Mode::Show, "Light shows").clicked() {
                        cfg.mode = Mode::Show;
                    }
                    if choice(ui, cfg.mode == Mode::Colour, "Colour").clicked() {
                        cfg.mode = Mode::Colour;
                    }
                    ui.add_space(20.0);
                    slider(ui, "Brightness", &mut cfg.brightness);
                });
                ui.add_space(16.0);
                if !cfg.dj.tag.is_empty() {
                    self.tag_panel(ui, cfg);
                    ui.add_space(16.0);
                }
                match cfg.mode {
                    Mode::Auto => self.auto_controls(ui, cfg, live, music, audio),
                    Mode::Show => show_controls(ui, cfg),
                    Mode::Colour => self.colour_controls(ui, cfg),
                }
            });
        });
    }

    /// Each light as a beam falling into a dark room.
    fn stage(&mut self, ui: &mut Ui, rect: Rect, resp: &Response, cfg: &Config, live: &Live) {
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 0.0, ROOM);
        let n = cfg.lights.len();
        if n == 0 {
            p.text(rect.center(), Align2::CENTER_CENTER, "Add your first light in Settings", FontId::proportional(18.0), MUTED);
            return;
        }
        let slot = rect.width() / n as f32;
        let top = rect.top() + 40.0;
        let floor = rect.bottom() - 34.0;
        let picking = cfg.mode == Mode::Colour;
        let hovered = resp.hover_pos().map(|q| ((q.x - rect.left()) / slot) as usize).filter(|&i| i < n);
        if picking && resp.clicked() {
            self.selected = if hovered == self.selected { None } else { hovered };
        }
        for i in 0..n {
            let look = live.looks.get(i).copied().unwrap_or_default();
            let x = rect.left() + slot * (i as f32 + 0.5);
            beam(&p, pos2(x, top), floor, slot, &look);
        }
        for (i, light) in cfg.lights.iter().enumerate() {
            let look = live.looks.get(i).copied().unwrap_or_default();
            let x = rect.left() + slot * (i as f32 + 0.5);
            let r = (slot * 0.12).clamp(5.0, 13.0);
            p.line_segment([pos2(x, rect.top()), pos2(x, top - r)], Stroke::new(1.0, LINE));
            p.circle(pos2(x, top), r + 3.0, CONTROL, Stroke::new(1.0, LINE));
            p.circle_filled(pos2(x, top), r, tint(&look, 1.0));
            let on = picking && (self.selected == Some(i) || hovered == Some(i));
            if on {
                let w = if self.selected == Some(i) { 2.0 } else { 1.0 };
                p.circle_stroke(pos2(x, top), r + 7.0, Stroke::new(w, TEXT));
            }
            if slot > 46.0 {
                let mut job = text::LayoutJob::simple_singleline(light.name.clone(), FontId::proportional(13.0), if on { TEXT } else { MUTED });
                job.wrap = text::TextWrapping::truncate_at_width(slot - 10.0);
                let g = p.layout_job(job);
                p.galley(pos2(x - g.size().x / 2.0, rect.bottom() - 26.0), g, MUTED);
            }
        }
        if picking && hovered.is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
    }

    fn auto_controls(&mut self, ui: &mut Ui, cfg: &mut Config, live: &Live, music: &MusicState, audio: &AudioState) {
        ui.columns(2, |col| {
            self.song(&mut col[0], cfg, music);
            let ui = &mut col[1];
            effects(ui, cfg, live);
            ui.add_space(14.0);
            slider(ui, "Beat strength", &mut cfg.beat_strength);
            ui.add_space(6.0);
            slider(ui, "Speed", &mut cfg.speed);
            ui.add_space(14.0);
            sound_meter(ui, audio);
        });
    }

    fn song(&mut self, ui: &mut Ui, cfg: &mut Config, music: &MusicState) {
        let gap = if is_compact(ui) { 2.0 } else { 8.0 };
        let Some(track) = &music.track else {
            ui.label(RichText::new("Nothing playing").size(20.0));
            ui.add_space(4.0);
            if music.problem.is_empty() {
                let from = match &cfg.follow {
                    Follow::SpotifyFirst => "Spotify or another player".to_string(),
                    Follow::Playing => "any player".to_string(),
                    Follow::Only { name, .. } => name.clone(),
                };
                ui.label(RichText::new(format!("Play a song in {from} on this PC and its colours appear here. Until then the lights hold your Colour setting.")).color(MUTED));
                ui.add_space(gap);
                follow_picker(ui, cfg, music, 200.0);
                if cfg!(windows) && !matches!(cfg.follow, Follow::Only { .. }) {
                    ui.add_space(gap);
                    ui.horizontal(|ui| {
                        if ui.button("Open Spotify").clicked() && !songlight::music::open_spotify("spotify:") {
                            ui.ctx().open_url(OpenUrl::new_tab("https://open.spotify.com/"));
                        }
                        // Home has its own button for this.
                        if !is_compact(ui) && ui.button("Mix my own music").clicked() {
                            self.page = Page::Dj;
                        }
                    });
                }
            } else {
                ui.label(RichText::new(&music.problem).color(WARN));
            }
            return;
        };
        ui.horizontal_top(|ui| {
            let size = Vec2::splat(if is_compact(ui) { 84.0 } else { 104.0 });
            if self.cover.as_ref().map(|c| c.0) != Some(track.cover_id) {
                self.cover = track.cover.as_ref().map(|img| {
                    let px = ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                    (track.cover_id, ui.ctx().load_texture("cover", px, TextureOptions::LINEAR))
                });
            }
            let (r, _) = ui.allocate_exact_size(size, Sense::hover());
            match &self.cover {
                Some((_, t)) => {
                    Image::new(t).corner_radius(4.0).paint_at(ui, r);
                }
                None => {
                    ui.painter().rect_filled(r, 4.0, CONTROL);
                }
            }
            ui.add_space(10.0);
            ui.vertical(|ui| {
                ui.add(Label::new(RichText::new(&track.title).size(20.0)).truncate());
                ui.add(Label::new(RichText::new(&track.artist).color(MUTED)).truncate());
                let from = if track.playing { track.player.clone() } else { format!("{}, paused", track.player) };
                ui.add(Label::new(RichText::new(from).size(13.0).color(MUTED)).truncate());
                ui.add_space(gap);
                let key = track.key();
                let mut colours = cfg.songs.get(&key).unwrap_or(&track.palette).clone();
                let shown = colours.clone();
                let mut remove = None;
                // On Home, the buttons and colours share a line.
                let small = is_compact(ui);
                if !small {
                    self.player_buttons(ui, track.playing);
                }
                ui.horizontal_wrapped(|ui| {
                    if small {
                        self.player_buttons(ui, track.playing);
                    }
                    let size = Vec2::splat(button_height(ui));
                    ui.spacing_mut().interact_size = size;
                    let many = colours.len() > 1;
                    for (i, c) in colours.iter_mut().enumerate() {
                        let r = ui.color_edit_button_srgb(c).on_hover_text(if many { "Click to change, right-click to remove" } else { "Click to change" });
                        if many && r.secondary_clicked() {
                            remove = Some(i);
                        }
                    }
                    if colours.len() < 6 && ui.add(Button::new("+").min_size(size)).on_hover_text("Add a colour").clicked() {
                        colours.push([255, 255, 255]);
                    }
                });
                if let Some(i) = remove {
                    colours.remove(i);
                }
                if colours != shown {
                    cfg.songs.insert(key.clone(), colours);
                }
                ui.add_space(gap);
                if cfg.songs.contains_key(&key) {
                    if ui.button("Use the cover's colours").on_hover_text("Forget your own colours for this song").clicked() {
                        cfg.songs.remove(&key);
                    }
                } else if !small {
                    ui.label(RichText::new("Change a colour to keep it for this song").color(MUTED));
                }
            });
        });
    }

    /// Play, pause and skip for whatever is playing on this PC.
    fn player_buttons(&self, ui: &mut Ui, playing: bool) {
        use songlight::music::Control;
        let dj = lock(&self.shared.dj).on;
        if !dj && lock(&self.shared.remote).has_song() {
            return;
        }
        let buttons = |ui: &mut Ui| {
            let mut button = |text: &str, c: Control| {
                if ui.add(Button::new(text).min_size(vec2(if is_compact(ui) { 48.0 } else { 64.0 }, button_height(ui)))).clicked() {
                    self.shared.control(c);
                }
            };
            if !dj {
                button("Back", Control::Previous);
            }
            button(if playing { "Pause" } else { "Play" }, Control::PlayPause);
            button("Next", Control::Next);
        };
        if is_compact(ui) {
            buttons(ui);
        } else {
            ui.horizontal(buttons);
            ui.add_space(8.0);
        }
    }

    fn colour_controls(&mut self, ui: &mut Ui, cfg: &mut Config) {
        if cfg.lights.is_empty() {
            ui.label(RichText::new("There are no lights to colour yet.").color(MUTED));
            return;
        }
        let current = cfg.lights[self.selected.unwrap_or(0)].colour;
        let mut new = current;
        ui.horizontal(|ui| {
            match self.selected {
                Some(i) => {
                    ui.label(format!("Colouring {}", cfg.lights[i].name));
                    if ui.button("All lights").clicked() {
                        self.selected = None;
                    }
                }
                None => {
                    ui.label("Colouring all lights");
                    ui.label(RichText::new("Click a light above to colour just that one").color(MUTED));
                }
            }
        });
        ui.add_space(12.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                colour_pad(ui, &mut new);
            });
            ui.add_space(24.0);
            ui.vertical(|ui| {
                ui.set_max_width(430.0);
                if let Some(c) = swatches(ui, Some(current)) {
                    new = c;
                }
            });
        });
        if new != current {
            match self.selected {
                Some(i) => cfg.lights[i].colour = new,
                None => cfg.lights.iter_mut().for_each(|l| l.colour = new),
            }
        }
    }

    fn lights_page(&mut self, ui: &mut Ui, cfg: &mut Config) {
        heading(ui, "Lights", "Set each light to the same address and channel layout as its own display or switches.");
        if ui.button("Set up step by step").on_hover_text("Answer three questions and test your lights").clicked() {
            self.setup = Some(setup::Setup::new(cfg));
        }
        ui.add_space(12.0);
        let mut remove = None;
        for i in 0..cfg.lights.len() {
            let problem = cfg.address_problem(i);
            Frame::new().fill(PANEL).corner_radius(8.0).inner_margin(Margin::symmetric(16, 12)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let l = &mut cfg.lights[i];
                ui.horizontal(|ui| {
                    ui.add(TextEdit::singleline(&mut l.name).desired_width(140.0).margin(Margin::symmetric(8, 7)));
                    ui.add_space(8.0);
                    ui.label(RichText::new("Address").color(MUTED));
                    ui.add(DragValue::new(&mut l.address).range(1..=512).speed(0.2));
                    ui.add_space(8.0);
                    let name = preset_name(&l.channels).map_or_else(|| format!("Custom, {} channels", l.channels.len()), String::from);
                    ComboBox::from_id_salt(("type", i)).selected_text(name).width(230.0).show_ui(ui, |ui| {
                        for (n, ch) in PRESETS {
                            if ui.selectable_label(l.channels == *ch, *n).clicked() {
                                l.channels = ch.to_vec();
                            }
                        }
                    });
                    let open = self.open_channels == Some(i);
                    if ui.button(if open { "Hide channels" } else { "Channels" }).clicked() {
                        self.open_channels = if open { None } else { Some(i) };
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Remove").clicked() {
                            remove = Some(i);
                        }
                        if ui.button("Test").on_hover_text("Turn only this light white for a moment").clicked() {
                            *lock(&self.shared.test) = Some((i, Instant::now()));
                        }
                    });
                });
                if let Some(p) = problem {
                    ui.add_space(4.0);
                    ui.label(RichText::new(p).color(WARN));
                }
                if self.open_channels == Some(i) {
                    ui.add_space(10.0);
                    channel_editor(ui, i, l);
                }
            });
            ui.add_space(8.0);
        }
        if let Some(i) = remove {
            cfg.lights.remove(i);
            self.selected = None;
            self.open_channels = None;
        }
        ui.add_space(4.0);
        let channels = cfg.lights.last().map_or(PRESETS[5].1.to_vec(), |l| l.channels.clone());
        ui.horizontal(|ui| match cfg.next_address(channels.len()) {
            Some(address) => {
                if ui.add(Button::new(RichText::new("Add light").color(ROOM)).fill(TEXT).min_size(vec2(110.0, 34.0))).clicked() {
                    let colour = cfg.lights.last().map_or([255, 120, 30], |l| l.colour);
                    cfg.lights.push(Light { name: format!("Light {}", cfg.lights.len() + 1), address, channels, colour });
                }
            }
            None => {
                ui.label(RichText::new("All 512 channels are used").color(MUTED));
            }
        });
    }

    fn connection_page(&mut self, ui: &mut Ui, cfg: &mut Config, live: &Live, music: &MusicState) {
        heading(ui, "Connection", "How this PC reaches your lights.");
        device_list(ui, &self.shared, &mut cfg.output, true, true);
        ui.add_space(24.0);
        ui.label("Or choose it yourself");
        ui.add_space(4.0);
        let kinds = [
            (OutputKind::Preview, "Preview only", "See the lights on screen with nothing plugged in"),
            (OutputKind::OpenDmx, "Open DMX USB", "Simple FTDI cables and adapters, including Enttec Open DMX"),
            (OutputKind::DmxPro, "DMX USB Pro", "Enttec DMX USB Pro and adapters that copy it"),
            (OutputKind::ArtNet, "Art-Net", "Network DMX boxes"),
            (OutputKind::Sacn, "sACN (E1.31)", "Network DMX boxes"),
        ];
        let out = &mut cfg.output;
        for (k, name, about) in kinds {
            ui.horizontal(|ui| {
                if ui.radio(out.kind == k, name).clicked() {
                    out.kind = k;
                }
                ui.label(RichText::new(about).color(MUTED));
            });
        }
        ui.add_space(16.0);
        match out.kind {
            OutputKind::Preview => {}
            OutputKind::OpenDmx | OutputKind::DmxPro => {
                port_picker(ui, &self.shared, &mut out.port);
            }
            OutputKind::ArtNet | OutputKind::Sacn => {
                box_address(ui, out);
            }
        }
        if let dmx::Status::Problem(p) = &live.output {
            if !matches!(cfg.output.kind, OutputKind::OpenDmx | OutputKind::DmxPro) || !cfg.output.port.is_empty() {
                ui.add_space(10.0);
                ui.label(RichText::new(p).color(WARN));
            }
        }

        ui.add_space(32.0);
        heading(ui, "Music", "SongLight reads the current song from Windows and hears the beat from this PC's sound. No sign-in is needed.");
        ui.horizontal(|ui| {
            ui.label("Follow");
            follow_picker(ui, cfg, music, 280.0);
        });
        ui.add_space(4.0);
        let about = match &cfg.follow {
            Follow::SpotifyFirst => "Uses Spotify when it's open, and any other player when it isn't.".to_string(),
            Follow::Playing => "Uses whichever app is playing, including videos in a browser.".to_string(),
            Follow::Only { name, .. } => format!("Ignores every app except {name}."),
        };
        ui.label(RichText::new(about).color(MUTED));
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.label("Lights wait for the sound");
            ui.spacing_mut().slider_width = 240.0;
            ui.add(Slider::new(&mut cfg.delay, 0..=songlight::late::MOST).step_by(10.0).show_value(false).trailing_fill(true));
            ui.label(format!("{:.2} s", cfg.delay as f32 / 1000.0));
        });
        ui.add_space(4.0);
        let about = if self.shared.heard_in_the_room() {
            "Not needed now, because a phone's microphone is hearing the beat."
        } else {
            "Bluetooth speakers play a little late. If the lights change before you hear the beat, move this until they match. Choose Pulse on Show to see it best."
        };
        ui.label(RichText::new(about).color(MUTED));
        ui.add_space(12.0);
        let found = match &music.track {
            Some(t) => format!("Now following {}", t.player),
            None if !music.problem.is_empty() => music.problem.clone(),
            None => "Nothing to follow yet. Start a song and it appears here.".to_string(),
        };
        ui.label(RichText::new(found).color(MUTED));
        if !cfg.songs.is_empty() {
            ui.add_space(8.0);
            let n = cfg.songs.len();
            ui.label(RichText::new(format!("You have chosen your own colours for {n} {}.", if n == 1 { "song" } else { "songs" })).color(MUTED));
        }
    }
}

impl App {
    fn phone_page(&mut self, ui: &mut Ui, cfg: &mut Config) {
        heading(ui, "Phone", "Control the lights from the SongLight Android app, on the same Wi-Fi as this PC.");
        if ui.checkbox(&mut cfg.phones.on, "Let paired phones control the lights").changed() && cfg.phones.on {
            self.pair_when_ready = cfg.phones.paired.is_empty();
        }
        if !cfg.phones.on {
            ui.add_space(8.0);
            ui.label(RichText::new("Windows may ask whether to let SongLight use your network. Allow it on private networks.").color(MUTED));
            get_the_app(ui);
            return;
        }
        ui.add_space(16.0);
        let (code, note, problem, connected) = {
            let mut r = lock(&self.shared.remote);
            if self.pair_when_ready && !cfg.phones.pc_id.is_empty() && r.problem.is_empty() {
                self.pair_when_ready = false;
                r.new_code();
            }
            let connected: Vec<bool> = cfg.phones.paired.iter().map(|p| r.is_connected(&p.id)).collect();
            (r.code.clone(), r.note.clone(), r.problem.clone(), connected)
        };
        if !problem.is_empty() {
            ui.label(RichText::new(problem).color(WARN));
            ui.add_space(8.0);
        }
        match code {
            Some(c) => {
                Frame::new().fill(PANEL).corner_radius(8.0).inner_margin(Margin::symmetric(24, 18)).show(ui, |ui| {
                    ui.label("In the app, choose this PC and type");
                    ui.label(RichText::new(format!("{} {}", &c.digits[..3], &c.digits[3..])).size(52.0));
                    let address = remote::local_address().map_or(String::new(), |a| format!(". Address: {a}"));
                    ui.label(RichText::new(format!("This PC is {}{address}", remote::pc_name())).color(MUTED));
                    let s = c.seconds_left();
                    ui.label(RichText::new(format!("The code works once, for another {}:{:02}", s / 60, s % 60)).color(MUTED));
                });
                ui.add_space(8.0);
                if ui.button("Cancel").clicked() {
                    lock(&self.shared.remote).code = None;
                }
            }
            None => {
                if !note.is_empty() {
                    ui.label(RichText::new(note).color(WARN));
                    ui.add_space(4.0);
                }
                if ui.add(Button::new(RichText::new("Pair a phone").color(ROOM)).fill(TEXT).min_size(vec2(120.0, 34.0))).clicked() {
                    lock(&self.shared.remote).new_code();
                }
            }
        }
        get_the_app(ui);
        if cfg.phones.paired.is_empty() {
            return;
        }
        ui.add_space(24.0);
        ui.label(RichText::new("Paired phones").size(18.0));
        ui.add_space(6.0);
        let mut remove = None;
        for (i, p) in cfg.phones.paired.iter().enumerate() {
            Frame::new().fill(PANEL).corner_radius(8.0).inner_margin(Margin::symmetric(16, 10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(&p.name);
                    let on = connected.get(i) == Some(&true);
                    ui.label(RichText::new(if on { "Connected" } else { "Not connected" }).color(MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Remove").on_hover_text("This phone will need a new code to connect again").clicked() {
                            remove = Some(i);
                        }
                    });
                });
            });
            ui.add_space(6.0);
        }
        if let Some(i) = remove {
            cfg.phones.paired.remove(i);
        }
    }

    fn about_page(&mut self, ui: &mut Ui, cfg: &mut Config) {
        about(ui);
        ui.add_space(32.0);
        let u = lock(&self.shared.update).clone();
        let ask = |a| lock(&self.shared.update).ask = Some(a);
        heading(ui, "Updates", "New versions come from SongLight's releases on GitHub.");
        for (mode, text) in [
            (Updates::Auto, "Install automatically when SongLight closes"),
            (Updates::Tell, "Tell me, and let me choose"),
            (Updates::Off, "Don't check"),
        ] {
            if ui.radio(cfg.updates == mode, text).clicked() {
                cfg.updates = mode;
                if mode != Updates::Off {
                    ask(Ask::Check);
                }
            }
        }
        ui.add_space(12.0);
        let newer = u.release.as_ref().map(|r| r.version.as_str()).unwrap_or_default();
        let own = update::installed();
        let (text, colour) = match &u.phase {
            Phase::Idle => ("Not checked yet".to_string(), MUTED),
            Phase::Checking => ("Checking".into(), MUTED),
            Phase::Latest => ("You have the newest version".into(), MUTED),
            Phase::Found if !own => (format!("Version {newer} is ready. This copy wasn't installed, so download it from the Newest version link."), TEXT),
            Phase::Found => (format!("Version {newer} is ready"), TEXT),
            Phase::Downloading => (format!("Downloading version {newer}"), MUTED),
            Phase::Ready(_) if cfg.updates == Updates::Auto => (format!("Version {newer} will be installed when you close SongLight"), TEXT),
            Phase::Ready(_) => (format!("Version {newer} is ready"), TEXT),
            Phase::Failed(e) => (e.clone(), WARN),
        };
        ui.label(RichText::new(text).color(colour));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if own && matches!(u.phase, Phase::Found | Phase::Ready(_)) {
                let b = Button::new(RichText::new("Update now").color(ROOM)).fill(TEXT).min_size(vec2(110.0, 34.0));
                if ui.add(b).on_hover_text("SongLight closes for a moment and the lights go dark, then it opens again").clicked() {
                    ask(Ask::Install);
                }
            }
            let busy = matches!(u.phase, Phase::Checking | Phase::Downloading);
            if ui.add_enabled(!busy, Button::new("Check now")).clicked() {
                ask(Ask::Check);
            }
        });
        if let Some(r) = &u.release {
            ui.add_space(12.0);
            ui.label(format!("New in version {}", r.version));
            for line in update::plain_notes(&r.notes) {
                ui.horizontal_top(|ui| {
                    ui.label(RichText::new("•").color(MUTED));
                    ui.add(Label::new(RichText::new(line).color(MUTED)).wrap());
                });
            }
        }
        legal(ui);
    }
}

fn legal(ui: &mut Ui) {
    ui.add_space(32.0);
    ui.label(RichText::new("SongLight is not made or endorsed by Spotify. Spotify is a trademark of Spotify AB.").color(MUTED));
    ui.label(RichText::new("Built with open source software. The licences are in THIRD_PARTY_LICENSES.txt, next to the app.").color(MUTED));
}

fn about(ui: &mut Ui) {
    heading(ui, "SongLight", &format!("Version {}", env!("CARGO_PKG_VERSION")));
    ui.label("DMX colour control for Windows that follows the song playing in Spotify.");
    ui.add_space(18.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.label("Copyright © 2026 ");
        ui.hyperlink_to("LifespanSoftware.com", "https://lifespansoftware.com/");
    });
    ui.label(RichText::new("Free to use, change and share under the MIT licence.").color(MUTED));
    ui.add_space(10.0);
    ui.hyperlink_to("What's new", concat!(env!("CARGO_PKG_REPOSITORY"), "/blob/main/CHANGELOG.md"));
    ui.hyperlink_to("Newest version", concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/latest"));
    ui.hyperlink_to("Report a problem", concat!(env!("CARGO_PKG_REPOSITORY"), "/issues"));
}

/// Lists the general choices, then each player open now.
fn follow_picker(ui: &mut Ui, cfg: &mut Config, music: &MusicState, width: f32) {
    let shown = match &cfg.follow {
        Follow::SpotifyFirst => "Spotify first".to_string(),
        Follow::Playing => "Whatever is playing".to_string(),
        Follow::Only { name, .. } => format!("Only {name}"),
    };
    ComboBox::from_id_salt("follow").selected_text(shown).width(width).show_ui(ui, |ui| {
        ui.selectable_value(&mut cfg.follow, Follow::SpotifyFirst, "Spotify first");
        ui.selectable_value(&mut cfg.follow, Follow::Playing, "Whatever is playing");
        let mut options: Vec<Follow> = vec![];
        if let f @ Follow::Only { .. } = &cfg.follow {
            options.push(f.clone());
        }
        for p in &music.players {
            let f = Follow::Only { id: p.id.clone(), name: p.name.clone() };
            if !options.contains(&f) {
                options.push(f);
            }
        }
        for f in options {
            if let Follow::Only { name, .. } = &f {
                let text = format!("Only {name}");
                ui.selectable_value(&mut cfg.follow, f, text);
            }
        }
    });
}

/// Everything found that could reach the lights, with a button to change to it.
fn device_list(ui: &mut Ui, shared: &Arc<Shared>, out: &mut Output, usb: bool, net: bool) {
    let mut d = lock(&shared.devices);
    let mut choose = None;
    let mut none = true;
    let on_usb = matches!(out.kind, OutputKind::OpenDmx | OutputKind::DmxPro);
    for p in d.ports.iter().filter(|p| usb && p.usb) {
        none = false;
        let on = on_usb && out.port == p.id;
        let about = match out.kind {
            OutputKind::DmxPro if on => "DMX USB Pro".to_string(),
            _ if on => "Open DMX USB".to_string(),
            _ if p.likely => p.name.clone(),
            _ => format!("{}. It may not be a DMX adapter", p.name),
        };
        let name = format!("{} on {}", if p.likely { "USB adapter" } else { "USB device" }, p.id);
        if device_row(ui, &name, &about, on, d.checking() == Some(&p.id)) {
            choose = Some(p.id.clone());
        }
    }
    for b in d.boxes.iter().filter(|_| net) {
        none = false;
        let on = out.kind == OutputKind::ArtNet && out.host.trim() == b.host && out.universe == b.universe;
        if device_row(ui, &b.name, &format!("Art-Net box at {}, universe {}", b.host, b.universe), on, false) {
            *out = Output { kind: OutputKind::ArtNet, host: b.host.clone(), universe: b.universe, port: out.port.clone() };
        }
    }
    if let Some(port) = choose {
        d.choose(&port);
    }
    let muted = |t: &str| RichText::new(t).color(MUTED);
    if none && usb {
        ui.label(muted("No USB adapter found. Plug it in and it appears here. It may need its maker's driver."));
    }
    if !net {
        return;
    }
    ui.add_space(4.0);
    let (searching, searched, no_boxes) = (d.searching, d.searched.clone(), d.boxes.is_empty());
    drop(d);
    ui.horizontal(|ui| {
        let text = if searching { "Searching..." } else { "Search the network" };
        if ui.add_enabled(!searching, Button::new(text)).on_hover_text("Look for Art-Net boxes").clicked() {
            devices::search(shared);
        }
        match searched {
            Some(Err(e)) => ui.label(RichText::new(e).color(WARN)),
            Some(Ok(())) if no_boxes => ui.label(muted("No Art-Net box answered. Some don't, and can still be set up by address.")),
            _ => ui.label(muted("Finds Art-Net boxes. If Windows asks, allow private networks.")),
        };
    });
}

/// True when its button is pressed.
fn device_row(ui: &mut Ui, name: &str, about: &str, on: bool, checking: bool) -> bool {
    let mut pressed = false;
    Frame::new().fill(PANEL).corner_radius(8.0).inner_margin(Margin::symmetric(16, 10)).show(ui, |ui| {
        ui.set_width(ui.available_width().min(588.0));
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if on {
                    ui.label("In use");
                } else if checking {
                    ui.label(RichText::new("Checking...").color(MUTED));
                } else {
                    let b = ui.button("Use");
                    b.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, format!("Use {name}")));
                    pressed = b.clicked();
                }
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.add(Label::new(name).truncate());
                    ui.add(Label::new(RichText::new(about).color(MUTED)).truncate());
                });
            });
        });
    });
    pressed
}

/// Which USB port the adapter is on.
fn port_picker(ui: &mut Ui, shared: &Shared, port: &mut String) {
    let ports = lock(&shared.devices).ports.clone();
    ui.horizontal(|ui| {
        ui.label("USB port");
        let shown = ports.iter().find(|p| p.id == *port).map(|p| p.label());
        let shown = shown.unwrap_or_else(|| if port.is_empty() { "Choose".into() } else { format!("{port} (not plugged in)") });
        ComboBox::from_id_salt("port").selected_text(shown).width(280.0).show_ui(ui, |ui| {
            for p in &ports {
                ui.selectable_value(port, p.id.clone(), p.label());
            }
            if ports.is_empty() {
                ui.label("No USB adapter found");
            }
        });
    });
}

/// Where to find a network box.
fn box_address(ui: &mut Ui, out: &mut Output) {
    ui.horizontal(|ui| {
        ui.label("Box address");
        ui.add(TextEdit::singleline(&mut out.host).hint_text("192.168.1.50").desired_width(180.0).margin(Margin::symmetric(8, 7)));
        ui.add_space(12.0);
        ui.label("Universe");
        let low = if out.kind == OutputKind::Sacn { 1 } else { 0 };
        ui.add(DragValue::new(&mut out.universe).range(low..=32767).speed(0.05));
    });
    ui.add_space(4.0);
    ui.label(RichText::new("Leave the address empty to send to every box on the network.").color(MUTED));
}

fn channel_editor(ui: &mut Ui, i: usize, l: &mut Light) {
    let first = l.address as usize;
    ui.with_layout(Layout::left_to_right(Align::Min).with_main_wrap(true), |ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 10.0);
        for (k, role) in l.channels.iter_mut().enumerate() {
            ui.allocate_ui(vec2(118.0, 96.0), |ui| {
                ui.vertical(|ui| {
                    ui.set_min_height(96.0);
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.label(RichText::new(format!("{} (DMX {})", k + 1, first + k)).color(MUTED));
                    ComboBox::from_id_salt(("role", i, k)).selected_text(role.label()).width(112.0).show_ui(ui, |ui| {
                        for r in Role::ALL {
                            let same = std::mem::discriminant(role) == std::mem::discriminant(&r);
                            if ui.selectable_label(same, r.label()).clicked() && !same {
                                *role = r;
                            }
                        }
                    });
                    if let Role::Fixed(v) = role {
                        ui.add(DragValue::new(v).range(0..=255));
                    }
                });
            });
        }
    });
    ui.horizontal(|ui| {
        if l.channels.len() < 64 && ui.button("Add channel").clicked() {
            l.channels.push(Role::Fixed(0));
        }
        if l.channels.len() > 1 && ui.button("Remove last").clicked() {
            l.channels.pop();
        }
        ui.label(RichText::new("Use Fixed for strobe, programs, pan and tilt.").color(MUTED));
    });
}

const SWATCHES: &[(&str, Rgb)] = &[
    ("Red", [255, 0, 0]),
    ("Orange", [255, 80, 0]),
    ("Amber", [255, 150, 0]),
    ("Yellow", [255, 220, 0]),
    ("Lime", [140, 255, 0]),
    ("Green", [0, 255, 0]),
    ("Turquoise", [0, 255, 150]),
    ("Cyan", [0, 220, 255]),
    ("Sky", [0, 120, 255]),
    ("Blue", [0, 0, 255]),
    ("Violet", [120, 0, 255]),
    ("Magenta", [255, 0, 220]),
    ("Pink", [255, 40, 120]),
    ("Warm white", [255, 190, 110]),
    ("White", [255, 255, 255]),
    ("Cool white", [190, 215, 255]),
];

fn page(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        Frame::new().inner_margin(Margin::symmetric(24, 22)).show(ui, |ui| {
            ui.set_max_width(ui.available_width().min(980.0));
            add(ui);
        });
    });
}

/// Always the newest release, so the code never needs changing.
const APP: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/latest/download/SongLight-Android.apk");

fn get_the_app(ui: &mut Ui) {
    ui.add_space(24.0);
    ui.label(RichText::new("Get the app").size(18.0));
    ui.add_space(6.0);
    let right = ui.max_rect().right().min(ui.ctx().content_rect().right() - 24.0);
    ui.horizontal_top(|ui| {
        qr_code(ui, APP);
        ui.add_space(14.0);
        ui.vertical(|ui| {
            ui.set_max_width(right - ui.min_rect().left());
            for step in [
                "1. Point your phone's camera at this code and open the link. The newest version downloads.",
                "2. Open the file. Android asks you to allow installs from your browser the first time.",
                "3. Open SongLight on your phone, choose this PC and type the code from Pair a phone.",
            ] {
                ui.add(Label::new(step).wrap());
                ui.add_space(4.0);
            }
            ui.label(RichText::new("It needs Android 8 or later. There is no iPhone app.").color(MUTED));
            ui.hyperlink_to("Download it here instead", APP);
        });
    });
}

fn qr_code(ui: &mut Ui, text: &str) {
    let Ok(code) = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium) else { return };
    // Whole pixels, and the white edge that cameras look for.
    let dot = (4.0 * ui.pixels_per_point()).round() / ui.pixels_per_point();
    let (n, edge) = (code.size(), 4);
    let (space, seen) = ui.allocate_exact_size(Vec2::splat((n + 2 * edge) as f32 * dot), Sense::hover());
    seen.widget_info(|| WidgetInfo::labeled(egui::Role::Image, true, "QR code to download the Android app"));
    let px = ui.pixels_per_point();
    let corner = (space.min.to_vec2() * px).round().to_pos2() / px;
    let mut m = Mesh::default();
    m.add_colored_rect(Rect::from_min_size(corner, space.size()), Color32::WHITE);
    for (y, x) in (0..n).flat_map(|y| (0..n).map(move |x| (y, x))).filter(|&(y, x)| code.get_module(x, y)) {
        let at = corner + vec2((x + edge) as f32, (y + edge) as f32) * dot;
        m.add_colored_rect(Rect::from_min_size(at, Vec2::splat(dot)), Color32::BLACK);
    }
    ui.painter().add(m);
}

fn heading(ui: &mut Ui, title: &str, about: &str) {
    ui.label(RichText::new(title).size(22.0));
    ui.label(RichText::new(about).color(MUTED));
    ui.add_space(14.0);
}

/// How tall buttons are here. They're shorter on Home.
fn button_height(ui: &Ui) -> f32 {
    ui.spacing().interact_size.y + 2.0
}

fn is_compact(ui: &Ui) -> bool {
    button_height(ui) < 30.0
}

fn choice(ui: &mut Ui, on: bool, text: &str) -> Response {
    let b = Button::new(RichText::new(text).color(if on { ROOM } else { TEXT }))
        .fill(if on { TEXT } else { CONTROL })
        .min_size(vec2(if is_compact(ui) { 48.0 } else { 64.0 }, button_height(ui)));
    let r = ui.add(b);
    r.widget_info(|| WidgetInfo::selected(egui::Role::RadioButton, true, on, text));
    r
}

/// Every automatic effect, and what the chosen one does.
fn effects(ui: &mut Ui, cfg: &mut Config, live: &Live) {
    ui.horizontal_wrapped(|ui| {
        for e in Effect::ALL {
            if choice(ui, cfg.effect == e, e.label()).on_hover_text(e.hint()).clicked() {
                cfg.effect = e;
            }
        }
    });
    ui.add_space(4.0);
    let now = match (cfg.effect, live.effect) {
        (Effect::Smart, Some(e)) => format!("{}. Now: {}", Effect::Smart.hint(), e.label()),
        (e, _) => e.hint().to_string(),
    };
    ui.label(RichText::new(now).color(MUTED));
}

/// How loud the music is, and its speed.
fn sound_meter(ui: &mut Ui, audio: &AudioState) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(120.0, 6.0), Sense::hover());
        ui.painter().rect_filled(r, 3.0, CONTROL);
        let mut lit = r;
        lit.set_width(r.width() * audio.level.clamp(0.0, 1.0));
        ui.painter().rect_filled(lit, 3.0, TEXT);
        ui.add_space(6.0);
        let (t, c) = if !audio.problem.is_empty() && !audio.working {
            (audio.problem.clone(), WARN)
        } else if let Some(b) = audio.bpm {
            (format!("About {b:.0} BPM"), MUTED)
        } else if audio.level > 0.02 {
            ("Listening for the beat".into(), MUTED)
        } else {
            ("No sound to follow".into(), MUTED)
        };
        ui.add(Label::new(RichText::new(t).color(c)).truncate());
    });
}

/// The effects for Home, where picking one also turns Automatic on.
fn effect_choices(ui: &mut Ui, cfg: &mut Config, live: &Live, audio: &AudioState) {
    if cfg.mode == Mode::Auto {
        effects(ui, cfg, live);
        sound_meter(ui, audio);
        return;
    }
    ui.horizontal_wrapped(|ui| {
        for e in Effect::ALL {
            if choice(ui, false, e.label()).on_hover_text(e.hint()).clicked() {
                (cfg.mode, cfg.effect) = (Mode::Auto, e);
            }
        }
    });
}

/// Every ready-made show, each with its colours along the bottom.
fn show_choices(ui: &mut Ui, cfg: &mut Config) {
    let on = cfg.mode == Mode::Show;
    for g in shows::Group::ALL {
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2(72.0, button_height(ui)), Layout::left_to_right(Align::Center), |ui| {
                ui.set_min_width(72.0);
                ui.label(RichText::new(g.label()).color(MUTED));
            });
            ui.horizontal_wrapped(|ui| {
                for s in shows::SHOWS.iter().filter(|s| s.group == g) {
                    let r = choice(ui, on && cfg.show == s.id, s.name).on_hover_text(s.hint);
                    let bar = Rect::from_min_max(pos2(r.rect.left() + 8.0, r.rect.bottom() - 5.0), pos2(r.rect.right() - 8.0, r.rect.bottom() - 2.0));
                    let w = bar.width() / s.colours.len() as f32;
                    for (i, c) in s.colours.iter().enumerate() {
                        let at = Rect::from_min_size(pos2(bar.left() + w * i as f32, bar.top()), vec2(w, bar.height()));
                        ui.painter().rect_filled(at, 0.0, Color32::from_rgb(c[0], c[1], c[2]));
                    }
                    if r.clicked() {
                        (cfg.mode, cfg.show) = (Mode::Show, s.id.into());
                    }
                }
            });
        });
        ui.add_space(4.0);
    }
}

fn show_controls(ui: &mut Ui, cfg: &mut Config) {
    let now = shows::find(&cfg.show);
    ui.horizontal(|ui| {
        slider(ui, "Speed", &mut cfg.speed);
        if now.is_some_and(|s| s.follows_beat()) {
            ui.add_space(20.0);
            slider(ui, "Beat strength", &mut cfg.beat_strength);
        }
    });
    ui.add_space(10.0);
    show_choices(ui, cfg);
    ui.add_space(6.0);
    if let Some(s) = now {
        let beat = if s.follows_beat() { ". Keeps a steady pace when there's no music" } else { "" };
        ui.label(RichText::new(format!("{}{beat}", s.hint)).color(MUTED));
    }
}

fn slider(ui: &mut Ui, name: &str, v: &mut f32) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(vec2(92.0, 20.0), Layout::left_to_right(Align::Center), |ui| {
            ui.set_min_width(92.0);
            ui.label(RichText::new(name).color(MUTED));
        });
        ui.spacing_mut().slider_width = (ui.available_width() - 60.0).clamp(80.0, 200.0);
        let mut pc = *v * 100.0;
        if ui.add(Slider::new(&mut pc, 0.0..=100.0).show_value(false).trailing_fill(true)).changed() {
            *v = pc / 100.0;
        }
        ui.label(format!("{:.0}%", *v * 100.0));
    });
}

/// Ready-made colours. Returns the one just picked.
fn swatches(ui: &mut Ui, current: Option<Rgb>) -> Option<Rgb> {
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        let (size, gap) = if is_compact(ui) { (32.0, 6.0) } else { (44.0, 8.0) };
        ui.spacing_mut().item_spacing = Vec2::splat(gap);
        for (name, c) in SWATCHES {
            let (r, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
            ui.painter().rect_filled(r, 6.0, Color32::from_rgb(c[0], c[1], c[2]));
            if current == Some(*c) || resp.has_focus() {
                ui.painter().rect_stroke(r.expand(2.0), 8.0, Stroke::new(2.0, TEXT), StrokeKind::Outside);
            }
            resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, *name));
            if resp.on_hover_text(*name).on_hover_cursor(CursorIcon::PointingHand).clicked() {
                picked = Some(*c);
            }
        }
    });
    picked
}

/// Hue across, strength down: white at the bottom, full colour at the top.
fn colour_pad(ui: &mut Ui, c: &mut Rgb) {
    let (r, resp) = ui.allocate_exact_size(vec2(300.0, 140.0), Sense::click_and_drag());
    let mut m = Mesh::default();
    const N: u32 = 36;
    for i in 0..=N {
        let t = i as f32 / N as f32;
        let x = r.left() + r.width() * t;
        let [a, b, d] = palette::hsv(t * 359.9, 1.0, 1.0);
        m.colored_vertex(pos2(x, r.top()), Color32::from_rgb(a, b, d));
        m.colored_vertex(pos2(x, r.bottom()), Color32::WHITE);
        if i > 0 {
            let k = i * 2;
            m.add_triangle(k - 2, k, k - 1);
            m.add_triangle(k, k + 1, k - 1);
        }
    }
    ui.painter().add(m);
    if let Some(q) = resp.interact_pointer_pos() {
        let h = ((q.x - r.left()) / r.width()).clamp(0.0, 1.0) * 359.9;
        let s = 1.0 - ((q.y - r.top()) / r.height()).clamp(0.0, 1.0);
        *c = palette::hsv(h, s, 1.0);
    }
    let (h, s, _) = palette::to_hsv(*c);
    let at = pos2(r.left() + r.width() * h / 360.0, r.bottom() - r.height() * s);
    ui.painter().circle(at, 8.0, Color32::from_rgb(c[0], c[1], c[2]), Stroke::new(2.0, ROOM));
    resp.on_hover_cursor(CursorIcon::Crosshair);
}

fn tint(l: &Look, a: f32) -> Color32 {
    let [r, g, b] = l.rgb.map(|k| k.clamp(0.0, 1.0));
    let k = l.level.clamp(0.0, 1.0) * a;
    // Zero alpha makes the colours add together, as light does.
    Color32::from_rgba_premultiplied((r * k * 255.0) as u8, (g * k * 255.0) as u8, (b * k * 255.0) as u8, 0)
}

fn beam(p: &Painter, from: Pos2, floor: f32, slot: f32, look: &Look) {
    if look.level < 0.004 {
        return;
    }
    let spread = (slot * 0.85).clamp(26.0, 190.0);
    let clear = Color32::TRANSPARENT;
    let mut m = Mesh::default();
    // Cone: brightest down the middle and near the lamp.
    const ROWS: u32 = 14;
    const HALF: i32 = 6;
    let cols = 2 * HALF as u32 + 1;
    for r in 0..=ROWS {
        let t = r as f32 / ROWS as f32;
        let y = from.y + (floor - from.y) * t;
        let w = 5.0 + (spread - 5.0) * t;
        let a = 0.1 + 0.5 * (1.0 - t).powi(2);
        for c in -HALF..=HALF {
            let d = c as f32 / HALF as f32;
            let k = (1.0 - d * d).powi(2);
            m.colored_vertex(pos2(from.x + d * w, y), if c.abs() == HALF { clear } else { tint(look, a * k) });
        }
    }
    for r in 0..ROWS {
        for c in 0..cols - 1 {
            let (i, j) = (r * cols + c, (r + 1) * cols + c);
            // Mirror the split so both halves of the beam match.
            if c < HALF as u32 {
                m.add_triangle(i, i + 1, j);
                m.add_triangle(i + 1, j + 1, j);
            } else {
                m.add_triangle(i, i + 1, j + 1);
                m.add_triangle(i, j + 1, j);
            }
        }
    }
    // Pool of light on the floor.
    let mid = m.vertices.len() as u32;
    m.colored_vertex(pos2(from.x, floor), tint(look, 0.75));
    let steps = 32;
    for i in 0..=steps {
        let a = i as f32 / steps as f32 * std::f32::consts::TAU;
        m.colored_vertex(pos2(from.x + a.cos() * spread * 1.15, floor + a.sin() * 20.0), clear);
        if i > 0 {
            m.add_triangle(mid, mid + i, mid + i + 1);
        }
    }
    p.add(m);
}

fn style(ctx: &Context) {
    // Use the Windows interface font, plus its fonts for Japanese, Chinese and Korean titles.
    let mut fonts = FontDefinitions::default();
    let dir = std::env::var_os("WINDIR").map(|w| std::path::PathBuf::from(w).join("Fonts"));
    let mut order = vec![];
    for name in ["segoeui.ttf", "msyh.ttc", "YuGothM.ttc", "malgun.ttf"] {
        if let Some(bytes) = dir.as_ref().and_then(|d| std::fs::read(d.join(name)).ok()) {
            fonts.font_data.insert(name.into(), Arc::new(FontData::from_owned(bytes)));
            order.push(name.to_string());
        }
    }
    let family = fonts.families.entry(FontFamily::Proportional).or_default();
    let main = order.iter().position(|n| n == "segoeui.ttf").map(|i| order.remove(i));
    family.extend(order);
    if let Some(m) = main {
        family.insert(0, m);
    }
    ctx.set_fonts(fonts);
    ctx.set_theme(Theme::Dark);
    ctx.all_styles_mut(|s| {
        for (t, size) in [(TextStyle::Body, 15.0), (TextStyle::Button, 15.0), (TextStyle::Small, 13.0)] {
            s.text_styles.insert(t, FontId::proportional(size));
        }
        s.interaction.selectable_labels = false;
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.button_padding = vec2(14.0, 6.0);
        s.spacing.interact_size = vec2(44.0, 32.0);
        let v = &mut s.visuals;
        *v = Visuals::dark();
        v.override_text_color = Some(TEXT);
        v.panel_fill = ROOM;
        v.window_fill = PANEL;
        v.window_stroke = Stroke::new(1.0, LINE);
        v.extreme_bg_color = Color32::from_rgb(16, 16, 19);
        v.selection.bg_fill = Color32::from_rgb(112, 110, 107);
        v.selection.stroke = Stroke::new(1.0, TEXT);
        v.slider_trailing_fill = true;
        v.hyperlink_color = Color32::from_rgb(138, 190, 255);
        let w = &mut v.widgets;
        for (state, fill) in [(&mut w.inactive, CONTROL), (&mut w.hovered, HOVER), (&mut w.active, HOVER), (&mut w.open, HOVER)] {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.bg_stroke = Stroke::NONE;
            state.corner_radius = CornerRadius::same(6);
            state.expansion = 0.0;
        }
        w.inactive.bg_fill = Color32::from_rgb(78, 78, 88);
        w.hovered.bg_stroke = Stroke::new(1.0, MUTED);
        w.active.bg_stroke = Stroke::new(1.0, TEXT);
        w.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    });
}

#[cfg(windows)]
pub fn fatal(text: &str) {
    use windows::core::HSTRING;
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR};
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), &HSTRING::from("SongLight"), MB_ICONERROR);
    }
}

#[cfg(not(windows))]
pub fn fatal(text: &str) {
    eprintln!("{text}");
}

/// Stands in for Spotify when the app is run on a development machine that is not Windows.
#[cfg(not(windows))]
pub fn demo(shared: Arc<Shared>) {
    use songlight::music;
    let page = std::env::var("SONGLIGHT_DEMO").unwrap_or_default();
    if page.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        let songs = [("Test Song One", "Demo Artist", [230, 60, 40], [40, 90, 220]), ("Second Test Song", "Another Artist", [20, 190, 160], [200, 40, 200])];
        let start = Instant::now();
        let mut det = songlight::audio::Detector::new(48000);
        let mut done = 0usize;
        while !shared.stopping() {
            let t = start.elapsed().as_secs_f32();
            let which = (t / 20.0) as usize % 2;
            let (title, artist, a, b) = songs[which];
            let img = image::RgbaImage::from_fn(160, 160, |x, y| {
                let c = if (x as i32 - 90).pow(2) + (y as i32 - 70).pow(2) < 2500 { a } else { b };
                image::Rgba([c[0], c[1], c[2], 255])
            });
            let pal = palette::from_pixels(img.pixels().map(|p| p.0)).unwrap();
            *lock(&shared.music) = MusicState {
                track: Some(music::Track { title: title.into(), artist: artist.into(), playing: true, player: "Spotify".into(), palette: pal, cover: Some(Arc::new(img)), cover_id: which as u64 + 1 }),
                players: ["Spotify.exe", "Chrome", "vlc.exe"].map(|id| music::Player { id: id.into(), name: music::player_name(id), playing: id == "Spotify.exe", current: false }).to_vec(),
                problem: String::new(),
            };
            let want = (t * 48000.0) as usize;
            for i in done..want {
                let k = (i as f32 / 48000.0) % 0.5;
                det.push((-k * 18.0).exp() * (6.283 * 55.0 * k).sin() * 0.8);
            }
            done = want;
            *lock(&shared.audio) = det.state.clone();
            std::thread::sleep(Duration::from_millis(15));
        }
    });
}
