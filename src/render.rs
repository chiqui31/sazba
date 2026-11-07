//! Rendering: a shaped line of glyphs to a coverage mask, the share of each pixel its ink covers.
//!
//! Each glyph's outline is drawn at the type size without hinting, at the exact (fractional)
//! position shaping gives it: nothing is rounded to the pixel grid before the pixels themselves
//! (Photoshop's Smooth anti-aliasing).

use skrifa::instance::{LocationRef, Size};
use skrifa::outline::DrawSettings;
use skrifa::{GlyphId, MetadataProvider};

use crate::curves::Path;
mod raster;

use crate::{Error, Glyph, Instance, Result};
use raster::Area;

/// The largest mask rendered, in pixels: 64 megapixels, a safety limit against absurd sizes.
const MAX_PIXELS: u64 = 64 << 20;

/// The farthest from the origin a mask may reach, in pixels, so its position fits an `i32`.
const MAX_REACH: f64 = (1 << 30) as f64;

/// How much of each pixel of a box the ink covers: the box at (`left`, `top`) in pixels, x
/// rightward and y downward, `width` × `height` pixels, and per pixel row by row from the top, 0
/// (none) to 255 (all).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mask {
    /// The box's left edge.
    pub left: i32,
    /// The box's top edge.
    pub top: i32,
    /// The box's width.
    pub width: u32,
    /// The box's height.
    pub height: u32,
    /// The coverage, `width × height` values.
    pub coverage: Vec<u8>,
}

impl Mask {
    /// The coverage of the pixel whose top left corner is at (`x`, `y`): 0 outside the box.
    pub fn at(&self, x: i32, y: i32) -> u8 {
        let (Ok(col), Ok(row)) = (
            u32::try_from(i64::from(x) - i64::from(self.left)),
            u32::try_from(i64::from(y) - i64::from(self.top)),
        ) else {
            return 0;
        };
        if col >= self.width || row >= self.height {
            return 0;
        }
        let i = u64::from(row) * u64::from(self.width) + u64::from(col);
        usize::try_from(i)
            .ok()
            .and_then(|i| self.coverage.get(i).copied())
            .unwrap_or(0)
    }
}

impl Mask {
    /// The ink in one color: each pixel `color` (RGB), as opaque as the mask covers it.
    pub fn filled(&self, color: [u8; 3]) -> Image {
        let [r, g, b] = color;
        Image {
            left: self.left,
            top: self.top,
            width: self.width,
            height: self.height,
            pixels: self.coverage.iter().flat_map(|&a| [r, g, b, a]).collect(),
        }
    }
}

/// An RGBA image at a position: the box at (`left`, `top`) in pixels, x rightward and y downward,
/// `width` × `height` pixels, and per pixel row by row from the top, red, green, blue and alpha,
/// 0 to 255 each. The color isn't multiplied by the alpha ("straight" alpha).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Image {
    /// The box's left edge.
    pub left: i32,
    /// The box's top edge.
    pub top: i32,
    /// The box's width.
    pub width: u32,
    /// The box's height.
    pub height: u32,
    /// The pixels, `4 × width × height` values.
    pub pixels: Vec<u8>,
}

/// Renders `glyphs`, shaped with `instance`, as one line of type `size` pixels high (one em):
/// the pen starts at `origin`, on the baseline, and moves right by each glyph's advance.
///
/// The mask is the smallest box of whole pixels holding the ink; empty, 0 × 0 at (0, 0), when
/// there is none (spaces only, or no glyphs).
///
/// Fails when `size` or `origin` isn't a finite number, `size` isn't positive, the mask would be
/// over 64 megapixels or reach more than 2³⁰ pixels from (0, 0), or a glyph's outline is damaged.
pub fn render(
    instance: &Instance,
    glyphs: &[Glyph],
    size: f32,
    origin: (f32, f32),
) -> Result<Mask> {
    if !(size.is_finite() && size > 0.0) {
        return Err(Error::Invalid(format!(
            "the type size must be a positive number of pixels, not {size}"
        )));
    }
    if !(origin.0.is_finite() && origin.1.is_finite()) {
        return Err(Error::Invalid(format!(
            "the origin must be finite, not {origin:?}"
        )));
    }
    let px = f64::from(size);
    let mut paths = Vec::new();
    let mut pen = f64::from(origin.0);
    for glyph in glyphs {
        let x = pen + f64::from(glyph.x_offset) * px;
        let y = f64::from(origin.1) - f64::from(glyph.y_offset) * px;
        pen += f64::from(glyph.advance) * px;
        paths.extend(outline(instance, glyph.id, size, (x, y), (1.0, 1.0), 0.0)?);
    }
    let Some(b) = pixel_box(&paths)? else {
        return Ok(Mask {
            left: 0,
            top: 0,
            width: 0,
            height: 0,
            coverage: Vec::new(),
        });
    };
    Ok(Mask {
        left: b.left as i32,
        top: b.top as i32,
        width: b.width as u32,
        height: b.height as u32,
        coverage: cover(&paths, &b)?,
    })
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

/// Paints each group of outlines in its color, the later ones over the earlier:
/// an image of the smallest box of whole pixels holding the ink, empty without ink.
/// Fails as [`render`] does on a box too large.
pub(crate) fn paint(groups: &[([u8; 3], Vec<Path>)]) -> Result<Image> {
    let all: Vec<Path> = groups.iter().flat_map(|(_, p)| p.iter().cloned()).collect();
    let Some(b) = pixel_box(&all)? else {
        return Ok(Image::default());
    };
    // Transparent pixels keep the first color, as a mask filled in one color has it.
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
            "not enough memory for a {} × {} mask",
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
