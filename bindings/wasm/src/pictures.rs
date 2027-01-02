//! Pictures as the grid draws them, over the cells and in one. A picture is decoded once and kept at
//! the size it is drawn at, so scrolling and typing beside a photograph cost no decoding. What is kept
//! is limited by its bytes; the pictures drawn longest ago go first.

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use image::imageops::{crop_imm, thumbnail};
use image::{DynamicImage, RgbaImage};
use kition_office_core::stored::{Crop, NO_CROP};

use crate::draw::{Canvas, Rect};

/// The largest picture that is decoded (as printing decodes), in pixels.
const MOST_PIXELS: u64 = 60_000_000;
/// The longest side a decoded picture is kept with, and the side it is kept with when there are more than fit.
const KEPT_SIDE: u32 = 2048;
const SMALL_SIDE: u32 = 1024;
/// The largest size a picture is kept scaled to, in pixels: one drawn larger is scaled where it shows.
const SCALED_PIXELS: f64 = 8_000_000.0;
/// The bytes kept of the decoded pictures, and of those at the size they are drawn at.
const DECODED_BYTES: usize = 48 << 20;
const SCALED_BYTES: usize = 96 << 20;

/// Which picture, what is cut from it, and its size.
type Scaled = (u64, [u64; 4], u32, u32);

/// Pictures by what names them, no more than `limit` bytes of them (or the last one alone).
struct Kept<K> {
    images: HashMap<K, (Arc<RgbaImage>, u64)>,
    bytes: usize,
    limit: usize,
    /// Counts what was asked for: each picture holds when it last was.
    now: u64,
}

impl<K: Copy + Eq + Hash> Kept<K> {
    fn new(limit: usize) -> Self {
        Self { images: HashMap::new(), bytes: 0, limit, now: 0 }
    }

    fn get(&mut self, key: K) -> Option<Arc<RgbaImage>> {
        self.now += 1;
        let (image, asked) = self.images.get_mut(&key)?;
        *asked = self.now;
        Some(Arc::clone(image))
    }

    fn keep(&mut self, key: K, image: RgbaImage) -> Arc<RgbaImage> {
        self.now += 1;
        let image = Arc::new(image);
        self.bytes += image.as_raw().len();
        if let Some((old, _)) = self.images.insert(key, (Arc::clone(&image), self.now)) {
            self.bytes -= old.as_raw().len();
        }
        while self.bytes > self.limit && self.images.len() > 1 {
            let Some(oldest) = self.images.iter().min_by_key(|(_, (_, asked))| *asked).map(|(key, _)| *key) else { break };
            if let Some((gone, _)) = self.images.remove(&oldest) {
                self.bytes -= gone.as_raw().len();
            }
        }
        image
    }
}

pub struct Pictures {
    decoded: Kept<u64>,
    scaled: Kept<Scaled>,
    /// Those that are no picture that can be drawn.
    unknown: HashSet<u64>,
}

impl Default for Pictures {
    fn default() -> Self {
        Self { decoded: Kept::new(DECODED_BYTES), scaled: Kept::new(SCALED_BYTES), unknown: HashSet::new() }
    }
}

impl Pictures {
    /// Draws the picture `data` (PNG or JPEG) over `card`, less the `crop` cut from its edges (fractions of left, top,
    /// right and bottom), inside `clip`. `false`: it cannot be drawn (its bytes are not here yet, or are of another
    /// kind, or it is too large).
    pub fn draw(&mut self, canvas: &mut Canvas, data: &[u8], crop: Crop, card: Rect, clip: Rect) -> bool {
        let area = card.intersect(clip);
        if area.is_empty() {
            return true;
        }
        let id = named(data);
        let (w, h) = ((card.x1 - card.x0).round().max(1.0), (card.y1 - card.y0).round().max(1.0));
        let key = (id, crop.map(f64::to_bits), w as u32, h as u32);
        if w * h <= SCALED_PIXELS
            && let Some(image) = self.scaled.get(key)
        {
            canvas.image(&image, w as usize, h as usize, card.x0, card.y0, area);
            return true;
        }
        let [left, top, right, bottom] = crop.map(|cut| cut.clamp(0.0, 1.0));
        let Some(picture) = self.picture(id, data, w / (1.0 - left - right), h / (1.0 - top - bottom)) else { return false };
        let (pw, ph) = (f64::from(picture.width()), f64::from(picture.height()));
        let part = Rect { x0: pw * left, y0: ph * top, x1: pw * (1.0 - right), y1: ph * (1.0 - bottom) };
        if part.is_empty() {
            return true;
        }
        if w * h > SCALED_PIXELS {
            let (kx, ky) = ((part.x1 - part.x0) / w, (part.y1 - part.y0) / h);
            let shown = Rect {
                x0: part.x0 + (area.x0 - card.x0) * kx,
                y0: part.y0 + (area.y0 - card.y0) * ky,
                x1: part.x1 - (card.x1 - area.x1) * kx,
                y1: part.y1 - (card.y1 - area.y1) * ky,
            };
            let (w, h) = ((area.x1 - area.x0).ceil() as u32, (area.y1 - area.y0).ceil() as u32);
            canvas.image(&scaled(&picture, shown, w, h), w as usize, h as usize, area.x0, area.y0, area);
            return true;
        }
        let image = self.scaled.keep(key, scaled(&picture, part, w as u32, h as u32));
        canvas.image(&image, w as usize, h as usize, card.x0, card.y0, area);
        true
    }

    /// Draws a cell's picture inside `cell`, whole and in its own proportions; `false` as in [`Self::draw`].
    pub fn draw_in_cell(&mut self, canvas: &mut Canvas, data: &[u8], cell: Rect, scale: f64) -> bool {
        let pad = 2.0 * scale;
        let (w, h) = (cell.x1 - cell.x0 - 2.0 * pad, cell.y1 - cell.y0 - 2.0 * pad);
        if w <= 0.0 || h <= 0.0 {
            return true;
        }
        let Some((pw, ph)) = size(data) else { return false };
        let fit = (w / pw).min(h / ph);
        let (w, h) = (pw * fit, ph * fit);
        let (x0, y0) = ((cell.x0 + cell.x1 - w) / 2.0, (cell.y0 + cell.y1 - h) / 2.0);
        self.draw(canvas, data, NO_CROP, Rect { x0, y0, x1: x0 + w, y1: y0 + h }, cell)
    }

    /// The picture `data`, decoded, with pixels enough to draw the whole of it `w` × `h` (or all it has).
    fn picture(&mut self, id: u64, data: &[u8], w: f64, h: f64) -> Option<Arc<RgbaImage>> {
        if let Some(image) = self.decoded.get(id) {
            let side = image.width().max(image.height());
            if side != SMALL_SIDE || size(data).is_none_or(|(pw, ph)| (w / pw).max(h / ph).min(1.0) * pw.max(ph) <= f64::from(side)) {
                return Some(image);
            }
        }
        if self.unknown.contains(&id) {
            return None;
        }
        let Some(image) = decode(data) else {
            self.unknown.insert(id);
            return None;
        };
        self.make_room(image.as_raw().len());
        Some(self.decoded.keep(id, image))
    }

    /// Makes the decoded pictures smaller, the one drawn longest ago first, until `bytes` more fit: on a sheet with many
    /// photographs each is small on the screen, and a step of the zoom must not decode them all again.
    fn make_room(&mut self, bytes: usize) {
        let kept = &mut self.decoded;
        while kept.bytes + bytes > kept.limit {
            let large = kept.images.values_mut().filter(|(image, _)| image.width().max(image.height()) > SMALL_SIDE);
            let Some((image, _)) = large.min_by_key(|(_, asked)| *asked) else { break };
            let small = DynamicImage::ImageRgba8(RgbaImage::clone(image)).thumbnail(SMALL_SIDE, SMALL_SIDE).to_rgba8();
            kept.bytes -= image.as_raw().len() - small.as_raw().len();
            *image = Arc::new(small);
        }
    }
}

/// Which picture `data` is: from its length, pieces all over it and its end, as it is asked for at every drawing.
fn named(data: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    data.len().hash(&mut hasher);
    for piece in data.chunks(64).step_by((data.len() / 64 / 256).max(1)) {
        piece.hash(&mut hasher);
    }
    data[data.len().saturating_sub(64)..].hash(&mut hasher);
    hasher.finish()
}

/// A picture's width and height, when it is one that can be drawn.
fn size(data: &[u8]) -> Option<(f64, f64)> {
    let (w, h) = kition_sheet_engine::io::image_size(data)?;
    (w > 0 && h > 0 && u64::from(w) * u64::from(h) <= MOST_PIXELS).then_some((f64::from(w), f64::from(h)))
}

fn decode(data: &[u8]) -> Option<RgbaImage> {
    size(data)?;
    let picture = image::load_from_memory(data).ok()?;
    Some(if picture.width().max(picture.height()) > KEPT_SIDE { picture.thumbnail(KEPT_SIDE, KEPT_SIDE) } else { picture }.to_rgba8())
}

/// The `part` of `picture` (in its pixels) as `w` × `h` pixels.
fn scaled(picture: &RgbaImage, part: Rect, w: u32, h: u32) -> RgbaImage {
    let (x, y) = ((part.x0 as u32).min(picture.width() - 1), (part.y0 as u32).min(picture.height() - 1));
    let (pw, ph) = ((part.x1.ceil() as u32).min(picture.width()) - x, (part.y1.ceil() as u32).min(picture.height()) - y);
    if (x, y, pw, ph) == (0, 0, w, h) && picture.dimensions() == (w, h) {
        return picture.clone();
    }
    // The mean of the pixels that fall on each, or between the nearest when there are fewer: a tenth of the time of the
    // crate's filters, which a person waits for at every step of the zoom.
    thumbnail(&*crop_imm(picture, x, y, pw.max(1), ph.max(1)), w, h)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    /// What is kept has a limit in bytes, and the picture asked for longest ago goes first.
    /// Case: `regressions/issue-pictures-not-drawn`.
    #[test]
    fn the_pictures_kept_are_limited_by_their_bytes() {
        let (side, one) = (16, 16 * 16 * 4);
        let mut kept: Kept<u32> = Kept::new(3 * one);
        for key in 0..3 {
            kept.keep(key, RgbaImage::new(side, side));
        }
        assert!(kept.get(0).is_some());
        kept.keep(3, RgbaImage::new(side, side));
        assert_eq!((kept.bytes, kept.images.len()), (3 * one, 3));
        assert!(kept.get(1).is_none() && [0, 2, 3].into_iter().all(|key| kept.get(key).is_some()));
        // One larger than the limit is kept alone, and the same one twice counts once.
        kept.keep(4, RgbaImage::new(side, side * 4));
        kept.keep(4, RgbaImage::new(side, side * 4));
        assert_eq!((kept.bytes, kept.images.len()), (4 * one, 1));
    }

    fn png(picture: &RgbaImage) -> Vec<u8> {
        let mut bytes = Vec::new();
        picture.write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png).unwrap();
        bytes
    }

    /// What is cut from a picture is not drawn: the rest fills its place, near or far.
    #[test]
    fn a_cropped_picture_shows_the_rest_of_it() {
        let bytes = png(&RgbaImage::from_fn(40, 20, |x, _| image::Rgba(if x < 20 { [200, 0, 0, 255] } else { [0, 0, 200, 255] })));
        let clip = Rect { x0: 0.0, y0: 0.0, x1: 100.0, y1: 100.0 };
        let mut pictures = Pictures::default();
        for card in [Rect { x0: 10.0, y0: 10.0, x1: 90.0, y1: 50.0 }, Rect { x0: -3000.0, y0: -3000.0, x1: 3000.0, y1: 3000.0 }] {
            let mut canvas = Canvas::new(100, 100, [255; 4]);
            assert!(pictures.draw(&mut canvas, &bytes, [0.5, 0.0, 0.0, 0.0], card, clip));
            assert!(canvas.px.as_chunks::<4>().0.iter().all(|px| px[0] < 2 || px[0] == 255), "no red is left");
            let blue = canvas.px.as_chunks::<4>().0.iter().filter(|px| px[..3] == [0, 0, 200]).count() as f64;
            let area = card.intersect(clip);
            assert!((blue - (area.x1 - area.x0) * (area.y1 - area.y0)).abs() < 200.0, "{blue}");
        }
    }

    /// A photograph scrolled over the sheet is decoded and scaled once.
    #[test]
    fn a_picture_is_decoded_once_for_all_its_drawings() {
        let bytes = png(&RgbaImage::new(40, 20));
        let mut pictures = Pictures::default();
        let mut canvas = Canvas::new(100, 100, [255; 4]);
        let clip = Rect { x0: 0.0, y0: 0.0, x1: 100.0, y1: 100.0 };
        for y in 0..50 {
            let y0 = f64::from(y);
            assert!(pictures.draw(&mut canvas, &bytes, NO_CROP, Rect { x0: 5.0, y0, x1: 85.0, y1: y0 + 40.0 }, clip));
        }
        assert_eq!((pictures.decoded.images.len(), pictures.scaled.images.len()), (1, 1));
        // Bytes that are not here, and bytes that are no picture.
        for data in [&[][..], b"GIF89a and so on"] {
            assert!(!pictures.draw(&mut canvas, data, NO_CROP, clip, clip));
            assert!(!pictures.draw_in_cell(&mut canvas, data, clip, 1.0));
        }
    }
    /// With more photographs than fit, each is kept smaller: none is decoded again at the next step of the zoom, and one
    /// drawn larger has all its pixels. Case: `regressions/issue-many-photographs-zoom`.
    #[test]
    fn many_photographs_stay_decoded() {
        let bytes: Vec<_> = (0..6u8).map(|n| png(&RgbaImage::from_pixel(2048, 32, image::Rgba([40 * n, 0, 0, 255])))).collect();
        let mut pictures = Pictures { decoded: Kept::new(4 * 2048 * 32 * 4), ..Default::default() };
        let mut canvas = Canvas::new(100, 100, [255; 4]);
        let clip = Rect { x0: 0.0, y0: 0.0, x1: 100.0, y1: 100.0 };
        let wide = |w: f64| Rect { x0: 0.0, y0: 0.0, x1: w, y1: w / 64.0 };
        for data in &bytes {
            assert!(pictures.draw(&mut canvas, data, NO_CROP, wide(640.0), clip));
        }
        let sides = |pictures: &Pictures| -> Vec<u32> {
            bytes.iter().map(|data| pictures.decoded.images.get(&named(data)).map_or(0, |(image, _)| image.width())).collect()
        };
        assert_eq!(sides(&pictures), [1024, 1024, 1024, 2048, 2048, 2048]);
        for data in &bytes {
            assert!(pictures.draw(&mut canvas, data, NO_CROP, wide(960.0), clip));
        }
        assert_eq!(sides(&pictures), [1024, 1024, 1024, 2048, 2048, 2048]);
        assert!(pictures.decoded.bytes <= pictures.decoded.limit);
        assert!(pictures.draw(&mut canvas, &bytes[0], NO_CROP, wide(1600.0), clip));
        assert_eq!(sides(&pictures)[0], 2048);
        // Half of it in the same place needs twice the pixels.
        assert!(pictures.draw(&mut canvas, &bytes[1], [0.5, 0.0, 0.0, 0.0], wide(800.0), clip));
        assert_eq!(sides(&pictures)[1], 2048);
    }

    /// Two pictures of one length that differ at their end only are two pictures.
    /// Case: `regressions/issue-many-photographs-zoom`.
    #[test]
    fn the_end_of_a_picture_tells_it_from_another() {
        for len in [1usize, 63, 64, 100_001, 1_000_003] {
            let one = vec![7u8; len];
            let mut other = one.clone();
            other[len - 1] = 8;
            assert_ne!(named(&one), named(&other), "{len}");
        }
    }
}
