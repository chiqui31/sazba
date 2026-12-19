//! Rendering: glyph outlines to pixels, each pixel as opaque as the share of it the ink covers,
//! or on and off at [`AntiAlias::None`].
//!
//! Each anti-aliasing setting fits type to the pixels by three choices on top of that coverage:
//! whether the font's hints first fit the outline to the pixel grid, where glyph origins go, and
//! whether the outline is grown or its edges given more contrast.

use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, Engine, HintingInstance, HintingOptions, SmoothMode, Target};
use skrifa::raw::types::Tag;
use skrifa::{GlyphId, MetadataProvider};

use crate::curves::Path;
mod raster;

use crate::{Error, Instance, Result};
use raster::{Area, Centers};

/// How much [`AntiAlias::Strong`] grows outlines on every side, in pixels, whatever the size:
/// measured against Photoshop's Strong weight.
const STRONG_GROWTH: f64 = 0.145;

/// The stem width [`AntiAlias::Sharp`]'s darkening assumes, in em: a regular weight's.
const SHARP_STEM: f64 = 0.09;

/// Stem darkening, FreeType's default curve: a stem's width and how much it is darkened, both in
/// pixels, linear between the points and flat outside them.
const DARKENING: [(f64, f64); 4] = [(0.5, 0.4), (1.0, 0.4), (1.667, 0.275), (2.333, 0.0)];

/// How strongly [`AntiAlias::Sharp`] turns a darkening into contrast (see
/// [`AntiAlias::contrast`]).
const SHARP_CONTRAST: f64 = 2.0;

/// How type is fitted to the pixels: Photoshop's anti-aliasing settings, each drawn by current
/// practice in type rendering. Photoshop redraws a type layer when its text is edited, so the
/// settings match its weight and placement rather than every edge pixel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AntiAlias {
    /// Pixels on or off: outlines hinted for monochrome output, origins on whole pixels, a pixel
    /// on when its center is inside, with dropout control.
    None,
    /// Hinted heights and firmer small type: the font's hints for anti-aliased output, which fit
    /// heights only (baselines, x-heights and bars on pixel rows), origins as [`AntiAlias::Crisp`],
    /// and more contrast on the edges of type under 26 pixels.
    Sharp,
    /// The exact shape on a grid: origins on quarter pixels across and whole pixels down, so
    /// baselines and recurring letters meet the pixels alike.
    Crisp,
    /// The exact shape, heavier: outlines grown 0.145 pixels on every side.
    Strong,
    /// The exact shape, where layout puts it.
    #[default]
    Smooth,
}

impl AntiAlias {
    /// What the font's hints are run for, when the setting hints.
    fn hinting(self) -> Option<Target> {
        match self {
            AntiAlias::None => Some(Target::Mono),
            AntiAlias::Sharp => Some(Target::Smooth {
                mode: SmoothMode::Normal,
                symmetric_rendering: true,
                preserve_linear_metrics: true,
            }),
            _ => None,
        }
    }

    /// Where a glyph origin at (`x`, `y`) on the canvas goes: free at Smooth and Strong, on
    /// quarter pixels across and whole pixels down at Crisp and Sharp, on whole pixels at None.
    /// Each glyph rounds from its own position, so a line keeps its length.
    pub(crate) fn snap(self, (x, y): (f64, f64)) -> (f64, f64) {
        let steps = match self {
            AntiAlias::Smooth | AntiAlias::Strong => return (x, y),
            AntiAlias::Crisp | AntiAlias::Sharp => 4.0,
            AntiAlias::None => 1.0,
        };
        ((x * steps).round() / steps, y.round())
    }

    /// How much outlines grow on every side, in pixels.
    pub(crate) fn growth(self) -> f64 {
        if self == AntiAlias::Strong {
            STRONG_GROWTH
        } else {
            0.0
        }
    }

    /// The exponent on the coverage of type `size` pixels high: 1 but at Sharp, which darkens
    /// small type through contrast rather than growth. Coverage `c` becomes `c^k`, with
    /// k = 1 / (1 + 2d), `d` the darkening of a 0.09-em stem: partly covered pixels darken, full
    /// and empty ones stay as they are, so hinted stems keep clean edges. 1 from 26 pixels up.
    pub(crate) fn contrast(self, size: f64) -> f32 {
        if self != AntiAlias::Sharp {
            return 1.0;
        }
        (1.0 / (1.0 + SHARP_CONTRAST * darkening(SHARP_STEM * size))) as f32
    }

    /// Whether pixels are on or off rather than covered.
    pub(crate) fn bilevel(self) -> bool {
        self == AntiAlias::None
    }

    /// The font's hints at `size` pixels to the em, for the setting's output; `None` when the
    /// setting doesn't hint or the font can't be hinted (then it is drawn as designed).
    pub(crate) fn hinter(self, instance: &Instance, size: f64) -> Option<HintingInstance> {
        let target = self.hinting()?;
        let face = instance.font().face().ok()?;
        // Monochrome output runs the font's own instructions only: a font without them is drawn
        // as designed. Sharp takes the automatic hinter for a TrueType font without a font
        // program (one with a `prep` table alone has no instructions to speak of).
        let unhinted = face.table_data(Tag::new(b"glyf")).is_some()
            && face.table_data(Tag::new(b"fpgm")).is_none();
        let engine = match target {
            Target::Mono => Engine::Interpreter,
            _ if unhinted => Engine::Auto(None),
            _ => Engine::AutoFallback,
        };
        let options = HintingOptions { engine, target };
        let location = LocationRef::new(instance.coords());
        HintingInstance::new(
            &face.outline_glyphs(),
            Size::new(size as f32),
            location,
            options,
        )
        .ok()
    }
}

/// How much a stem `stem` pixels wide is darkened, in pixels ([`DARKENING`]).
fn darkening(stem: f64) -> f64 {
    let first = DARKENING[0];
    if stem <= first.0 {
        return first.1;
    }
    DARKENING
        .windows(2)
        .find(|w| stem <= w[1].0)
        .map_or(0.0, |w| {
            w[0].1 + (w[1].1 - w[0].1) * (stem - w[0].0) / (w[1].0 - w[0].0)
        })
}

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

    /// The column of the canvas its left edge is on, once placed: 0 until then. A layer's
    /// pixels are placed (see [`Document::layer_pixels`]).
    ///
    /// [`Document::layer_pixels`]: crate::Document::layer_pixels
    pub fn left(&self) -> i32 {
        self.left
    }

    /// The row of the canvas its top edge is on, once placed: 0 until then.
    pub fn top(&self) -> i32 {
        self.top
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

/// Where and how a glyph is drawn on the canvas (y down).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Placement {
    /// Its origin.
    pub(crate) at: (f64, f64),
    /// How much it is scaled across and up from its origin.
    pub(crate) scale: (f64, f64),
    /// How far each point moves right, times its height above the baseline.
    pub(crate) slant: f64,
    /// Whether it is turned 90° clockwise about its origin: its baseline runs down, its top
    /// points right.
    pub(crate) turned: bool,
}

/// Glyph `id`'s outline at `size` pixels to the em, drawn as `placement` says. With `hinter`,
/// the font's hints at the glyph's height on the canvas (`size` times the vertical scale) fit it
/// to the pixels first; the horizontal scale and the slant come after. `None` for a glyph
/// without one (a space). Fails when the outline is damaged.
pub(crate) fn outline(
    instance: &Instance,
    id: u32,
    size: f32,
    placement: Placement,
    hinter: Option<&HintingInstance>,
) -> Result<Option<Path>> {
    let Placement {
        at,
        scale,
        slant,
        turned,
    } = placement;
    let face = instance.font().face()?;
    let outlines = face.outline_glyphs();
    let Some(glyph) = outlines.get(GlyphId::new(id)) else {
        return Ok(None);
    };
    let ((x, y), (sx, sy)) = (at, scale);
    let mut path = Path::default();
    let drawn = match hinter {
        // Hinted at the height on the canvas: only the horizontal scale is left to apply.
        Some(h)
            if sy > 0.0
                && glyph
                    .draw(DrawSettings::hinted(h, false), &mut path)
                    .is_ok() =>
        {
            Some((sx / sy, 1.0))
        }
        _ => None,
    };
    let (kx, ky) = match drawn {
        Some(k) => k,
        None => {
            path = Path::default();
            let location = LocationRef::new(instance.coords());
            glyph
                .draw(DrawSettings::unhinted(Size::new(size), location), &mut path)
                .map_err(|e| {
                    Error::Font(format!("damaged font: glyph {id} can't be drawn: {e}"))
                })?;
            (sx, sy)
        }
    };
    Ok(Some(path.map(|(px, py)| {
        let up = py * ky;
        let along = px * kx + up * slant;
        if turned {
            (x + up, y + along)
        } else {
            (x + along, y - up)
        }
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

/// Outlines painted together: their color, and the exponent on their coverage (see
/// [`AntiAlias::contrast`]).
pub(crate) struct Group {
    pub(crate) color: [u8; 3],
    pub(crate) contrast: f32,
    pub(crate) paths: Vec<Path>,
}

/// Paints each group of outlines in its color, the later ones over the earlier, with area
/// coverage, or on and off when `bilevel`: an image of the smallest box of whole pixels holding
/// the ink (holding pixels that are on, when bilevel), empty without ink. Fails when the box
/// reaches more than 2³⁰ pixels from (0, 0) or is over 64 megapixels.
pub(crate) fn paint(groups: &[Group], bilevel: bool) -> Result<Image> {
    let all: Vec<Path> = groups
        .iter()
        .flat_map(|g| g.paths.iter().cloned())
        .collect();
    let Some(b) = pixel_box(&all)? else {
        return Ok(Image::default());
    };
    // Transparent pixels take the first color, so that one color fills the whole image.
    let [r, g, bl] = groups.first().map_or([0; 3], |g| g.color);
    let len = b.width * b.height;
    let mut pixels = Vec::new();
    pixels.try_reserve_exact(len * 4).map_err(|_| {
        Error::Invalid(format!(
            "not enough memory for a {} × {} image",
            b.width, b.height
        ))
    })?;
    pixels.extend(std::iter::repeat_n([r, g, bl, 0], len).flatten());
    for group in groups {
        let coverage = cover(&group.paths, &b, bilevel)?;
        // The contrast as a table over the 256 levels of coverage.
        let table: Vec<u8> = (0..=255u8)
            .map(|c| {
                let v = (f32::from(c) / 255.0).powf(group.contrast);
                (v * 255.0).round() as u8
            })
            .collect();
        for (p, &a) in pixels.chunks_exact_mut(4).zip(&coverage) {
            over(p, group.color, table[usize::from(a)]);
        }
    }
    let image = Image {
        left: b.left as i32,
        top: b.top as i32,
        width: b.width as u32,
        height: b.height as u32,
        pixels,
    };
    // A bilevel edge can hold ink and no pixel that is on.
    Ok(if bilevel { trimmed(image) } else { image })
}

/// `image` without its fully transparent rows and columns around the rest; empty when nothing
/// is left.
fn trimmed(image: Image) -> Image {
    let (w, h) = (image.width as usize, image.height as usize);
    let opaque = |x: usize, y: usize| image.pixels[(y * w + x) * 4 + 3] != 0;
    let rows: Vec<usize> = (0..h).filter(|&y| (0..w).any(|x| opaque(x, y))).collect();
    let columns: Vec<usize> = (0..w).filter(|&x| (0..h).any(|y| opaque(x, y))).collect();
    let (Some(&top), Some(&bottom), Some(&left), Some(&right)) =
        (rows.first(), rows.last(), columns.first(), columns.last())
    else {
        return Image::default();
    };
    if (top, bottom, left, right) == (0, h - 1, 0, w - 1) {
        return image;
    }
    let width = right - left + 1;
    let pixels = (top..=bottom)
        .flat_map(|y| {
            image.pixels[(y * w + left) * 4..(y * w + left + width) * 4]
                .iter()
                .copied()
        })
        .collect();
    Image {
        left: image.left + left as i32,
        top: image.top + top as i32,
        width: width as u32,
        height: (bottom - top + 1) as u32,
        pixels,
    }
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

/// The coverage of `paths` over box `b`: by area, or on and off when `bilevel`.
fn cover(paths: &[Path], b: &PixelBox, bilevel: bool) -> Result<Vec<u8>> {
    let memory = || {
        Error::Invalid(format!(
            "not enough memory for a {} × {} image",
            b.width, b.height
        ))
    };
    let segments = paths
        .iter()
        .flat_map(|p| p.segments())
        .map(|s| s.map(|(x, y)| (x - b.left, y - b.top)));
    if bilevel {
        let mut centers = Centers::new(b.width, b.height).ok_or_else(memory)?;
        segments.for_each(|s| centers.segment(&s));
        Ok(centers.coverage())
    } else {
        let mut area = Area::new(b.width, b.height).ok_or_else(memory)?;
        segments.for_each(|s| area.segment(&s));
        Ok(area.coverage())
    }
}
