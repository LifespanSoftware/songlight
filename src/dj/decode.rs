//! Reads music files.
use std::path::Path;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatReader, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::{MetadataRevision, StandardTag};

pub const KINDS: [&str; 6] = ["mp3", "flac", "wav", "m4a", "aac", "ogg"];
/// Longer files are usually whole mixes already.
const LONGEST: u64 = 15 * 60;

/// A whole song, ready to play.
pub struct Song {
    pub rate: u32,
    pub frames: Vec<[i16; 2]>,
}

#[derive(Default, Clone)]
pub struct Tags {
    pub title: String,
    pub artist: String,
    pub cover: Option<Vec<u8>>,
}

impl Tags {
    fn add(&mut self, m: &MetadataRevision) {
        let parts = || std::iter::once(&m.media).chain(m.per_track.iter().map(|t| &t.metadata));
        for tag in parts().flat_map(|p| &p.tags) {
            match &tag.std {
                Some(StandardTag::TrackTitle(t)) if !t.trim().is_empty() => self.title = t.trim().into(),
                Some(StandardTag::Artist(a)) if !a.trim().is_empty() && self.artist.is_empty() => self.artist = a.trim().into(),
                _ => {}
            }
        }
        if let Some(v) = parts().flat_map(|p| &p.visuals).next() {
            self.cover = Some(v.data.to_vec());
        }
    }

    /// Files without tags are often named "Artist - Title".
    fn fill_from(&mut self, path: &Path) {
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        if self.title.is_empty() {
            match name.split_once(" - ") {
                Some((a, t)) if self.artist.is_empty() => (self.artist, self.title) = (a.trim().into(), t.trim().into()),
                _ => self.title = name.trim().into(),
            }
        }
    }
}

/// Reads a whole song. `stop` is asked now and then whether to give up.
pub fn read(path: &Path, stop: &dyn Fn() -> bool) -> Result<(Song, Tags), String> {
    let file = std::fs::File::open(path).map_err(|e| format!("could not be opened ({e})"))?;
    let kind = path.extension().and_then(|e| e.to_str()).unwrap_or_default();
    let (song, mut tags) = read_from(Box::new(file), kind, stop)?;
    tags.fill_from(path);
    Ok((song, tags))
}

/// The same, from anywhere. `kind` is a file ending, such as "mp3".
pub fn read_from(from: Box<dyn MediaSource>, kind: &str, stop: &dyn Fn() -> bool) -> Result<(Song, Tags), String> {
    let (song, tags) = sound(from, kind, LONGEST, "is longer than 15 minutes", stop)?;
    if song.frames.len() < 20 * song.rate as usize {
        return Err("is shorter than 20 seconds".into());
    }
    Ok((song, tags))
}

/// Any sound up to `longest` seconds, or `too_long` as the error.
pub fn sound(from: Box<dyn MediaSource>, kind: &str, longest: u64, too_long: &str, stop: &dyn Fn() -> bool) -> Result<(Song, Tags), String> {
    let mut hint = Hint::new();
    hint.with_extension(kind);
    let odd = |_: Error| "is not a kind of music file SongLight can read".to_string();
    let stream = MediaSourceStream::new(from, Default::default());
    let mut format = symphonia::default::get_probe().probe(&hint, stream, Default::default(), Default::default()).map_err(odd)?;
    let mut tags = Tags::default();
    read_tags(format.as_mut(), &mut tags);

    let track = format.default_track(TrackType::Audio).ok_or("has no sound in it")?;
    let params = track.codec_params.as_ref().and_then(|c| c.audio()).ok_or("has no sound in it")?;
    let mut decoder = symphonia::default::get_codecs().make_audio_decoder(params, &AudioDecoderOptions::default()).map_err(odd)?;
    let id = track.id;
    let mut song = Song { rate: 0, frames: vec![] };
    let mut part: Vec<f32> = vec![];
    loop {
        if stop() {
            return Err("was not finished".into());
        }
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            // A cut-off file still plays up to where it stops.
            _ => break,
        };
        if packet.track_id != id {
            continue;
        }
        let Ok(sound) = decoder.decode(&packet) else { continue };
        let (rate, channels) = (sound.spec().rate(), sound.spec().channels().count());
        if channels == 0 || rate == 0 || (song.rate != 0 && song.rate != rate) {
            continue;
        }
        song.rate = rate;
        sound.copy_to_vec_interleaved(&mut part);
        let to = |v: f32| (v.clamp(-1.0, 1.0) * 32767.0) as i16;
        song.frames.extend(part.chunks_exact(channels).map(|c| [to(c[0]), to(c[1.min(channels - 1)])]));
        if song.frames.len() as u64 > longest * rate as u64 {
            return Err(too_long.into());
        }
    }
    read_tags(format.as_mut(), &mut tags);
    if song.rate == 0 {
        return Err("has no sound in it".into());
    }
    song.frames.shrink_to_fit();
    Ok((song, tags))
}

fn read_tags(format: &mut dyn FormatReader, tags: &mut Tags) {
    let mut m = format.metadata();
    loop {
        if let Some(r) = m.current() {
            tags.add(r);
        }
        if m.pop().is_none() {
            return;
        }
    }
}
