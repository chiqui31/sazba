//! Rendering: a shaped line of glyphs to a coverage mask, the share of each pixel its ink covers.
//!
//! Each glyph's outline is drawn at the type size without hinting, at the exact (fractional)
//! position shaping gives it: nothing is rounded to the pixel grid before the pixels themselves
//! (Photoshop's Smooth anti-aliasing).

use skrifa::instance::{LocationRef, Size};
use skrifa::outline::DrawSettings;
use skrifa::{GlyphId, MetadataProvider};

use crate::curves::Path;
use crate::raster::Area;
use crate::{Error, Glyph, Instance, Result};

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
    /// The ink in one colour: each pixel `color` (RGB), as opaque as the mask covers it.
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
/// 0 to 255 each. The colour isn't multiplied by the alpha ("straight" alpha).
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
    let placed = place(
        instance,
        glyphs,
        size,
        (f64::from(origin.0), f64::from(origin.1)),
    )?;
    let Some([x0, y0, x1, y1]) = ink(&placed) else {
        return Ok(Mask {
            left: 0,
            top: 0,
            width: 0,
            height: 0,
            coverage: Vec::new(),
        });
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
    let (Ok(w), Ok(h)) = (usize::try_from(width), usize::try_from(height)) else {
        return Err(Error::Invalid(format!(
            "a {width} × {height} mask can't be held"
        )));
    };
    let Some(mut area) = Area::new(w, h) else {
        return Err(Error::Invalid(format!(
            "not enough memory for a {width} × {height} mask"
        )));
    };
    for (path, x, y) in &placed {
        for segment in path.segments() {
            area.segment(&segment.map(|(sx, sy)| (x + sx - left, y - sy - top)));
        }
    }
    Ok(Mask {
        left: left as i32,
        top: top as i32,
        width: width as u32,
        height: height as u32,
        coverage: area.coverage(),
    })
}

/// A glyph's outline in pixels, y up, and where its origin goes, y down.
pub(crate) type Placed = (Path, f64, f64);

/// The outlines of `glyphs` at `size` pixels to the em, the pen starting at `origin`; glyphs
/// without an outline (spaces) are left out. Fails when an outline is damaged.
pub(crate) fn place(
    instance: &Instance,
    glyphs: &[Glyph],
    size: f32,
    origin: (f64, f64),
) -> Result<Vec<Placed>> {
    let face = instance.font().face()?;
    let outlines = face.outline_glyphs();
    let settings = || DrawSettings::unhinted(Size::new(size), LocationRef::new(instance.coords()));
    let px = f64::from(size);
    let mut placed = Vec::new();
    let mut pen = origin.0;
    for glyph in glyphs {
        let x = pen + f64::from(glyph.x_offset) * px;
        let y = origin.1 - f64::from(glyph.y_offset) * px;
        pen += f64::from(glyph.advance) * px;
        let Some(outline) = outlines.get(GlyphId::new(glyph.id)) else {
            continue;
        };
        let mut path = Path::default();
        outline.draw(settings(), &mut path).map_err(|e| {
            Error::Font(format!(
                "damaged font: glyph {} can't be drawn: {e}",
                glyph.id
            ))
        })?;
        placed.push((path, x, y));
    }
    Ok(placed)
}

/// The exact bounds of the ink, `[left, top, right, bottom]` in pixels with y down; `None`
/// without ink.
pub(crate) fn ink(placed: &[Placed]) -> Option<[f64; 4]> {
    placed
        .iter()
        .filter_map(|(path, x, y)| {
            let [l, b, r, t] = path.bounds()?;
            Some([x + l, y - t, x + r, y - b])
        })
        .reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        })
}
