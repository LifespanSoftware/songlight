//! The person's Jellyfin library on the DJ page: look through it, search it and play from it.
use super::*;
use songlight::dj::{Ask, From, View};
use songlight::jellyfin::library::{Item, Look};
use songlight::jellyfin::{self, Chosen, Kind};
use std::collections::HashMap;

/// Pictures kept at once. Those out of sight the longest go first.
const PICTURES: usize = 300;

/// What this part remembers between frames.
pub struct Shelf {
    kind: Kind,
    inside: Option<Item>,
    words: String,
    typed: Option<Instant>,
    pictures: HashMap<String, (Option<TextureHandle>, u64)>,
    /// Sent once the songs they need are saved, on the next frame.
    pub then: Vec<Ask>,
}

impl Default for Shelf {
    fn default() -> Self {
        Shelf { kind: Kind::Album, inside: None, words: String::new(), typed: None, pictures: HashMap::new(), then: vec![] }
    }
}

/// Something pressed in the library.
enum Press {
    Open(Item),
    /// Make this the whole mix.
    Mix(Chosen),
    Add(Chosen),
    Remove(Chosen),
    /// A song, now or after the one that is playing.
    Play(Item, bool),
}

fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Everything => "Everything",
        Kind::Playlist => "Playlist",
        Kind::Album => "Album",
        Kind::Artist => "Artist",
        Kind::Genre => "Genre",
        Kind::Song => "Song",
        Kind::Favourites => "Favourites",
    }
}

impl Shelf {
    /// The picture for something, or its first letter until there is one.
    fn picture(&mut self, ui: &Ui, r: Rect, art: Option<&String>, name: &str, wanted: &mut Vec<String>) {
        let now = ui.ctx().cumulative_frame_nr();
        let mut shown = None;
        if let Some(id) = art {
            match self.pictures.get_mut(id) {
                Some(p) => {
                    p.1 = now;
                    shown = p.0.clone();
                }
                None => wanted.push(id.clone()),
            }
        }
        match shown {
            Some(t) => Image::new(&t).corner_radius(4.0).paint_at(ui, r),
            None => {
                ui.painter().rect_filled(r, 4.0, CONTROL);
                let letter = name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
                ui.painter().text(r.center(), Align2::CENTER_CENTER, letter, FontId::proportional(r.height() * 0.42), MUTED);
            }
        }
    }

    fn take_pictures(&mut self, ctx: &Context, ready: Vec<(String, Option<image::RgbaImage>)>) {
        let now = ctx.cumulative_frame_nr();
        for (id, img) in ready {
            let t = img.map(|img| {
                let px = ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                ctx.load_texture(format!("library {id}"), px, TextureOptions::LINEAR)
            });
            self.pictures.insert(id, (t, now));
        }
        if self.pictures.len() > PICTURES {
            let mut old: Vec<(u64, String)> = self.pictures.iter().filter(|p| p.1.1 + 2 < now).map(|p| (p.1.1, p.0.clone())).collect();
            old.sort();
            for (_, id) in old.into_iter().take(self.pictures.len() - PICTURES) {
                self.pictures.remove(&id);
            }
        }
    }
}

impl App {
    /// What has been chosen, and everything there is to choose from.
    pub fn jellyfin_library(&mut self, ui: &mut Ui, cfg: &mut Config) {
        let v = self.shared.dj_view(&cfg.dj);
        let mut press = None;
        chosen(ui, &mut cfg.dj.jellyfin, &mut press);
        ui.add_space(12.0);

        // The words only count after a pause in typing.
        ui.horizontal_wrapped(|ui| {
            let s = &mut self.shelf;
            let edit = TextEdit::singleline(&mut s.words).background_color(CONTROL).hint_text("Search your Jellyfin music").desired_width(260.0).margin(Margin::symmetric(8, 8));
            if ui.add(edit).changed() {
                (s.typed, s.inside) = (Some(Instant::now()), None);
            }
            let searching = !s.words.trim().is_empty();
            for (k, name) in [(Kind::Album, "Albums"), (Kind::Playlist, "Playlists"), (Kind::Artist, "Artists"), (Kind::Genre, "Genres"), (Kind::Favourites, "Favourites"), (Kind::Everything, "Songs")] {
                if choice(ui, !searching && s.kind == k, name).clicked() {
                    (s.kind, s.inside) = (k, None);
                    s.words.clear();
                }
            }
        });
        ui.add_space(8.0);

        let words = self.shelf.words.trim().to_string();
        let look = match &self.shelf.inside {
            Some(i) => Look::Inside(i.kind, i.id.clone()),
            None if words.is_empty() => Look::All(self.shelf.kind),
            None => Look::Words(words),
        };
        let waiting = matches!(look, Look::Words(_)) && self.shelf.typed.is_some_and(|t| t.elapsed() < Duration::from_millis(350));
        let (items, ready, busy, more, problem) = {
            let mut st = lock(&self.shared.jellyfin);
            let l = &mut st.library;
            if !waiting {
                l.show(&look);
            }
            (l.items.clone(), std::mem::take(&mut l.ready), l.busy() || waiting, l.more(), l.problem.clone())
        };
        self.shelf.take_pictures(ui.ctx(), ready);
        let mut wanted = vec![];

        if let Some(i) = self.shelf.inside.clone() {
            self.opened(ui, &i, cfg, &mut wanted, &mut press);
        } else if matches!(look, Look::All(Kind::Everything | Kind::Favourites)) {
            let all = if self.shelf.kind == Kind::Favourites { Chosen::favourites() } else { Chosen::everything() };
            ui.horizontal(|ui| {
                mix_buttons(ui, &all, &cfg.dj.jellyfin, &mut press);
                ui.label(RichText::new(format!("{}, up to {} songs at a time", all.name, jellyfin::SOME)).color(MUTED));
            });
            ui.add_space(6.0);
        }

        let songs = !matches!(look, Look::All(Kind::Album | Kind::Playlist | Kind::Artist | Kind::Genre));
        // Songs that come from an album or playlist in the mix.
        let here: std::collections::HashSet<String> = if songs { lock(&self.shared.dj).songs.iter().filter(|s| !s.gone).map(|s| s.place.key()).collect() } else { Default::default() };
        let mut end = false;
        let tall = 430.0;
        // Each list starts at its top.
        let area = ScrollArea::vertical().id_salt(format!("library {look:?}")).max_height(tall).auto_shrink([false, true]);
        if songs {
            area.show_rows(ui, 44.0, items.len(), |ui, rows| {
                end = rows.end + 10 >= items.len();
                for i in &items[rows] {
                    self.library_row(ui, i, &v, cfg, &here, &mut wanted, &mut press);
                }
            });
        } else {
            let across = ((ui.available_width() + 12.0) / 152.0).floor().max(2.0) as usize;
            let wide = (ui.available_width() - 14.0 - 12.0 * (across - 1) as f32) / across as f32;
            area.show_rows(ui, wide + 48.0, items.len().div_ceil(across), |ui, rows| {
                end = (rows.end + 2) * across >= items.len();
                for row in rows {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        for i in items.iter().skip(row * across).take(across) {
                            if self.tile(ui, i, wide, &mut wanted) {
                                press = Some(Press::Open(i.clone()));
                            }
                        }
                    });
                }
            });
        }

        ui.add_space(4.0);
        if !problem.is_empty() {
            ui.label(RichText::new(&problem).color(WARN));
            if !jellyfin::library::signed_out(&problem) && ui.button("Try again").clicked() {
                lock(&self.shared.jellyfin).library.fetch_more();
            }
        } else if busy {
            ui.label(RichText::new("Looking through your library").color(MUTED));
        } else if items.is_empty() {
            let text = match &look {
                Look::Words(_) => "Nothing has that name",
                Look::Inside(..) => "There are no songs in this",
                Look::All(Kind::Favourites) => "No favourites yet. Press the heart beside a song in Jellyfin to add it here",
                _ => "Your library has none of these",
            };
            ui.label(RichText::new(text).color(MUTED));
        }
        {
            let mut st = lock(&self.shared.jellyfin);
            if end && more && problem.is_empty() && !waiting {
                st.library.fetch_more();
            }
            wanted.dedup();
            st.library.covers = wanted;
        }
        if let Some(p) = press {
            self.pressed(p, cfg, &v);
        }
    }

    /// The top of an album, playlist, artist or genre, above its songs.
    fn opened(&mut self, ui: &mut Ui, i: &Item, cfg: &Config, wanted: &mut Vec<String>, press: &mut Option<Press>) {
        ui.horizontal_top(|ui| {
            let r = ui.allocate_exact_size(Vec2::splat(96.0), Sense::hover()).0;
            self.shelf.picture(ui, r, i.art.as_ref(), &i.name, wanted);
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.add(Label::new(RichText::new(&i.name).size(20.0)).truncate());
                let about = if i.artist.is_empty() { kind_name(i.kind).to_string() } else { format!("{}, {}", kind_name(i.kind), i.artist) };
                ui.add(Label::new(RichText::new(about).color(MUTED)).truncate());
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.add(Button::new("Back").min_size(vec2(64.0, 34.0))).clicked() {
                        self.shelf.inside = None;
                    }
                    mix_buttons(ui, &i.chosen(), &cfg.dj.jellyfin, press);
                    if i.kind.big() {
                        ui.label(RichText::new(format!("Up to {} songs at a time", jellyfin::SOME)).color(MUTED));
                    }
                });
            });
        });
        ui.add_space(8.0);
    }

    /// A picture with a name. True when pressed.
    fn tile(&mut self, ui: &mut Ui, i: &Item, wide: f32, wanted: &mut Vec<String>) -> bool {
        let (r, resp) = ui.allocate_exact_size(vec2(wide, wide + 42.0), Sense::click());
        resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, &i.name));
        let pic = Rect::from_min_size(r.min, Vec2::splat(wide));
        self.shelf.picture(ui, pic, i.art.as_ref(), &i.name, wanted);
        if resp.hovered() || resp.has_focus() {
            ui.painter().rect_stroke(pic, 4.0, Stroke::new(2.0, TEXT), StrokeKind::Inside);
        }
        for (text, size, colour, down) in [(&i.name, 15.0, TEXT, 4.0), (&i.artist, 13.0, MUTED, 23.0)] {
            let mut job = text::LayoutJob::simple_singleline(text.clone(), FontId::proportional(size), colour);
            job.wrap = text::TextWrapping::truncate_at_width(wide);
            let g = ui.painter().layout_job(job);
            ui.painter().galley(pic.left_bottom() + vec2(0.0, down), g, colour);
        }
        resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
    }

    #[allow(clippy::too_many_arguments)]
    fn library_row(&mut self, ui: &mut Ui, i: &Item, v: &View, cfg: &Config, here: &std::collections::HashSet<String>, wanted: &mut Vec<String>, press: &mut Option<Press>) {
        ui.push_id(&i.id, |ui| {
            ui.horizontal(|ui| {
                ui.set_height(44.0);
                let r = ui.allocate_exact_size(Vec2::splat(38.0), Sense::hover()).0;
                self.shelf.picture(ui, r, i.art.as_ref(), &i.name, wanted);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(12.0);
                    let j = &cfg.dj.jellyfin;
                    if i.kind != Kind::Song {
                        // Right to left, so the first is furthest right.
                        mix_buttons(ui, &i.chosen(), j, press);
                        if ui.add(Button::new("Open").min_size(vec2(60.0, 32.0))).clicked() {
                            *press = Some(Press::Open(i.clone()));
                        }
                    } else if !i.fits {
                        ui.label(RichText::new("Too short or long to mix").color(MUTED)).on_hover_text("Songs from 20 seconds to 15 minutes can be mixed");
                    } else {
                        let c = i.chosen();
                        let small = |t: &str| Button::new(t).min_size(vec2(60.0, 32.0));
                        if j.has(&c) {
                            if ui.add(small("Remove")).on_hover_text("Takes it out of your mix").clicked() {
                                *press = Some(Press::Remove(c));
                            }
                        } else if here.contains(&i.id) {
                            ui.add_enabled(false, small("In mix"));
                        } else if ui.add(small("Add")).on_hover_text("Adds it to your mix, to play when it fits").clicked() {
                            *press = Some(Press::Add(c));
                        }
                        let why = "Pause Spotify first. Its rules don't let other apps play over its music";
                        if v.on && ui.add_enabled(!v.blocked, small("Play next")).on_hover_text("Blends in after this song").on_disabled_hover_text(why).clicked() {
                            *press = Some(Press::Play(i.clone(), false));
                        }
                        if ui.add_enabled(!v.blocked, small("Play")).on_hover_text("Plays it here, as soon as SongLight has listened to it").on_disabled_hover_text(why).clicked() {
                            *press = Some(Press::Play(i.clone(), true));
                        }
                    }
                    if i.seconds > 0 && i.kind == Kind::Song {
                        ui.label(RichText::new(format!("{}:{:02}", i.seconds / 60, i.seconds % 60)).color(MUTED));
                    }
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.add_space(3.0);
                        ui.add(Label::new(&i.name).truncate());
                        let about = match i.kind {
                            Kind::Song => i.artist.clone(),
                            k if i.artist.is_empty() => kind_name(k).into(),
                            k => format!("{}, {}", kind_name(k), i.artist),
                        };
                        ui.add(Label::new(RichText::new(about).size(13.0).color(MUTED)).truncate());
                    });
                });
            });
        });
    }

    fn pressed(&mut self, p: Press, cfg: &mut Config, v: &View) {
        let j = &mut cfg.dj.jellyfin;
        let then = &mut self.shelf.then;
        let start = match p {
            Press::Open(i) => {
                self.shelf.inside = Some(i);
                false
            }
            Press::Mix(c) => {
                j.only(c);
                true
            }
            Press::Add(c) => {
                j.add(c);
                false
            }
            Press::Remove(c) => {
                j.remove(&c);
                false
            }
            Press::Play(i, now) => {
                let here = lock(&self.shared.dj).songs.iter().any(|s| !s.gone && s.place.key() == i.id);
                if !here {
                    j.add(i.chosen());
                }
                then.push(Ask::Next(i.id));
                if now && v.on {
                    then.push(Ask::Skip);
                }
                now
            }
        };
        if start && !v.on && !v.blocked {
            cfg.dj.from = From::Jellyfin;
            if cfg.mode == Mode::Colour {
                cfg.mode = Mode::Auto;
            }
            // Before the song, which starting would forget.
            self.shelf.then.insert(0, Ask::Start);
        }
    }
}

/// Buttons to make something the mix, or part of it.
fn mix_buttons(ui: &mut Ui, c: &Chosen, j: &jellyfin::Settings, press: &mut Option<Press>) {
    let has = j.has(c);
    let mut add = |ui: &mut Ui| {
        let (text, hint) = if has { ("Remove", "Takes it out of your mix") } else { ("Add", "Adds it to what's in your mix already") };
        if ui.add(Button::new(text).min_size(vec2(64.0, 32.0))).on_hover_text(hint).clicked() {
            *press = Some(if has { Press::Remove(c.clone()) } else { Press::Add(c.clone()) });
        }
    };
    let backwards = ui.layout().prefer_right_to_left();
    if backwards {
        add(ui);
    }
    let mix = ui.add(Button::new("Mix this").min_size(vec2(74.0, 32.0))).on_hover_text("Mixes only this. If a song is playing, it finishes first").clicked();
    if !backwards {
        add(ui);
    }
    if mix {
        *press = Some(Press::Mix(c.clone()));
    }
}

/// What the mix is made from, with a way to take each out.
fn chosen(ui: &mut Ui, j: &mut jellyfin::Settings, press: &mut Option<Press>) {
    if j.chosen.is_none() {
        ui.label(RichText::new("Your mix is empty. Press Play on a song, or open something and press Mix this. It plays here, so you don't need Jellyfin open.").color(MUTED));
        return;
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new("In your mix").color(MUTED));
        if j.picks().count() > 1 && ui.button("Remove all").clicked() {
            (j.chosen, j.also) = (None, vec![]);
        }
        if j.picks().any(|c| c.kind.big()) && ui.button("Pick others").on_hover_text("Takes a different set of songs from your library").clicked() {
            j.pick = j.pick.wrapping_add(1);
        }
    });
    ScrollArea::vertical().id_salt("in the mix").max_height(84.0).auto_shrink([false, true]).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            for c in j.picks() {
                let name = if c.name.chars().count() > 40 { format!("{}...", c.name.chars().take(38).collect::<String>().trim_end()) } else { c.name.clone() };
                let b = ui.add(Button::new(format!("{name}  x")).min_size(vec2(0.0, 30.0)));
                b.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, format!("Remove {}", c.name)));
                if b.on_hover_text(format!("{}: {}. Press to take it out", kind_name(c.kind), c.name)).clicked() {
                    *press = Some(Press::Remove(c.clone()));
                }
            }
        });
    });
}
