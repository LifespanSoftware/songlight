//! Reads pictures, GIFs and videos one frame at a time, so long ones need little memory.
use super::Frame;
use image::{codecs::gif::GifDecoder, AnimationDecoder, ImageDecoder, ImageReader, RgbaImage};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Dots along the longest side.
const WIDEST: u32 = 4096;

pub enum Clip {
    Still(Option<Frame>),
    Gif(Gif),
    #[cfg(windows)]
    Video(super::video::Video),
}

pub struct Gif {
    path: PathBuf,
    frames: image::Frames<'static>,
    at: Duration,
    /// Frames shown since it last began.
    shown: usize,
}

impl Clip {
    pub fn open(path: &Path) -> Result<Clip, String> {
        let kind = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        match &*kind {
            "gif" => Ok(Clip::Gif(Gif { path: path.into(), frames: gif(path)?, at: Duration::ZERO, shown: 0 })),
            "png" | "jpg" | "jpeg" => {
                let read = || ImageReader::open(path)?.with_guessed_format()?.decode();
                let p = read().map_err(|_| "could not be opened as a picture")?;
                let p = if p.width().max(p.height()) > WIDEST { p.thumbnail(WIDEST, WIDEST) } else { p };
                Ok(Clip::Still(Some(frame(p.into_rgba8(), Duration::ZERO))))
            }
            #[cfg(windows)]
            _ => super::video::Video::open(path).map(Clip::Video),
            #[cfg(not(windows))]
            _ => Err("can't be played here. Videos need Windows".into()),
        }
    }

    /// The next frame, starting again after the last. `None` when a still picture is done.
    pub fn next(&mut self) -> Result<Option<Frame>, String> {
        match self {
            Clip::Still(f) => Ok(f.take()),
            Clip::Gif(g) => g.next().map(Some),
            #[cfg(windows)]
            Clip::Video(v) => v.next().map(Some),
        }
    }
}

fn gif(path: &Path) -> Result<image::Frames<'static>, String> {
    let file = File::open(path).map_err(|_| "could not be opened")?;
    let d = GifDecoder::new(BufReader::new(file)).map_err(|_| "could not be opened as a GIF")?;
    let (w, h) = d.dimensions();
    if w.max(h) > WIDEST {
        return Err(format!("is {w} by {h}, which is too big"));
    }
    Ok(d.into_frames())
}

impl Gif {
    fn next(&mut self) -> Result<Frame, String> {
        let f = match self.frames.next() {
            Some(Ok(f)) => f,
            // Damaged endings are common, so what came before still loops.
            _ if self.shown > 0 => {
                self.frames = gif(&self.path)?;
                self.shown = 0;
                self.frames.next().and_then(|f| f.ok()).ok_or("could not be read")?
            }
            _ => return Err("could not be read".into()),
        };
        self.shown += 1;
        let (top, bottom) = f.delay().numer_denom_ms();
        let ms = top / bottom.max(1);
        let out = frame(f.into_buffer(), self.at);
        // Browsers slow the very fastest ones down like this, so people expect it.
        self.at += Duration::from_millis(if ms <= 10 { 100 } else { ms as u64 });
        Ok(out)
    }
}

/// Puts a picture on black, so see-through parts are dark.
fn frame(p: RgbaImage, at: Duration) -> Frame {
    let size = [p.width() as usize, p.height() as usize];
    let mut dots = p.into_raw();
    for d in dots.chunks_exact_mut(4) {
        if d[3] != 255 {
            let a = d[3] as u32;
            (0..3).for_each(|i| d[i] = ((d[i] as u32 * a + 127) / 255) as u8);
            d[3] = 255;
        }
    }
    Frame { size, dots, at }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{codecs::gif::GifEncoder, Delay, Rgba};

    #[test]
    fn gifs_loop_and_keep_time() {
        let path = std::env::temp_dir().join(format!("songlight-{}.gif", std::process::id()));
        let made = [([255, 0, 0, 255], 200), ([0, 0, 255, 255], 0)].map(|(c, ms)| image::Frame::from_parts(RgbaImage::from_pixel(8, 6, Rgba(c)), 0, 0, Delay::from_numer_denom_ms(ms, 1)));
        GifEncoder::new(File::create(&path).unwrap()).encode_frames(made).unwrap();
        let mut c = Clip::open(&path).unwrap();
        let seen: Vec<_> = (0..5).map(|_| c.next().unwrap().unwrap()).map(|f| (f.dots[0] > 200, f.dots[2] > 200, f.at.as_millis())).collect();
        assert_eq!(seen, [(true, false, 0), (false, true, 200), (true, false, 300), (false, true, 500), (true, false, 600)]);
        std::fs::remove_file(path).unwrap();
    }

    /// The top half is red, then green. The bottom half is always blue.
    #[cfg(windows)]
    #[test]
    fn videos_play_the_right_way_up_and_loop() {
        for (file, size) in [("clip.mp4", [320, 180]), ("sideways.mp4", [180, 320])] {
            let mut c = Clip::open(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join(file)).unwrap();
            let mut last = None;
            let (mut red, mut green) = (0, 0);
            for i in 0..45 {
                let f = c.next().unwrap().unwrap();
                assert!(last.is_none_or(|l| f.at > l), "{file} {i}: {:?} after {last:?}", f.at);
                last = Some(f.at);
                assert_eq!(f.size, size, "{file}");
                let dot = |x: usize, y: usize| <[u8; 4]>::try_from(&f.dots[(y * size[0] + x) * 4..][..4]).unwrap();
                let (top, low) = (dot(20, 20), dot(size[0] - 20, size[1] - 20));
                assert!(low[2] > 180 && low[0] < 70 && low[1] < 70 && low[3] == 255, "{file} {i} {top:?} {low:?}");
                assert!(top[2] < 70, "{file} {i} {top:?} {low:?}");
                red += (top[0] > 180) as u32;
                green += (top[1] > 180) as u32;
            }
            // Ten frames of each, so 45 is two loops and a bit.
            assert_eq!((red, green), (25, 20), "{file}");
            let at = last.unwrap().as_secs_f32();
            assert!((3.9..4.9).contains(&at), "{file} took {at}");
        }
    }
}
