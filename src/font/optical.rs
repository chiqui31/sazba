//! Optical kerning: a pair's spacing measured from its glyphs' outlines, in place of the font's
//! kerning pairs.
//!
//! * **White space.** Each glyph's white space is sampled on both sides, row by row from 0.3 em
//!   below the baseline to 1 em above it.
//! * **Open shapes.** The open sides of `T`, `L` or `A` are closed by limiting how fast white
//!   space may open from one row to the next, and how deep it may reach.
//! * **The pair.** It is spaced so that the geometric mean of its white space, over the heights
//!   both glyphs occupy, matches the font's `oo` pair (lowercase) or `OO` pair (capitals), less
//!   a share of their side bearings, which is then added back. The inks never overlap.
//! * **Size.** Small type is set looser, large type tighter.
//!
//! Chinese, Japanese and Korean have no case: a pair of them is measured against `OO`, with its
//! own closing and constants, and kept apart by the nearest ink at any height, not only on the
//! same row. A pair with Latin punctuation on one side is kerned as Latin.

use skrifa::instance::{LocationRef, Size};
use skrifa::outline::DrawSettings;
use skrifa::raw::FontRef;
use skrifa::{GlyphId, MetadataProvider};

use super::Instance;
use crate::curves::{Path, Point};

/// Row height, in em.
const ROW: f32 = 0.02;
/// Bottom of the sampled area, in em above the baseline.
const BOTTOM: f32 = -0.3;
/// Number of rows: from [`BOTTOM`] to 1 em above the baseline.
const ROWS: usize = 65;
/// How fast white space may open within a glyph's ink, in em per em of height.
const OPEN_INSIDE: f32 = 1.4;
/// How fast white space may open above and below a glyph's ink, in em per em of height.
const OPEN_OUTSIDE: f32 = 0.2;
/// White space deeper than this past a side's closest point is ignored, in em.
const MAX_DEPTH: f32 = 0.4;
/// Smallest height a pair is measured over, in em.
const MIN_BAND: f32 = 0.45;
/// The target white space is the reference pair's, less this share of its side bearings.
const TARGET_INSET: f32 = 1.15;
/// Share of the optical correction applied at 12 px.
const STRENGTH: f32 = 0.47;
/// Change of [`STRENGTH`] per unit of ln(size / 12).
const STRENGTH_PER_LOG_SIZE: f32 = 0.038;
/// Share of the reference pair's side bearings added back.
const BEARING_SHARE: f32 = 0.50;
/// Extra spacing below 12 px, in em per unit of ln(12 / size).
const LOOSEN_SMALL: f32 = 0.03;
/// Tighter spacing above 12 px, in em per unit of ln(size / 12).
const TIGHTEN_LARGE: f32 = 0.007;
/// Chinese, Japanese and Korean pairs: [`OPEN_INSIDE`].
const CJK_OPEN_INSIDE: f32 = 10.0;
/// Chinese, Japanese and Korean pairs: [`OPEN_OUTSIDE`].
const CJK_OPEN_OUTSIDE: f32 = 0.8;
/// Chinese, Japanese and Korean pairs: [`MAX_DEPTH`].
const CJK_MAX_DEPTH: f32 = 0.7;
/// Chinese, Japanese and Korean pairs: [`MIN_BAND`].
const CJK_MIN_BAND: f32 = 0.8;
/// Chinese, Japanese and Korean pairs: [`TARGET_INSET`].
const CJK_TARGET_INSET: f32 = 1.3;
/// Chinese, Japanese and Korean pairs: [`BEARING_SHARE`].
const CJK_BEARING_SHARE: f32 = 0.5;
/// Chinese, Japanese and Korean pairs: ink rows `d` apart count as `d` times this farther apart.
const CJK_CLEARANCE_SLOPE: f32 = 0.8;
/// Rows searched above and below for that clearance.
const CJK_CLEARANCE_REACH: usize = 30;
/// The most faces a cache keeps; past it, it starts again.
const MAX_FACES: usize = 64;

/// White space per row, in em; infinite where the glyph has no ink.
type Rows = [f32; ROWS];

/// The closing of open shapes: how deep white space may reach past a side's closest point, and
/// how fast it may open within the ink and beyond it, in em per em of height.
type Closing = (f32, f32, f32);

const LATIN: Closing = (MAX_DEPTH, OPEN_INSIDE, OPEN_OUTSIDE);
const CJK: Closing = (CJK_MAX_DEPTH, CJK_OPEN_INSIDE, CJK_OPEN_OUTSIDE);

/// What a character is, for the reference pair and the measured height.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Class {
    /// An uppercase letter or a digit.
    capital: bool,
    /// A lowercase letter.
    lowercase: bool,
    /// A Chinese, Japanese or Korean character.
    cjk: bool,
}

/// Whether `c` is in a Chinese, Japanese or Korean block: Hangul, the CJK radicals, symbols and
/// punctuation, kana, the ideographs, and the compatibility and full-width forms.
fn is_cjk(c: char) -> bool {
    matches!(
        u32::from(c),
        0x1100..=0x11FF
            | 0x2E80..=0x2FDF
            | 0x2FF0..=0x303F
            | 0x3040..=0x31FF
            | 0x3200..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xA960..=0xA97F
            | 0xAC00..=0xD7FF
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE4F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
    )
}

/// One glyph's white space.
#[derive(Clone, Debug)]
struct Glyph {
    /// White space left of the ink, from the origin.
    left: Rows,
    /// White space right of the ink, up to the advance.
    right: Rows,
    /// [`Glyph::left`] and [`Glyph::right`] with open shapes closed.
    left_closed: Rows,
    right_closed: Rows,
    /// The same, closed for Chinese, Japanese and Korean pairs.
    left_cjk: Rows,
    right_cjk: Rows,
    /// The lowest and highest rows with ink.
    first: usize,
    last: usize,
}

impl Glyph {
    /// The white space of `left` and `right`, sides of a glyph with ink from row `first` to
    /// `last`.
    fn new(left: Rows, right: Rows, first: usize, last: usize) -> Glyph {
        Glyph {
            left_closed: close(&left, first, last, LATIN),
            right_closed: close(&right, first, last, LATIN),
            left_cjk: close(&left, first, last, CJK),
            right_cjk: close(&right, first, last, CJK),
            left,
            right,
            first,
            last,
        }
    }

    /// Reads glyph `id` of `face` at `location`. `None` when it has no ink or can't be drawn.
    fn read(face: &FontRef<'_>, location: LocationRef<'_>, upem: f32, id: u32) -> Option<Glyph> {
        let id = GlyphId::new(id);
        let mut path = Path::default();
        face.outline_glyphs()
            .get(id)?
            .draw(
                DrawSettings::unhinted(Size::unscaled(), location),
                &mut path,
            )
            .ok()?;
        let advance = face
            .glyph_metrics(Size::unscaled(), location)
            .advance_width(id)
            .unwrap_or(0.0)
            / upem;
        let mut chords: Vec<(Point, Point)> = Vec::new();
        for segment in path.segments() {
            segment.flatten(f64::from(upem) / 2000.0, |a, b| chords.push((a, b)));
        }
        let (mut left, mut right) = ([f32::INFINITY; ROWS], [f32::INFINITY; ROWS]);
        for (i, (l, r)) in left.iter_mut().zip(right.iter_mut()).enumerate() {
            // The ink's left and right edges at the row's middle.
            let y = f64::from((BOTTOM + (i as f32 + 0.5) * ROW) * upem);
            let (mut x0, mut x1) = (f64::INFINITY, f64::NEG_INFINITY);
            for &((ax, ay), (bx, by)) in &chords {
                if (ay <= y) != (by <= y) {
                    let x = ax + (y - ay) / (by - ay) * (bx - ax);
                    x0 = x0.min(x);
                    x1 = x1.max(x);
                }
            }
            if x0 <= x1 {
                *l = x0 as f32 / upem;
                *r = advance - x1 as f32 / upem;
            }
        }
        let first = left.iter().position(|v| v.is_finite())?;
        let last = left.iter().rposition(|v| v.is_finite())?;
        Some(Glyph::new(left, right, first, last))
    }

    /// The side bearings of the ink box, left plus right.
    fn bearings(&self) -> f32 {
        let min = |p: &Rows| p.iter().copied().fold(f32::INFINITY, f32::min);
        min(&self.left) + min(&self.right)
    }
}

/// `side` with open shapes closed: white space is cut `depth` past the side's closest point, then
/// may open by at most `inside` per em of height within the ink (rows `first` to `last`) and
/// `outside` beyond it.
fn close(side: &Rows, first: usize, last: usize, (depth, inside, outside): Closing) -> Rows {
    let closest = side.iter().copied().fold(f32::INFINITY, f32::min);
    let mut p = side.map(|v| v.min(closest + depth));
    let step = |i: usize| {
        if (first..=last).contains(&i) {
            inside * ROW
        } else {
            outside * ROW
        }
    };
    for i in 1..ROWS {
        p[i] = p[i].min(p[i - 1] + step(i));
    }
    for i in (0..ROWS - 1).rev() {
        p[i] = p[i].min(p[i + 1] + step(i));
    }
    p
}

/// The geometric mean of the white space between `a` (left) and `b` (right), over the rows both
/// occupy, widened to [`MIN_BAND`] ([`CJK_MIN_BAND`]), from the baseline up to row `top`.
fn mean_gap(a: &Glyph, b: &Glyph, top: usize, cjk: bool) -> f32 {
    let (mut lo, mut hi) = (a.first.max(b.first) as f32, a.last.min(b.last) as f32);
    let band = (if cjk { CJK_MIN_BAND } else { MIN_BAND } / ROW).round();
    if hi - lo + 1.0 < band {
        let mid = (lo + hi) / 2.0;
        (lo, hi) = ((mid - band / 2.0).floor(), (mid + band / 2.0).ceil());
    }
    let lo = lo.max(base_row() as f32) as usize;
    let hi = (hi.max(0.0) as usize).min(top);
    if hi < lo {
        return 0.0;
    }
    let (right, left) = if cjk {
        (&a.right_cjk, &b.left_cjk)
    } else {
        (&a.right_closed, &b.left_closed)
    };
    let sum: f32 = (lo..=hi).map(|i| (right[i] + left[i]).max(1e-4).ln()).sum();
    (sum / (hi - lo + 1) as f32).exp()
}

/// The narrowest white space between the inks of `a` and `b`, neighboring rows included.
fn closest(a: &Glyph, b: &Glyph) -> f32 {
    let mut m = f32::INFINITY;
    for i in 0..ROWS {
        m = m.min(a.right[i] + b.left[i]);
        if i + 1 < ROWS {
            m = m
                .min(a.right[i + 1] + b.left[i])
                .min(a.right[i] + b.left[i + 1]);
        }
    }
    m
}

/// The nearest approach of the inks of `a` and `b`, rows `d` apart counted
/// [`CJK_CLEARANCE_SLOPE`] times `d` farther: the clearance of Chinese, Japanese and Korean
/// pairs, whose closest points are often at different heights (a bracket's corner, a voicing
/// mark).
fn clearance(a: &Glyph, b: &Glyph) -> f32 {
    let mut m = f32::INFINITY;
    for i in 0..ROWS {
        let rows = i.saturating_sub(CJK_CLEARANCE_REACH)..(i + CJK_CLEARANCE_REACH + 1).min(ROWS);
        for j in rows {
            m = m.min(a.right[i] + b.left[j] + CJK_CLEARANCE_SLOPE * i.abs_diff(j) as f32 * ROW);
        }
    }
    m
}

/// The row of the baseline.
fn base_row() -> usize {
    (-BOTTOM / ROW).round() as usize
}

/// The row at height `y`, in em.
fn row_of(y: f32) -> usize {
    ((y - BOTTOM) / ROW).floor().clamp(0.0, (ROWS - 1) as f32) as usize
}

/// How much a pair's measured spacing changes with its size, `size_px`: the share of the
/// correction applied, and the spacing added, in em.
fn size_terms(size_px: f32) -> (f32, f32) {
    let ls = (size_px.max(0.1) / 12.0).ln();
    let strength = STRENGTH + STRENGTH_PER_LOG_SIZE * ls;
    let added = if ls < 0.0 {
        -LOOSEN_SMALL * ls
    } else {
        -TIGHTEN_LARGE * ls
    };
    (strength, added)
}

/// A face's reference pairs, the class of its glyphs and the glyphs read so far.
#[derive(Debug)]
struct Face {
    /// The top row of the lowercase zone: the top of `x`.
    x_top: usize,
    /// The top row of the capital zone: the top of `H`.
    cap_top: usize,
    /// The mean white space of `oo`, and its side bearings.
    lowercase: (f32, f32),
    /// The mean white space of `OO`, and its side bearings.
    capital: (f32, f32),
    /// The class of each glyph a character maps to, when it has one.
    classes: Vec<(u32, Class)>,
    /// The glyphs read so far (`None`: no ink).
    glyphs: Vec<(u32, Option<Glyph>)>,
}

impl Face {
    /// Reads a face's reference glyphs. `None` without `o` or `O`.
    fn read(face: &FontRef<'_>, location: LocationRef<'_>, upem: f32) -> Option<Face> {
        let charmap = face.charmap();
        let glyph = |c: char| {
            let id = charmap.map(c).map(GlyphId::to_u32).filter(|g| *g > 0)?;
            Glyph::read(face, location, upem, id)
        };
        let x_top = glyph('x').map_or(row_of(0.5), |g| g.last);
        let cap_top = glyph('H').map_or(row_of(0.7), |g| g.last);
        let (o, cap_o) = match (glyph('o'), glyph('O')) {
            (Some(o), Some(c)) => (o, c),
            (Some(o), None) => (o.clone(), o),
            (None, Some(c)) => (c.clone(), c),
            (None, None) => return None,
        };
        let reference = |g: &Glyph, top: usize| (mean_gap(g, g, top, false), g.bearings());
        let mut classes: Vec<(u32, Class)> = charmap
            .mappings()
            .filter_map(|(c, g)| {
                let c = char::from_u32(c)?;
                let class = Class {
                    capital: c.is_uppercase() || c.is_ascii_digit(),
                    lowercase: c.is_lowercase(),
                    cjk: is_cjk(c),
                };
                (class != Class::default()).then_some((g.to_u32(), class))
            })
            .collect();
        classes.sort_by_key(|&(g, _)| g);
        classes.dedup_by_key(|&mut (g, _)| g);
        Some(Face {
            x_top,
            cap_top,
            lowercase: reference(&o, x_top),
            capital: reference(&cap_o, cap_top),
            classes,
            glyphs: Vec::new(),
        })
    }

    /// The class of glyph `id`.
    fn class(&self, id: u32) -> Class {
        self.classes
            .binary_search_by_key(&id, |&(g, _)| g)
            .ok()
            .and_then(|i| self.classes.get(i))
            .map_or(Class::default(), |&(_, c)| c)
    }

    /// Glyph `id`, read on first use.
    fn glyph(
        &mut self,
        face: &FontRef<'_>,
        location: LocationRef<'_>,
        upem: f32,
        id: u32,
    ) -> Option<Glyph> {
        if let Some((_, g)) = self.glyphs.iter().find(|(g, _)| *g == id) {
            return g.clone();
        }
        let g = Glyph::read(face, location, upem, id);
        self.glyphs.push((id, g.clone()));
        g
    }

    /// The kerning of `l` and `r`, of classes `lc` and `rc`, at `size_px`, in em.
    fn kern(&self, l: &Glyph, r: &Glyph, lc: Class, rc: Class, size_px: f32) -> f32 {
        let lowercase = lc.lowercase || rc.lowercase;
        let capital = lc.capital || rc.capital;
        let (strength, added) = size_terms(size_px);
        // Both sides Chinese, Japanese or Korean, and neither a Latin letter.
        if !lowercase && !capital && lc.cjk && rc.cjk {
            let (gap, bearings) = self.capital;
            let mut correction =
                gap - CJK_TARGET_INSET * bearings - mean_gap(l, r, self.cap_top, true);
            let clear = clearance(l, r);
            if clear.is_finite() {
                correction = correction.max(-clear);
            }
            return strength * correction + CJK_BEARING_SHARE * bearings + added;
        }
        // The reference pair (mean white space and bearings) and the top of the measured zone.
        let ((gap, bearings), top) = match (lowercase, capital) {
            (true, true) => (
                (
                    (self.lowercase.0 + self.capital.0) / 2.0,
                    (self.lowercase.1 + self.capital.1) / 2.0,
                ),
                self.x_top,
            ),
            (true, false) => (self.lowercase, self.x_top),
            (false, true) => (self.capital, self.cap_top),
            (false, false) => (self.lowercase, self.cap_top),
        };
        let mut correction = gap - TARGET_INSET * bearings - mean_gap(l, r, top, false);
        // The inks never overlap.
        let closest = closest(l, r);
        if closest.is_finite() {
            correction = correction.max(-closest);
        }
        strength * correction + BEARING_SHARE * bearings + added
    }
}

/// The optical data of the faces one layer uses, read as they are needed.
#[derive(Debug, Default)]
pub(crate) struct Optical {
    /// Each face read so far, `None` when it has no `o` or `O` to measure against.
    faces: Vec<(Instance, Option<Face>)>,
}

impl Optical {
    /// The optical kerning of glyphs `left` and `right` of `instance` at `size_px`, in em: the
    /// pair's whole kerning, in place of the font's. `None` when a glyph has no ink, or the face
    /// has no `o` or `O` to measure against.
    pub(crate) fn pair(
        &mut self,
        instance: &Instance,
        left: u32,
        right: u32,
        size_px: f32,
    ) -> Option<f32> {
        let font = instance.font().face().ok()?;
        let location = LocationRef::new(instance.coords());
        let upem = f32::from(instance.font().units_per_em());
        let i = match self.faces.iter().position(|(f, _)| f == instance) {
            Some(i) => i,
            None => {
                if self.faces.len() >= MAX_FACES {
                    self.faces.clear();
                }
                let face = Face::read(&font, location, upem);
                self.faces.push((instance.clone(), face));
                self.faces.len() - 1
            }
        };
        let face = self.faces.get_mut(i)?.1.as_mut()?;
        let l = face.glyph(&font, location, upem, left)?;
        let r = face.glyph(&font, location, upem, right)?;
        let kern = face.kern(&l, &r, face.class(left), face.class(right), size_px);
        kern.is_finite().then_some(kern)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn noto() -> Instance {
        let path = format!(
            "{}/tests/fonts/NotoSans-Regular.ttf",
            env!("CARGO_MANIFEST_DIR")
        );
        crate::Font::from_file(path, 0).unwrap().default_instance()
    }

    fn glyph(instance: &Instance, c: char) -> u32 {
        let face = instance.font().face().unwrap();
        face.charmap().map(c).unwrap().to_u32()
    }

    /// The pairs of a sample line: capitals, lowercase, digits and mixed pairs; round, straight
    /// and diagonal.
    const SAMPLE: &str = "HHOOHnnoonvAVTAToTyLTWaYoPAFAVaxyrnilHIOHnHoxoxcdbpkkwwAAVVff1471LYTeKOn\
                          HeHaHsHtHgHzHkHxHvHwrst";
    /// The pairs drawn as a ligature (`Vf`, `ff`, `f1`), which have no reference.
    const LIGATURE: std::ops::Range<usize> = 58..61;
    /// The optical kerning of the adjacent pairs of `SAMPLE` in Noto Sans, by size in pixels, in
    /// 1/1000 em, as read from PSD files saved by Photoshop (0 for the [`LIGATURE`] pairs).
    #[rustfmt::skip]
    const REFERENCE: [(f32, [i32; 94]); 5] = [
        (12.0, [
            -8, -4, 0, -4, -8, -7, -4, 0, -4, -6, -13, -41, 54, -55, -56, -75, -74, -59, 10, -68,
            48, -27, -54, -59, -4, -49, 12, -16, -41, -30, 6, 41, 13, 5, -8, -8, -7, -6, -16, -4,
            -8, -6, -4, -21, -24, -21, -21, -7, -8, -3, -3, 8, 38, 44, -6, 60, -41, 57, 0, 0, 0,
            -57, -23, -23, -67, -70, 53, -75, -2, -33, 0, -6, -4, -2, -9, -6, -3, -6, 1, -1, -3, -7,
            -11, -10, -8, 5, 0, 1, 9, 10, 3, 7, 15, 19,
        ]),
        (24.0, [
            -12, -9, -5, -8, -13, -12, -9, -4, -9, -10, -18, -46, 50, -61, -62, -81, -80, -65, 5,
            -74, 44, -32, -59, -64, -8, -55, 8, -21, -46, -35, 1, 37, 8, 1, -12, -12, -12, -10, -21,
            -8, -13, -11, -9, -26, -29, -26, -26, -12, -13, -8, -8, 4, 34, 41, -11, 57, -46, 54, 0,
            0, 0, -63, -28, -28, -73, -77, 49, -81, -7, -38, -4, -11, -9, -7, -14, -10, -7, -11, -4,
            -6, -8, -12, -16, -14, -13, 1, -5, -4, 4, 5, -1, 3, 10, 15,
        ]),
        (36.0, [
            -17, -14, -9, -13, -18, -16, -13, -9, -13, -15, -23, -52, 47, -67, -67, -87, -86, -71,
            1, -80, 41, -37, -65, -70, -13, -60, 3, -25, -52, -40, -3, 33, 4, -4, -17, -17, -17,
            -15, -26, -13, -18, -16, -14, -30, -34, -30, -30, -17, -17, -12, -12, 0, 30, 37, -15,
            54, -52, 50, 0, 0, 0, -69, -33, -33, -79, -83, 45, -87, -11, -44, -9, -16, -14, -11,
            -18, -15, -12, -15, -8, -10, -12, -17, -20, -19, -18, -3, -9, -8, 0, 1, -6, -1, 6, 11,
        ]),
        (50.0, [
            -23, -19, -14, -18, -23, -21, -18, -14, -18, -20, -28, -58, 43, -73, -74, -94, -92, -77,
            -4, -87, 37, -43, -71, -76, -18, -66, -2, -31, -58, -46, -8, 30, 0, -8, -22, -22, -22,
            -20, -31, -18, -23, -21, -19, -36, -39, -36, -36, -22, -22, -17, -17, -5, 26, 33, -20,
            50, -58, 46, 0, 0, 0, -75, -39, -38, -85, -89, 42, -94, -16, -49, -14, -21, -19, -16,
            -23, -20, -17, -20, -13, -15, -17, -22, -25, -24, -23, -8, -14, -13, -5, -4, -11, -6, 2,
            6,
        ]),
        (100.0, [
            -31, -27, -22, -26, -31, -29, -26, -21, -25, -28, -36, -67, 37, -83, -84, -104, -103,
            -87, -11, -97, 31, -52, -81, -86, -26, -76, -9, -39, -67, -54, -15, 24, -7, -15, -30,
            -29, -30, -28, -40, -26, -31, -29, -27, -44, -48, -44, -44, -29, -30, -24, -25, -12, 20,
            27, -28, 44, -67, 40, 0, 0, 0, -85, -48, -47, -96, -100, 35, -104, -24, -59, -21, -29,
            -27, -24, -31, -28, -24, -28, -21, -23, -25, -30, -33, -32, -31, -16, -22, -21, -12,
            -11, -18, -13, -5, -1,
        ]),
    ];

    #[test]
    fn optical_kerning_is_within_5_thousandths_of_an_em_of_photoshops() {
        let font = noto();
        let chars: Vec<char> = SAMPLE.chars().collect();
        let mut optical = Optical::default();
        for (size, reference) in REFERENCE {
            let pairs: Vec<(f32, i32)> = chars
                .windows(2)
                .zip(reference)
                .enumerate()
                .filter(|(i, _)| !LIGATURE.contains(i))
                .map(|(_, (w, r))| {
                    let (a, b) = (glyph(&font, w[0]), glyph(&font, w[1]));
                    (optical.pair(&font, a, b, size).unwrap() * 1000.0, r)
                })
                .collect();
            let squares: f64 = pairs
                .iter()
                .map(|(ours, r)| f64::from(ours - *r as f32).powi(2))
                .sum();
            let rms = (squares / pairs.len() as f64).sqrt();
            assert!(rms < 5.0, "{size} px: {rms}");
        }
    }

    #[test]
    fn small_type_is_looser_than_large_type() {
        let font = noto();
        let (w, a) = (glyph(&font, 'W'), glyph(&font, 'a'));
        let mut optical = Optical::default();
        let mut at = |size: f32| optical.pair(&font, w, a, size).unwrap();
        let (small, medium, large) = (at(6.0), at(24.0), at(100.0));
        assert!(small > medium && medium > large, "{small} {medium} {large}");
    }

    #[test]
    fn inks_never_overlap() {
        // `rv` nearly touch as designed: they open, not close.
        let font = noto();
        let mut optical = Optical::default();
        let (r, v) = (glyph(&font, 'r'), glyph(&font, 'v'));
        assert!(optical.pair(&font, r, v, 100.0).unwrap() > 0.0);
    }

    #[test]
    fn a_glyph_without_ink_has_no_optical_kerning() {
        let font = noto();
        let mut optical = Optical::default();
        let (space, a) = (glyph(&font, ' '), glyph(&font, 'a'));
        assert_eq!(optical.pair(&font, space, a, 20.0), None);
    }

    /// A glyph with ink in rows `from..=to`, starting `x` em from the origin, `width` em wide, on
    /// a 0.6 em advance.
    fn bar(from: usize, to: usize, x: f32, width: f32) -> Glyph {
        let (mut left, mut right) = ([f32::INFINITY; ROWS], [f32::INFINITY; ROWS]);
        for i in from..=to {
            left[i] = x;
            right[i] = 0.6 - x - width;
        }
        Glyph::new(left, right, from, to)
    }

    #[test]
    fn white_space_opens_slowly_beyond_the_ink() {
        let g = bar(20, 30, 0.1, 0.2);
        assert_eq!(g.left_closed[25], 0.1);
        assert!((g.left_closed[31] - (0.1 + OPEN_OUTSIDE * ROW)).abs() < 1e-6);
        assert!(g.left_closed[ROWS - 1] <= 0.1 + MAX_DEPTH + 1e-6);
    }

    #[test]
    fn deep_white_space_is_cut_past_the_closest_point() {
        // A side 0.1 em from the ink on its first row, then 0.9 em: a deep bay, which a slow
        // opening alone would let reach 0.9 em.
        let mut side = [f32::INFINITY; ROWS];
        side[5] = 0.1;
        for v in &mut side[6..=60] {
            *v = 0.9;
        }
        let closed = close(&side, 5, 60, LATIN);
        let deepest = closed.iter().copied().fold(0.0f32, f32::max);
        assert!((deepest - (0.1 + MAX_DEPTH)).abs() < 1e-6, "{deepest}");
    }

    #[test]
    fn the_closest_gap_counts_neighboring_rows() {
        // Ink on rows 10 to 20 and 21 to 31: never on one row, touching diagonally.
        let a = bar(10, 20, 0.0, 0.5);
        let b = bar(21, 31, 0.05, 0.5);
        assert!((closest(&a, &b) - 0.15).abs() < 1e-5, "{}", closest(&a, &b));
    }

    #[test]
    fn cjk_clearance_reaches_across_heights() {
        // Ink at different heights never meets on one row, but the clearance still sees it:
        // 0.1 em apart across, 10 rows (0.2 em) apart up, at 0.8 em per em of height.
        let a = bar(10, 20, 0.0, 0.55);
        let b = bar(30, 40, 0.05, 0.5);
        assert!(closest(&a, &b).is_infinite());
        let expected = 0.1 + CJK_CLEARANCE_SLOPE * 0.2;
        assert!((clearance(&a, &b) - expected).abs() < 1e-5);
    }
}
