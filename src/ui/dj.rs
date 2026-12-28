//! The DJ page: mixes the person's own music, or fills a Spotify playlist.
use super::*;
use songlight::dj::{self, plan::Style, Ask, From, Listened};
use songlight::jellyfin;
use songlight::spotify;

impl App {
    pub fn dj_page(&mut self, ui: &mut Ui, cfg: &mut Config) {
        heading(ui, "DJ", "Mixes your own music into one long set, matching the beats, with the lights in step.");
        {
            let mut d = lock(&self.shared.dj);
            if let Some(f) = d.picked.take() {
                cfg.dj.folder = f;
            }
        }
        if let Some(found) = lock(&self.shared.jellyfin).found.take() {
            cfg.dj.jellyfin = found;
        }
        // Files can also be dropped onto the window.
        let dropped: Vec<_> = ui.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| p.is_absolute()).collect());
        if let Some(p) = dropped.first() {
            let folder = if p.is_dir() { Some(p.as_path()) } else { p.parent() };
            cfg.dj.folder = folder.map_or(String::new(), |f| f.to_string_lossy().into());
            cfg.dj.from = From::Folder;
        }

        ui.horizontal(|ui| {
            for s in Style::ALL {
                if choice(ui, cfg.dj.style == s, s.label()).on_hover_text(s.hint()).clicked() {
                    cfg.dj.style = s;
                }
            }
        });
        ui.add_space(4.0);
        ui.label(RichText::new(cfg.dj.style.hint()).color(MUTED));
        ui.add_space(18.0);
        self.own_music(ui, cfg);
        ui.add_space(20.0);
        self.tag_panel(ui, cfg);
        ui.add_space(26.0);
        self.spotify_playlist(ui, cfg);
    }

    fn own_music(&mut self, ui: &mut Ui, cfg: &mut Config) {
        ui.label(RichText::new("Your music").size(18.0));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            for (f, name) in [(From::Folder, "On this PC"), (From::Jellyfin, "Jellyfin server")] {
                if choice(ui, cfg.dj.from == f, name).clicked() {
                    cfg.dj.from = f;
                }
            }
        });
        ui.add_space(10.0);
        match cfg.dj.from {
            From::Folder => self.folder_picker(ui, cfg),
            From::Jellyfin => self.jellyfin_picker(ui, cfg),
        }
        if cfg.dj.source().is_empty() {
            return;
        }
        ui.add_space(10.0);

        self.dj_controls(ui, cfg);
        let all = lock(&self.shared.dj).songs.len();
        CollapsingHeader::new(format!("Songs ({all})")).id_salt("dj songs").show(ui, |ui| {
            if ui.button("Look again").on_hover_text("Finds songs added since. Stops the mix").clicked() {
                lock(&self.shared.dj).asks.push(Ask::Look);
            }
            ui.add_space(4.0);
            let d = lock(&self.shared.dj);
            ScrollArea::vertical().max_height(280.0).auto_shrink([false, true]).show_rows(ui, 22.0, d.songs.len(), |ui, rows| {
                for (i, s) in d.songs[rows.clone()].iter().enumerate().map(|(k, s)| (k + rows.start, s)) {
                    ui.horizontal(|ui| {
                        ui.set_height(22.0);
                        let w = ui.available_width();
                        let name = if s.artist.is_empty() { s.title.clone() } else { format!("{}, {}", s.title, s.artist) };
                        let now = d.now == Some(i);
                        let colour = if now || matches!(s.state, Listened::Ready(_)) { TEXT } else { MUTED };
                        ui.allocate_ui_with_layout(vec2(w * 0.55, 22.0), Layout::left_to_right(Align::Center), |ui| {
                            ui.set_min_width(w * 0.55);
                            ui.add(Label::new(RichText::new(name).color(colour)).truncate());
                        });
                        let about = match &s.state {
                            _ if now => "Playing".into(),
                            Listened::NotYet => "Not listened to yet".into(),
                            Listened::No(why) => format!("Left out: it {why}"),
                            Listened::Ready(f) => format!("{:.0} BPM, {}{}", f.bpm, f.key_name(), if f.steady { "" } else { ", changes speed" }),
                        };
                        ui.add(Label::new(RichText::new(about).color(MUTED)).truncate());
                    });
                }
            });
        });
    }

    fn folder_picker(&mut self, ui: &mut Ui, cfg: &mut Config) {
        ui.horizontal(|ui| {
            #[cfg(windows)]
            {
                let text = if cfg.dj.folder.is_empty() { "Choose a music folder" } else { "Change folder" };
                if ui.add(Button::new(text).min_size(vec2(0.0, 34.0))).clicked() {
                    dj::pick(&self.shared, dj::Pick::Folder);
                }
                if !cfg.dj.folder.is_empty() {
                    ui.add(Label::new(RichText::new(&cfg.dj.folder).color(MUTED)).truncate());
                }
            }
            #[cfg(not(windows))]
            ui.add(TextEdit::singleline(&mut cfg.dj.folder).background_color(CONTROL).hint_text("Music folder").desired_width(400.0));
        });
        if cfg.dj.folder.is_empty() {
            ui.add_space(4.0);
            ui.label(RichText::new("Works with MP3, FLAC, WAV, M4A, AAC and OGG files. Your files are only read, never changed. Songs bought from most shops work. Downloads inside Spotify and other streaming apps are locked, so they can't be used.").color(MUTED));
        }
    }

    fn jellyfin_picker(&mut self, ui: &mut Ui, cfg: &mut Config) {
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
            return;
        }

        ui.horizontal(|ui| {
            ui.label(format!("Connected to {} as {}", j.server, j.user));
            if ui.button("Disconnect").clicked() {
                jellyfin::disconnect(j);
                self.server = j.address.clone();
                *j = Default::default();
                lock(&self.shared.jellyfin).lists = None;
            }
        });
        if !j.connected() {
            return;
        }
        ui.add_space(6.0);
        let (lists, looking) = {
            let st = lock(&self.shared.jellyfin);
            // Copied only while the list is open, because it can be long.
            (if self.choosing { st.lists.clone() } else { None }, st.looking)
        };
        ui.horizontal(|ui| {
            let text = if self.choosing { "Close the list" } else if j.chosen.is_some() { "Change music" } else { "Choose music" };
            if ui.add(Button::new(text).min_size(vec2(0.0, 34.0))).clicked() {
                self.choosing = !self.choosing;
                if self.choosing {
                    jellyfin::look(&self.shared, j);
                }
            }
            match &j.chosen {
                Some(c) => {
                    ui.add(Label::new(&c.name).truncate());
                    if c.kind == jellyfin::Kind::Everything {
                        ui.label(RichText::new(format!("up to {} songs at a time", jellyfin::SOME)).color(MUTED));
                        if ui.button("Pick others").on_hover_text("Takes a different set of songs from your library").clicked() {
                            j.pick = j.pick.wrapping_add(1);
                        }
                    }
                }
                None => {
                    ui.label(RichText::new("A playlist, an album or your whole library").color(MUTED));
                }
            }
        });
        if !self.choosing {
            return;
        }
        ui.add_space(6.0);
        match lists {
            Some(Ok(all)) => {
                ui.add(TextEdit::singleline(&mut self.finding).background_color(CONTROL).hint_text("Find").desired_width(280.0).margin(Margin::symmetric(8, 8)));
                ui.add_space(6.0);
                let words = self.finding.to_lowercase();
                let found: Vec<_> = all.iter().filter(|c| c.name.to_lowercase().contains(words.trim())).collect();
                if found.is_empty() {
                    ui.label(RichText::new("Nothing has that name").color(MUTED));
                }
                ScrollArea::vertical().id_salt("jellyfin lists").max_height(240.0).auto_shrink([false, true]).show_rows(ui, 30.0, found.len(), |ui, rows| {
                    for c in &found[rows] {
                        ui.horizontal(|ui| {
                            ui.set_height(30.0);
                            let kind = match c.kind {
                                jellyfin::Kind::Everything => "Everything",
                                jellyfin::Kind::Playlist => "Playlist",
                                jellyfin::Kind::Album => "Album",
                            };
                            ui.allocate_ui_with_layout(vec2(84.0, 30.0), Layout::left_to_right(Align::Center), |ui| {
                                ui.set_min_width(84.0);
                                ui.label(RichText::new(kind).color(MUTED));
                            });
                            if ui.add(Button::selectable(j.chosen.as_ref() == Some(*c), &c.name).truncate()).clicked() {
                                j.chosen = Some((*c).clone());
                                self.choosing = false;
                            }
                        });
                    }
                });
            }
            Some(Err(e)) if !looking => {
                ui.label(RichText::new(e).color(WARN));
            }
            _ => {
                ui.label(RichText::new("Looking through your library").color(MUTED));
            }
        }
    }

    /// The buttons, how it's going, and what's on. Also on Home.
    pub fn dj_controls(&mut self, ui: &mut Ui, cfg: &mut Config) {
        let v = self.shared.dj_view(&cfg.dj);
        let ((heard, all), finding) = {
            let d = lock(&self.shared.dj);
            (d.progress(), d.finding)
        };
        let ask = |a: Ask| lock(&self.shared.dj).asks.push(a);
        let wide = ui.available_width() > 660.0;

        ui.horizontal(|ui| {
            if v.on {
                if ui.add_enabled(v.playing, Button::new(if v.paused { "Play" } else { "Pause" }).min_size(vec2(80.0, 38.0))).clicked() {
                    ask(Ask::Pause);
                }
                let skip = ui.add_enabled(v.playing, Button::new("Next song").min_size(vec2(100.0, 38.0)));
                if skip.on_hover_text("Blend into the next song now").clicked() {
                    ask(Ask::Skip);
                }
                if ui.add(Button::new("Stop").min_size(vec2(80.0, 38.0))).clicked() {
                    ask(Ask::Stop);
                }
            } else {
                let b = Button::new(RichText::new("Start the mix").color(ROOM)).fill(TEXT).min_size(vec2(130.0, 38.0));
                if ui.add_enabled(v.can_start, b).clicked() {
                    if cfg.mode == Mode::Colour {
                        cfg.mode = Mode::Auto;
                    }
                    ask(Ask::Start);
                }
            }
            if wide {
                ui.add_space(12.0);
                slider(ui, "Volume", &mut cfg.dj.volume);
            }
        });
        if !wide {
            ui.add_space(6.0);
            slider(ui, "Volume", &mut cfg.dj.volume);
        }
        ui.add_space(6.0);
        ui.label(RichText::new(v.about).color(if v.warn { WARN } else { MUTED }));
        if all == 0 && !finding && ui.button("Look again").clicked() {
            ask(Ask::Look);
        }
        if heard < all {
            let (r, _) = ui.allocate_exact_size(vec2(320.0, 4.0), Sense::hover());
            ui.painter().rect_filled(r, 2.0, CONTROL);
            let mut done = r;
            done.set_width(r.width() * heard as f32 / all.max(1) as f32);
            ui.painter().rect_filled(done, 2.0, TEXT);
        }
        ui.add_space(12.0);
        self.now_and_next(ui, &v.doing);
    }

    fn now_and_next(&self, ui: &mut Ui, doing: &str) {
        let d = lock(&self.shared.dj);
        let Some(now) = d.now.and_then(|i| d.songs.get(i)) else {
            if d.on {
                ui.label(RichText::new(doing).color(MUTED));
                ui.add_space(12.0);
            }
            return;
        };
        Frame::new().fill(PANEL).corner_radius(8.0).inner_margin(Margin::symmetric(18, 14)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let line = |ui: &mut Ui, label: &str, title: &str, artist: &str, size: f32| {
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(vec2(56.0, 20.0), Layout::left_to_right(Align::Center), |ui| {
                        ui.set_min_width(56.0);
                        ui.label(RichText::new(label).color(MUTED));
                    });
                    ui.label(RichText::new(title).size(size));
                    ui.add(Label::new(RichText::new(artist).color(MUTED)).truncate());
                });
            };
            line(ui, "Now", &now.title, &now.artist, 19.0);
            let next = d.next.filter(|n| Some(*n) != d.now).and_then(|i| d.songs.get(i));
            match next {
                Some(n) => line(ui, "Next", &n.title, &n.artist, 15.0),
                None if d.on => line(ui, "Next", "", "Choosing", 15.0),
                None => {}
            }
            ui.label(RichText::new(doing).size(13.0).color(MUTED));
        });
        ui.add_space(12.0);
    }

    /// A button for every tag. Also on Home.
    pub fn tag_buttons(&mut self, ui: &mut Ui, cfg: &Config) {
        let t = &cfg.dj.tag;
        let v = self.shared.dj_view(&cfg.dj);
        let all = t.buttons();
        if all.is_empty() {
            ui.label(RichText::new("No tags yet. Add a sentence or a sound file in Settings, under DJ tags.").color(MUTED));
            return;
        }
        ui.horizontal_wrapped(|ui| {
            for (id, name) in all {
                let on = v.saying.as_ref() == Some(&id);
                let ready = v.can_say && v.tags.iter().any(|t| t.0 == id);
                let text = if name.chars().count() > 30 { format!("{}...", name.chars().take(28).collect::<String>().trim_end()) } else { name.to_string() };
                // Dark until it plays, then the full colour.
                let c = t.colour(&id);
                let [r, g, b] = c.map(|k| (k as f32 * 0.32) as u8);
                let (fill, line) = (Color32::from_rgb(r, g, b), Color32::from_rgb(c[0], c[1], c[2]));
                let b = Button::new(RichText::new(&text).color(if on { ROOM } else { TEXT })).fill(if on { line } else { fill }).stroke(Stroke::new(1.5, line)).min_size(vec2(110.0, 46.0));
                let r = ui.add_enabled(ready, b);
                r.widget_info(|| WidgetInfo::selected(egui::Role::Button, ready, on, name));
                if (if text == name { r } else { r.on_hover_text(name) }).clicked() {
                    lock(&self.shared.dj).asks.push(Ask::Say(Some(id)));
                }
            }
        });
        if !v.can_say && !v.tags.is_empty() {
            ui.label(RichText::new("Pause Spotify to use these. Its rules don't let other apps play over its music.").color(MUTED));
        }
    }

    /// The buttons with a way to change them, for pages where music is played.
    pub fn tag_panel(&mut self, ui: &mut Ui, cfg: &mut Config) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("DJ tags").color(MUTED));
            if ui.button("Edit").on_hover_text("Change these in Settings").clicked() {
                (self.page, self.tab) = (Page::Settings, settings::Tab::Tags);
            }
            if !cfg.screen.back.is_empty() || !cfg.dj.tag.pictures.is_empty() {
                ui.add_space(12.0);
                ui.checkbox(&mut cfg.screen.on, "Second screen");
            }
        });
        ui.add_space(4.0);
        self.tag_buttons(ui, cfg);
    }

    /// The DJ tags part of Settings.
    pub fn tags_page(&mut self, ui: &mut Ui, cfg: &mut Config) {
        heading(ui, "DJ tags", "Each one gets a button on Show, on DJ and in the Android app. It plays over your music, whatever is playing it, except Spotify.");
        let dropped: Vec<_> = ui.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| p.is_file()).collect());
        if !dropped.is_empty() {
            dj::tag::add(&self.shared, dropped);
        }
        let (problem, refused, voices) = {
            let mut s = lock(&self.shared.tag);
            cfg.dj.tag.recordings.append(&mut s.added);
            cfg.dj.tag.colour_new();
            (s.problem.clone(), s.refused.clone(), s.voices.clone())
        };
        self.tag_buttons(ui, cfg);
        ui.add_space(10.0);
        slider(ui, "Volume", &mut cfg.dj.volume);
        ui.label(RichText::new("The same volume as your own mix on DJ.").color(MUTED));
        if !problem.is_empty() {
            ui.add_space(4.0);
            ui.label(RichText::new(problem).color(WARN));
        }
        ui.add_space(18.0);
        let t = &mut cfg.dj.tag;
        edit_sentences(ui, t, &voices);
        ui.add_space(18.0);
        self.edit_files(ui, t, &refused);
        ui.add_space(18.0);
        ui.checkbox(&mut t.on, "Also play one by itself as songs change");
        if t.on {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                for (r, name) in [(false, "Sentences"), (true, "Sound files")] {
                    if choice(ui, t.recorded == r, name).clicked() {
                        t.recorded = r;
                    }
                }
                ui.add_space(12.0);
                for (n, name) in [(1, "Every song"), (2, "Every 2 songs"), (4, "Every 4 songs")] {
                    if choice(ui, t.every == n, name).clicked() {
                        t.every = n;
                    }
                }
            });
        }
    }

    fn edit_files(&self, ui: &mut Ui, t: &mut dj::tag::Settings, refused: &str) {
        ui.label("Sound files");
        ui.add_space(4.0);
        let mut gone = None;
        for (i, name) in t.recordings.clone().iter().enumerate() {
            ui.horizontal(|ui| {
                pick_colour(ui, t, &dj::tag::file_id(name));
                if ui.add(Button::new("Remove").min_size(vec2(70.0, 30.0))).on_hover_text("Your original file is kept").clicked() {
                    gone = Some(i);
                }
                ui.add(Label::new(dj::tag::short(name)).truncate());
            });
        }
        if let Some(i) = gone {
            dj::tag::remove(&t.recordings.remove(i));
        }
        ui.horizontal(|ui| {
            #[cfg(windows)]
            if ui.add_enabled(t.recordings.len() < dj::tag::FILES, Button::new("Add sound files").min_size(vec2(120.0, 34.0))).clicked() {
                dj::pick(&self.shared, dj::Pick::Recordings);
            }
            ui.label(RichText::new("Up to 30 seconds each. You can drop them here too").color(MUTED));
        });
        if !refused.is_empty() {
            ui.label(RichText::new(refused).color(WARN));
        }
    }

    fn spotify_playlist(&mut self, ui: &mut Ui, cfg: &mut Config) {
        ui.label(RichText::new("Spotify playlist").size(18.0));
        ui.label(RichText::new("Fills a new private playlist in your Spotify account with songs for the style above. Spotify plays it, and the lights follow it as usual. Spotify doesn't let other apps mix its music, so the songs aren't blended by SongLight.").color(MUTED));
        ui.add_space(10.0);
        let s = &mut cfg.dj.spotify;
        let ok = spotify::valid_id(&s.client_id);
        CollapsingHeader::new(if ok { "Your Spotify connection" } else { "Set up Spotify (once, about five minutes)" }).id_salt("spotify setup").default_open(false).show(ui, |ui| {
            ui.label(RichText::new("You need Spotify Premium. Spotify asks each person to make their own free key, called a client ID.").color(MUTED));
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("1. Sign in to");
                ui.hyperlink_to("Spotify's developer page", spotify::DASHBOARD);
                ui.label("and choose Create app. Any name and description will do.");
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("2. For Redirect URI, add");
                ui.label(RichText::new(spotify::REDIRECT).monospace());
                if ui.small_button("Copy").clicked() {
                    ui.ctx().copy_text(spotify::REDIRECT.into());
                }
            });
            ui.label("3. Tick Web API, agree to Spotify's terms, and save.");
            ui.horizontal(|ui| {
                ui.label("4. Copy the Client ID here:");
                ui.add(TextEdit::singleline(&mut s.client_id).background_color(CONTROL).desired_width(290.0));
            });
            if !s.client_id.trim().is_empty() && !spotify::valid_id(&s.client_id) {
                ui.label(RichText::new("A client ID has 32 letters and numbers").color(WARN));
            }
            ui.add_space(4.0);
            ui.label(RichText::new("Never paste the Client secret here. SongLight doesn't need it.").color(MUTED));
        });
        if !ok {
            return;
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Length").color(MUTED));
            for h in [1.0, 2.0, 4.0] {
                let name = if h == 1.0 { "1 hour".into() } else { format!("{h:.0} hours") };
                if choice(ui, s.hours == h, &name).clicked() {
                    s.hours = h;
                }
            }
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Include artists").color(MUTED));
            ui.add(TextEdit::singleline(&mut s.artists).background_color(CONTROL).hint_text("Optional, with commas between").desired_width(360.0));
        });
        ui.add_space(8.0);
        let (phase, busy, open) = {
            let mut st = lock(&self.shared.spotify);
            (st.phase.clone(), st.busy(), st.open.take())
        };
        if let Some(url) = open {
            ui.ctx().open_url(OpenUrl::new_tab(url));
        }
        ui.horizontal(|ui| {
            if busy {
                if ui.add(Button::new("Cancel").min_size(vec2(80.0, 34.0))).clicked() {
                    lock(&self.shared.spotify).cancel();
                }
            } else if ui.add(Button::new("Make playlist").min_size(vec2(120.0, 34.0))).clicked() {
                spotify::make(&self.shared, cfg.dj.style, &cfg.dj.spotify);
            }
            match phase {
                spotify::Phase::Idle => {}
                spotify::Phase::SignIn => {
                    ui.label(RichText::new("Say yes to Spotify in your browser").color(MUTED));
                }
                spotify::Phase::Searching => {
                    ui.label(RichText::new("Choosing songs").color(MUTED));
                }
                spotify::Phase::Made(name, n, url) => {
                    ui.label(format!("{name} is ready, with {n} songs."));
                    if ui.button("Open it in Spotify").clicked() {
                        let id = url.rsplit('/').next().unwrap_or_default();
                        if !songlight::music::open_spotify(&format!("spotify:playlist:{id}")) {
                            ui.ctx().open_url(OpenUrl::new_tab(url));
                        }
                    }
                }
                spotify::Phase::Failed(e) => {
                    ui.label(RichText::new(e).color(WARN));
                }
            }
        });
    }
}

/// Shows a tag's colour, and the others when pressed.
fn pick_colour(ui: &mut Ui, t: &mut dj::tag::Settings, id: &str) {
    let square = |c: Rgb| Button::new("").fill(Color32::from_rgb(c[0], c[1], c[2])).min_size(vec2(34.0, 34.0));
    let now = t.colour(id);
    let r = ui.add(square(now));
    r.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, "Colour"));
    let r = r.on_hover_text("Change the colour");
    egui::Popup::menu(&r).show(|ui| {
        ui.horizontal(|ui| {
            for (name, c) in dj::tag::COLOURS {
                let line = Stroke::new(2.0, if c == now { TEXT } else { Color32::TRANSPARENT });
                let b = ui.add(square(c).stroke(line));
                b.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, name));
                if b.on_hover_text(name).clicked() {
                    t.colours.insert(id.into(), c);
                }
            }
        });
    });
}

fn edit_sentences(ui: &mut Ui, t: &mut dj::tag::Settings, voices: &[String]) {
    ui.label("Sentences");
    ui.add_space(4.0);
    let mut gone = None;
    for i in 0..t.sentences.len() {
        ui.horizontal(|ui| {
            pick_colour(ui, t, &dj::tag::sentence_id(&t.sentences[i]));
            if ui.add(Button::new("Remove").min_size(vec2(70.0, 34.0))).clicked() {
                gone = Some(i);
            }
            let mut words = t.sentences[i].clone();
            let edit = TextEdit::singleline(&mut words).id_salt(("tag words", i)).background_color(CONTROL).char_limit(dj::tag::MOST);
            ui.add(edit.hint_text("DJ Sam in the mix").desired_width(420.0).margin(Margin::symmetric(8, 8)));
            if words != t.sentences[i] {
                t.rename(i, words);
            }
        });
    }
    if let Some(i) = gone {
        t.sentences.remove(i);
    }
    ui.horizontal(|ui| {
        if ui.add_enabled(t.sentences.len() < dj::tag::SENTENCES, Button::new("Add a sentence").min_size(vec2(120.0, 34.0))).clicked() {
            t.sentences.push(String::new());
        }
        if voices.len() > 1 {
            let name = |v: &str| v.replace("Microsoft ", "");
            let now = if voices.contains(&t.voice) { name(&t.voice) } else { "Usual voice".into() };
            ComboBox::from_id_salt("tag voice").width(150.0).selected_text(now).show_ui(ui, |ui| {
                for v in voices {
                    ui.selectable_value(&mut t.voice, v.clone(), name(v));
                }
            });
        }
    });
}
