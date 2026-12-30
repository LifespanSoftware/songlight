//! Looking through the music on the server, with its pictures.
use super::{fits, holding, pages, plain_id, token, Chosen, Fail, Kind, Settings, SIGNED_OUT};
use crate::{lock, Shared};
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;

/// Fetched at a time.
const PAGE: usize = 200;

/// An album, a song or anything else there is to choose.
#[derive(Clone, PartialEq, Debug)]
pub struct Item {
    pub kind: Kind,
    pub id: String,
    pub name: String,
    pub artist: String,
    pub seconds: u32,
    /// Not too short or too long to mix.
    pub fits: bool,
    /// Whose picture to show.
    pub art: Option<String>,
}

impl Item {
    pub fn chosen(&self) -> Chosen {
        let name = if self.artist.is_empty() { self.name.clone() } else { format!("{}, {}", self.name, self.artist) };
        Chosen { kind: self.kind, id: self.id.clone(), name }
    }
}

/// What to show.
#[derive(Clone, PartialEq, Debug)]
pub enum Look {
    /// Every album, playlist and so on. Songs for `Everything` and `Favourites`.
    All(Kind),
    /// The songs in one.
    Inside(Kind, String),
    /// Anything with a name like this.
    Words(String),
}

#[derive(Default)]
pub struct Library {
    look: Option<Look>,
    pub items: Arc<Vec<Item>>,
    /// How many the server has gone through, and how many it has.
    seen: usize,
    total: Option<usize>,
    want: bool,
    pub problem: String,
    /// Pictures in sight that the window doesn't have yet.
    pub covers: Vec<String>,
    /// Pictures for the window to take. A song without one that works gets `None`.
    pub ready: Vec<(String, Option<image::RgbaImage>)>,
}

impl Library {
    /// Chooses what to show. Does nothing if it's showing already.
    pub fn show(&mut self, look: &Look) {
        if self.look.as_ref() != Some(look) {
            *self = Library { look: Some(look.clone()), want: true, ready: std::mem::take(&mut self.ready), ..Default::default() };
        }
    }
    pub fn busy(&self) -> bool {
        self.want
    }
    /// The server has more than this.
    pub fn more(&self) -> bool {
        self.total.is_none_or(|t| self.seen < t)
    }
    pub fn fetch_more(&mut self) {
        if self.more() && !self.want {
            (self.want, self.problem) = (true, String::new());
        }
    }
}

pub fn run(shared: Arc<Shared>) {
    let mut last = String::new();
    while !shared.stopping() {
        std::thread::sleep(Duration::from_millis(30));
        let s = lock(&shared.cfg).dj.jellyfin.clone();
        let who = format!("{}|{}", s.address, s.user_id);
        let (job, cover) = {
            let mut st = lock(&shared.jellyfin);
            let l = &mut st.library;
            if who != last {
                *l = Library::default();
                last = who;
            }
            if !s.connected() {
                continue;
            }
            let job = l.look.clone().filter(|_| l.want).map(|k| (k, l.seen));
            // The window may not have taken the last one yet.
            let Library { covers, ready, .. } = l;
            covers.retain(|c| !ready.iter().any(|r| r.0 == *c));
            (job, if l.covers.is_empty() { None } else { Some(l.covers.remove(0)) })
        };
        if job.is_none() && cover.is_none() {
            continue;
        }
        let t = token(&s);
        if let Some((look, from)) = job {
            let moved = || shared.stopping() || lock(&shared.jellyfin).library.look.as_ref() != Some(&look);
            let r = t.clone().map_err(Fail::Away).and_then(|t| page(&s, &t, &look, from, &moved));
            let mut st = lock(&shared.jellyfin);
            let l = &mut st.library;
            if l.look.as_ref() != Some(&look) {
                continue;
            }
            l.want = false;
            match r {
                Ok((items, seen, total)) => {
                    Arc::make_mut(&mut l.items).extend(items);
                    l.seen += seen;
                    // A server that stops early has no more, whatever it said.
                    l.total = Some(if seen == 0 { l.seen } else { total });
                }
                Err(Fail::Away(e)) => l.problem = e,
                Err(Fail::Song(e)) => l.problem = format!("Jellyfin couldn't show that: it {e}"),
            }
        }
        if let (Some(id), Ok(t)) = (cover, t) {
            let path = format!("/Items/{id}/Images/Primary?maxWidth=240&maxHeight=240&quality=85&format=Jpg");
            let b = super::get(&s, &t, "GET", &path, None, 5_000_000, &|| shared.stopping());
            let pic = b.ok().and_then(|b| std::panic::catch_unwind(|| image::load_from_memory(&b).ok()).ok()?).map(|p| p.into_rgba8());
            let mut st = lock(&shared.jellyfin);
            st.library.ready.push((id, pic));
        }
    }
}

/// Some of what was asked for, how many the server went through and how many it has.
fn page(s: &Settings, t: &str, look: &Look, from: usize, stop: &dyn Fn() -> bool) -> Result<(Vec<Item>, usize, usize), Fail> {
    let list = |kinds: &str| format!("/Items?includeItemTypes={kinds}&recursive=true&sortBy=SortName");
    let path = match look {
        Look::Words(w) => format!("{}&searchTerm={}", list("MusicArtist,MusicAlbum,Playlist,Audio"), crate::spotify::escape(w)),
        Look::All(Kind::Playlist) => list("Playlist"),
        Look::All(Kind::Album) => list("MusicAlbum"),
        Look::All(Kind::Artist) => list("MusicArtist"),
        Look::All(Kind::Genre) => "/MusicGenres?sortBy=SortName".into(),
        Look::All(k) => holding(*k, ""),
        Look::Inside(k, id) => holding(*k, id),
    };
    let (found, total) = pages(s, t, &path, from, PAGE, stop)?;
    let mut items: Vec<Item> = found.iter().filter_map(item).collect();
    if let Look::Words(w) = look {
        // Names that start with the words come first in each kind.
        let w = w.to_lowercase();
        items.sort_by_key(|i| ([Kind::Artist, Kind::Album, Kind::Playlist].iter().position(|k| *k == i.kind).unwrap_or(3), !i.name.to_lowercase().starts_with(&w)));
    }
    Ok((items, found.len(), total))
}

fn item(v: &Value) -> Option<Item> {
    let kind = match v["Type"].as_str()? {
        "Audio" => Kind::Song,
        "MusicAlbum" => Kind::Album,
        "MusicArtist" => Kind::Artist,
        "MusicGenre" => Kind::Genre,
        // Playlists of films are no use here.
        "Playlist" if v["MediaType"] != "Video" => Kind::Playlist,
        _ => return None,
    };
    let id = v["Id"].as_str().filter(|i| plain_id(i))?;
    let artist = match kind {
        Kind::Song => v["Artists"][0].as_str().or(v["AlbumArtist"].as_str()),
        Kind::Album => v["AlbumArtist"].as_str(),
        _ => None,
    };
    let album_art = || v["AlbumPrimaryImageTag"].as_str().and(v["AlbumId"].as_str());
    let art = v["ImageTags"]["Primary"].as_str().map(|_| id).or_else(album_art).filter(|i| plain_id(i));
    Some(Item {
        kind,
        id: id.into(),
        name: v["Name"].as_str()?.into(),
        artist: artist.unwrap_or_default().into(),
        seconds: (v["RunTimeTicks"].as_u64().unwrap_or(0) / 10_000_000) as u32,
        fits: kind != Kind::Song || fits(v),
        art: art.map(String::from),
    })
}

/// The problem to show when the server has signed this PC out.
pub fn signed_out(problem: &str) -> bool {
    problem == SIGNED_OUT
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn items_are_read_and_odd_ones_left_out() {
        assert!(item(&json!({ "Type": "Movie", "Id": "ab", "Name": "F" })).is_none());
        assert!(item(&json!({ "Type": "Playlist", "MediaType": "Video", "Id": "ab", "Name": "F" })).is_none());
        assert!(item(&json!({ "Type": "Audio", "Id": "a/b", "Name": "F" })).is_none());
        let s = item(&json!({ "Type": "Audio", "Id": "ab", "Name": "T", "Artists": ["A", "B"], "RunTimeTicks": 2_000_000_000u64, "ImageTags": {}, "AlbumId": "cd", "AlbumPrimaryImageTag": "x" })).unwrap();
        assert_eq!((s.kind, s.seconds, s.fits, s.art.as_deref()), (Kind::Song, 200, true, Some("cd")));
        assert_eq!(s.chosen(), Chosen { kind: Kind::Song, id: "ab".into(), name: "T, A".into() });
        assert!(!item(&json!({ "Type": "Audio", "Id": "ab", "Name": "T", "RunTimeTicks": 50_000_000_000u64 })).unwrap().fits);
        assert_eq!(item(&json!({ "Type": "MusicGenre", "Id": "ab", "Name": "Disco" })).unwrap().chosen().name, "Disco");
    }

    #[test]
    fn a_new_look_starts_again_and_the_same_one_does_not() {
        let mut l = Library::default();
        l.show(&Look::All(Kind::Album));
        assert!(l.busy() && l.more());
        (l.want, l.seen, l.total) = (false, 200, Some(300));
        l.show(&Look::All(Kind::Album));
        assert!(!l.busy() && l.more());
        l.fetch_more();
        assert!(l.busy());
        (l.want, l.seen) = (false, 300);
        l.fetch_more();
        assert!(!l.busy() && !l.more());
        l.show(&Look::Words("x".into()));
        assert!(l.busy() && l.seen == 0);
    }
}
