//! Turns cover art into colours that look good on LED lights.
use crate::model::Rgb;

pub fn hsv(h: f32, s: f32, v: f32) -> Rgb {
    let h = h.rem_euclid(360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    [r, g, b].map(|k| ((k + m) * 255.0).round().clamp(0.0, 255.0) as u8)
}

pub fn to_hsv(c: Rgb) -> (f32, f32, f32) {
    let [r, g, b] = c.map(|k| k as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (h, if max == 0.0 { 0.0 } else { d / max }, max)
}

pub fn hue_gap(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

/// Up to four strong, clearly different colours. `None` if the art is close to black and white.
pub fn from_pixels(pixels: impl Iterator<Item = [u8; 4]>) -> Option<Vec<Rgb>> {
    const BINS: usize = 36;
    let mut weight = [0f32; BINS];
    let mut sat = [0f32; BINS];
    let mut count = 0f32;
    for [r, g, b, a] in pixels {
        count += 1.0;
        if a < 128 {
            continue;
        }
        let (h, s, v) = to_hsv([r, g, b]);
        if s < 0.2 || v < 0.15 {
            continue;
        }
        let w = s * s * v;
        let i = (h / 10.0) as usize % BINS;
        weight[i] += w;
        sat[i] += w * s;
    }
    let total: f32 = weight.iter().sum();
    if count == 0.0 || total / count < 0.01 {
        return None;
    }
    // Blend neighbouring hues so one colour is not split across two bins.
    let near = |a: &[f32; BINS], i: usize| a[(i + BINS - 1) % BINS] * 0.5 + a[i] + a[(i + 1) % BINS] * 0.5;
    let mut order: Vec<usize> = (0..BINS).collect();
    order.sort_by(|&a, &b| near(&weight, b).total_cmp(&near(&weight, a)));
    let mut hues: Vec<f32> = vec![];
    let mut out = vec![];
    for i in order {
        let w = near(&weight, i);
        if out.len() == 4 || w < total * 0.04 {
            break;
        }
        // Weighted centre of this hue and its neighbours.
        let (l, r) = (weight[(i + BINS - 1) % BINS] * 0.5, weight[(i + 1) % BINS] * 0.5);
        let h = i as f32 * 10.0 + 5.0 + 10.0 * (r - l) / w;
        if hues.iter().all(|&o| hue_gap(o, h) >= 30.0) {
            let s = near(&sat, i) / w;
            hues.push(h);
            // Pale colours turn white on LEDs, so push them.
            out.push(hsv(h, (0.55 + s * 0.6).min(1.0), 1.0));
        }
    }
    fill(&mut out);
    Some(out)
}

/// Colours for a song with no usable art. The same song always gets the same ones.
pub fn from_name(key: &str) -> Vec<Rgb> {
    let hash = key.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    let base = (hash >> 20) as f32 % 360.0;
    let spread = [35.0, 120.0, 180.0][(hash >> 8) as usize % 3];
    vec![hsv(base, 0.95, 1.0), hsv(base + spread, 0.9, 1.0), hsv(base + spread * 2.0 + 20.0, 0.9, 1.0)]
}

fn fill(out: &mut Vec<Rgb>) {
    if let (Some(&first), 1..=2) = (out.first(), out.len()) {
        let (h, s, _) = to_hsv(first);
        for shift in [40.0, -45.0] {
            if out.len() < 3 {
                out.push(hsv(h + shift, s, 1.0));
            }
        }
    }
}

/// Spotify sends Windows a 300x300 picture with the cover in the middle and its logo
/// underneath. Cut that down to the cover so the logo does not affect the colours.
pub fn crop_cover(img: image::RgbaImage, spotify: bool) -> image::RgbaImage {
    if !spotify || img.dimensions() != (300, 300) {
        return img;
    }
    let edge = *img.get_pixel(0, 0);
    let same = |p: &image::Rgba<u8>| p.0.iter().zip(edge.0).all(|(a, b)| a.abs_diff(b) < 12);
    let framed = (0..300).step_by(10).all(|y| same(img.get_pixel(8, y)) && same(img.get_pixel(290, y)));
    if framed {
        image::imageops::crop_imm(&img, 33, 0, 234, 234).to_image()
    } else {
        img
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has_hue(p: &[Rgb], h: f32) -> bool {
        p.iter().any(|&c| hue_gap(to_hsv(c).0, h) < 15.0)
    }

    #[test]
    fn finds_both_colours_on_a_cover() {
        let px = (0..1000).map(|i| if i % 3 == 0 { [20, 40, 200, 255] } else { [220, 30, 30, 255] });
        let p = from_pixels(px).unwrap();
        assert!(has_hue(&p[..1], 0.0) && has_hue(&p, 235.0), "{p:?}");
        assert!(p.len() >= 3);
    }

    #[test]
    fn grey_art_has_no_colours_and_names_are_stable() {
        assert!(from_pixels((0..500).map(|i| [(i % 255) as u8; 4])).is_none());
        assert_eq!(from_name("a|b"), from_name("a|b"));
        assert_ne!(from_name("a|b"), from_name("a|c"));
    }

    #[test]
    fn spotify_logo_is_cut_off() {
        let mut img = image::RgbaImage::from_pixel(300, 300, image::Rgba([0, 0, 0, 0]));
        for y in 0..234 {
            for x in 33..267 {
                img.put_pixel(x, y, image::Rgba([200, 0, 80, 255]));
            }
        }
        for y in 250..290 {
            for x in 100..200 {
                img.put_pixel(x, y, image::Rgba([30, 215, 96, 255]));
            }
        }
        let c = crop_cover(img, true);
        assert_eq!(c.dimensions(), (234, 234));
        assert!(!has_hue(&from_pixels(c.pixels().map(|p| p.0)).unwrap(), 141.0));
    }

    #[test]
    fn hsv_round_trip() {
        for c in [[255, 0, 0], [12, 200, 90], [30, 30, 240], [250, 128, 7]] {
            let (h, s, v) = to_hsv(c);
            assert!(hsv(h, s, v).iter().zip(c).all(|(a, b)| a.abs_diff(b) <= 1));
        }
    }
}
