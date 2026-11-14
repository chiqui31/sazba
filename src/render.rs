//! Rendering: glyph outlines to pixels, each pixel as opaque as the share of it the ink covers.
//!
//! Each glyph's outline is drawn at the type size without hinting, at the exact (fractional)
//! position layout gives it: nothing is rounded to the pixel grid before the pixels themselves
//! (Photoshop's Smooth anti-aliasing).

use skrifa::instance::{LocationRef, Size};
use skrifa::outline::DrawSettings;
use skrifa::{GlyphId, MetadataProvider};

use crate::curves::Path;
mod raster;

use crate::{Error, Instance, Result};
use raster::Area;

/// The largest image rendered, in pixels: 64 megapixels, a safety limit against absurd sizes.
const MAX_PIXELS: u64 = 64 << 20;

/// The farthest from the origin an image may reach, in pixels, so its position fits an `i32`.
const MAX_REACH: f64 = (1 << 30) as f64;

/// An RGBA image: `width` × `height` pixels and, per pixel row by row from the top, red, green,
/// blue and alpha, 0 to 255 each. The color isn't multiplied by the alpha ("straight" alpha).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Image {
    /// Where the image is on the canvas once placed: 0 until then.
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) pixels: Vec<u8>,
}

impl Image {
    /// An image of `width` × `height` pixels from `pixels`, RGBA row by row from the top. Fails
    /// when there aren't `4 × width × height` values.
    pub fn new(width: u32, height: u32, pixels: Vec<u8>) -> Result<Image> {
        if usize::try_from(u64::from(width) * u64::from(height) * 4).ok() != Some(pixels.len()) {
            return Err(Error::Invalid(format!(
                "{} values for a {width} × {height} image, not 4 per pixel",
                pixels.len()
            )));
        }
        Ok(Image {
            left: 0,
            top: 0,
            width,
            height,
            pixels,
        })
    }

    /// The width, in pixels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// The height, in pixels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// The pixels: RGBA, row by row from the top.
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// The image's pixels, taken out of it.
    pub fn into_pixels(self) -> Vec<u8> {
        self.pixels
    }
}

/// Glyph `id`'s outline at `size` pixels to the em, its origin at `at` on the canvas (y down),
/// scaled across and up from the origin by `scale`, and slanted: each point moved right by
/// `slant` times its height above the baseline. `None` for a glyph without one (a space). Fails
/// when the outline is damaged.
pub(crate) fn outline(
    instance: &Instance,
    id: u32,
    size: f32,
    at: (f64, f64),
    scale: (f64, f64),
    slant: f64,
) -> Result<Option<Path>> {
    let face = instance.font().face()?;
    let outlines = face.outline_glyphs();
    let Some(glyph) = outlines.get(GlyphId::new(id)) else {
        return Ok(None);
    };
    let settings = DrawSettings::unhinted(Size::new(size), LocationRef::new(instance.coords()));
    let mut path = Path::default();
    glyph
        .draw(settings, &mut path)
        .map_err(|e| Error::Font(format!("damaged font: glyph {id} can't be drawn: {e}")))?;
    let ((x, y), (sx, sy)) = (at, scale);
    Ok(Some(path.map(|(px, py)| {
        let up = py * sy;
        (x + px * sx + up * slant, y - up)
    })))
}

/// The exact bounds of the ink, `[left, top, right, bottom]` in pixels with y down; `None`
/// without ink.
pub(crate) fn ink(paths: &[Path]) -> Option<[f64; 4]> {
    paths.iter().filter_map(Path::bounds).reduce(|a, b| {
        [
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[2].max(b[2]),
            a[3].max(b[3]),
        ]
    })
}

/// Paints each group of outlines in its color, the later ones over the earlier: an image of the
/// smallest box of whole pixels holding the ink, empty without ink. Fails when the box reaches
/// more than 2³⁰ pixels from (0, 0) or is over 64 megapixels.
pub(crate) fn paint(groups: &[([u8; 3], Vec<Path>)]) -> Result<Image> {
    let all: Vec<Path> = groups.iter().flat_map(|(_, p)| p.iter().cloned()).collect();
    let Some(b) = pixel_box(&all)? else {
        return Ok(Image::default());
    };
    // Transparent pixels take the first color, so that one color fills the whole image.
    let [r, g, bl] = groups.first().map_or([0; 3], |(c, _)| *c);
    let len = b.width * b.height;
    let mut pixels = Vec::new();
    pixels.try_reserve_exact(len * 4).map_err(|_| {
        Error::Invalid(format!(
            "not enough memory for a {} × {} image",
            b.width, b.height
        ))
    })?;
    pixels.extend(std::iter::repeat_n([r, g, bl, 0], len).flatten());
    for (color, paths) in groups {
        let coverage = cover(paths, &b)?;
        for (p, &a) in pixels.chunks_exact_mut(4).zip(&coverage) {
            over(p, *color, a);
        }
    }
    Ok(Image {
        left: b.left as i32,
        top: b.top as i32,
        width: b.width as u32,
        height: b.height as u32,
        pixels,
    })
}

/// `color` at coverage `a` over the straight-alpha pixel `p`.
fn over(p: &mut [u8], color: [u8; 3], a: u8) {
    if a == 0 {
        return;
    }
    let (sa, da) = (f32::from(a) / 255.0, f32::from(p[3]) / 255.0);
    let out = sa + da * (1.0 - sa);
    for c in 0..3 {
        let v = (f32::from(color[c]) * sa + f32::from(p[c]) * da * (1.0 - sa)) / out;
        p[c] = v.round() as u8;
    }
    p[3] = (out * 255.0).round() as u8;
}

/// A box of whole pixels: its top left corner and size.
struct PixelBox {
    left: f64,
    top: f64,
    width: usize,
    height: usize,
}

/// The smallest box of whole pixels holding `paths`' ink; `None` without ink. Fails when it
/// reaches more than 2³⁰ pixels from (0, 0) or is over 64 megapixels.
fn pixel_box(paths: &[Path]) -> Result<Option<PixelBox>> {
    let Some([x0, y0, x1, y1]) = ink(paths) else {
        return Ok(None);
    };
    if ![x0, y0, x1, y1].iter().all(|v| v.abs() < MAX_REACH) {
        return Err(Error::Invalid(format!(
            "the text reaches too far from (0, 0): x {x0:.0} to {x1:.0}, y {y0:.0} to {y1:.0}"
        )));
    }
    let (left, top) = (x0.floor(), y0.floor());
    let (width, height) = ((x1.ceil() - left) as u64, (y1.ceil() - top) as u64);
    if width * height > MAX_PIXELS {
        return Err(Error::Invalid(format!(
            "the text would be {width} × {height} pixels, over the 64-megapixel limit"
        )));
    }
    Ok(Some(PixelBox {
        left,
        top,
        width: width as usize,
        height: height as usize,
    }))
}

/// The coverage of `paths` over box `b`.
fn cover(paths: &[Path], b: &PixelBox) -> Result<Vec<u8>> {
    let Some(mut area) = Area::new(b.width, b.height) else {
        return Err(Error::Invalid(format!(
            "not enough memory for a {} × {} image",
            b.width, b.height
        )));
    };
    for path in paths {
        for segment in path.segments() {
            area.segment(&segment.map(|(x, y)| (x - b.left, y - b.top)));
        }
    }
    Ok(area.coverage())
}
