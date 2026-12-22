//! Vertical metrics, in em, by Photoshop's rules:
//!
//! * **Line metrics** come from the OS/2 typo ascender, descender and line gap, even when the
//!   font doesn't set `USE_TYPO_METRICS` (most libraries read `hhea` first). They fall back to
//!   `hhea` when OS/2's are empty or `head` flag 12 is set, then to the bounding box.
//! * **Heights are measured on glyphs**, which many fonts declare wrongly or not at all: cap
//!   height is the top of `X`, x-height the top of `x`, ascender the top of `d`; each the exact
//!   top of the outline's curves.
//! * **The em box** is one em tall, centered on half the cap height the font declares: the
//!   reference for "the top of a character" in area type, leading and vertical type.
//! * **The underline** comes from each outline format's own source. TrueType: `post`'s position
//!   (the line's center) and thickness, against `head`'s bounding box. CFF: the top DICT's
//!   `UnderlinePosition` (the center, 100 units down by default) and `UnderlineThickness` (50
//!   units), against its `FontBBox`; `post` is ignored. CFF2: `post`'s position is the line's top,
//!   moved to its center by half the font's own thickness. A thickness of 0 is drawn 0.05 em. The
//!   strikethrough takes the underline's thickness.
//!
//! A variable font is measured at its instance's location: the glyphs are drawn there, and the
//! `MVAR` deltas apply to the OS/2 line metrics and cap height (`hhea`'s have none), not to the
//! underline.

use skrifa::MetadataProvider;
use skrifa::instance::{LocationRef, NormalizedCoord, Size};
use skrifa::outline::DrawSettings;
use skrifa::raw::ps::cff::dict::{Entry, entries};
use skrifa::raw::types::Tag;
use skrifa::raw::{FontRef, TableProvider};

use super::{Font, Instance, OutlineKind};
use crate::curves::Path;

/// Where a font's line metrics come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetricsSource {
    /// The OS/2 typo ascender, descender and line gap.
    Typo,
    /// `hhea`'s: OS/2's are empty, or `head` flag 12 asks for them.
    Hhea,
    /// Neither: one em split as the font's bounding box is, with a gap of 0.2 em.
    BoundingBox,
}

/// The vertical metrics of a font instance, in em: multiply by the type size in pixels.
///
/// Distances below the baseline (`descent`, `underline_position`) are positive.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    /// The line's ascent. A box's first baseline doesn't go by it, but by [`Metrics::d_height`]
    /// (see [`FirstBaselineMode::Ascent`](crate::FirstBaselineMode::Ascent)).
    pub ascent: f32,
    /// The line's descent, positive.
    pub descent: f32,
    /// The gap between lines.
    pub line_gap: f32,
    /// Where `ascent`, `descent` and `line_gap` come from.
    pub source: MetricsSource,
    /// The top of `X`; the top of the bounding box when the font has no `X`.
    pub cap_height: f32,
    /// The top of `x`; half the cap height when the font has no `x`.
    pub x_height: f32,
    /// The top of `d`, the ascender; the em box top when the font has no `d`.
    pub d_height: f32,
    /// The top of the em box: one em centered on half the cap height the font declares (OS/2's,
    /// else the lower of the tops of `H` and `O`), not on [`Metrics::cap_height`]; 0.88 em when
    /// the font gives neither.
    pub em_box_top: f32,
    /// The font's underline position, the line's center, positive below the baseline; 0.1 em
    /// when the font gives none. The line is drawn lower, at [`Metrics::underline_center`].
    pub underline_position: f32,
    /// The thickness of the underline and the strikethrough; 0.05 em when the font gives none.
    pub underline_thickness: f32,
    /// The bottom of the font's bounding box, positive below the baseline; the descent when the
    /// box doesn't reach below the baseline.
    pub bbox_bottom: f32,
    /// The bottom of the bounding box the underline is placed against, positive below the
    /// baseline: the CFF table's `FontBBox` in a CFF font, else [`Metrics::bbox_bottom`].
    pub underline_bbox_bottom: f32,
}

impl Metrics {
    /// The center of the underline, positive below the baseline: halfway between
    /// [`Metrics::underline_position`] and [`Metrics::underline_bbox_bottom`]. `None` when the
    /// position is below that bottom: no underline is drawn.
    pub fn underline_center(&self) -> Option<f32> {
        let floor = self.underline_bbox_bottom;
        (self.underline_position <= floor + 1e-4).then_some((self.underline_position + floor) / 2.0)
    }

    /// The center of the strikethrough, above the baseline: half the x-height.
    pub fn strikethrough_center(&self) -> f32 {
        self.x_height / 2.0
    }
}

/// The em box top of a font without a cap height: the ideographic em box, 880 / 120 per 1000.
const EM_BOX_TOP: f32 = 0.88;

/// The underline thickness of a font that gives none, in em.
const UNDERLINE_THICKNESS: f32 = 0.05;

/// A measurement this close to 0, in em, is taken as missing.
const MISSING: f32 = 0.005;

/// The metrics of a font whose tables can't be read; never used, since every font is checked
/// when it is loaded.
const FALLBACK: Metrics = Metrics {
    ascent: 0.8,
    descent: 0.2,
    line_gap: 0.0,
    source: MetricsSource::BoundingBox,
    cap_height: 0.7,
    x_height: 0.5,
    d_height: 0.75,
    em_box_top: EM_BOX_TOP,
    underline_position: 0.1,
    underline_thickness: UNDERLINE_THICKNESS,
    bbox_bottom: 0.2,
    underline_bbox_bottom: 0.2,
};

impl Font {
    /// The metrics of the font at its default location.
    pub fn metrics(&self) -> Metrics {
        self.default_instance().metrics()
    }
}

impl Instance {
    /// The metrics of the font at this location, measured the first time they are asked for.
    pub fn metrics(&self) -> Metrics {
        *self.metrics.get_or_init(|| match self.font().face() {
            Ok(face) => measure(&face, self.coords(), self.font().kind()),
            Err(_) => FALLBACK,
        })
    }
}

fn measure(font: &FontRef, coords: &[NormalizedCoord], kind: OutlineKind) -> Metrics {
    let Ok(head) = font.head() else {
        return FALLBACK;
    };
    let upem = f32::from(head.units_per_em());
    let em = |units: f32| units / upem;
    let delta = |tag: &[u8; 4]| mvar_delta(font, coords, tag);
    let location = LocationRef::new(coords);
    let extent = |c: char| glyph_extent(font, location, c);
    let top = |c: char| {
        extent(c)
            .map(|(_, top)| em(top))
            .filter(|t| t.abs() > MISSING)
    };
    let bbox_top = em(f32::from(head.y_max()));
    let bbox_bottom = em(f32::from(head.y_min()));

    let (mut ascent, mut descent, line_gap, source) = match line_metrics(font, coords) {
        Some((a, d, g, source)) => (em(a), em(d), em(g), source),
        None => {
            let height = bbox_top - bbox_bottom;
            let a = if height > 0.0 {
                (bbox_top / height).clamp(0.0, 1.0)
            } else {
                0.8
            };
            (a, 1.0 - a, 0.2, MetricsSource::BoundingBox)
        }
    };

    // The em box is centered on the declared cap height: OS/2's, else the lower of the tops of
    // H and O (in a symbol font, of the characters it maps them to, U+F048 and U+F04F).
    let declared_cap = font
        .os2()
        .ok()
        .and_then(|os2| os2.s_cap_height())
        .map(|cap| em(f32::from(cap) + delta(b"cpht")))
        .filter(|cap| *cap > MISSING);
    let top_or_symbol =
        |c: char| top(c).or_else(|| char::from_u32(0xF000 + u32::from(c)).and_then(top));
    let cap_for_box = declared_cap.or_else(|| Some(top_or_symbol('H')?.min(top_or_symbol('O')?)));
    let em_box_top = cap_for_box.map_or(EM_BOX_TOP, |cap| 0.5 + cap / 2.0);

    let d_height = top('d').unwrap_or(em_box_top);
    // Empty line metrics: the ascent is the top of `d`, the descent the bottom of `p`.
    if ascent <= MISSING {
        ascent = d_height;
    }
    if descent <= MISSING {
        descent = extent('p')
            .map(|(bottom, _)| -em(bottom))
            .filter(|d| *d > MISSING)
            .unwrap_or(0.2);
    }
    let cap_height = top('X').unwrap_or(bbox_top);
    let x_height = top('x').unwrap_or(cap_height / 2.0);

    let bbox_bottom = if bbox_bottom < -MISSING {
        -bbox_bottom
    } else {
        descent
    };
    let cff = if kind == OutlineKind::Cff {
        cff_underline(font)
    } else {
        None
    };
    let (underline_position, thickness, underline_bbox_bottom) = match cff {
        Some((position, thickness, floor)) => {
            (em(position), em(thickness), floor.map_or(bbox_bottom, em))
        }
        None => {
            // `post`'s, 0.1 em down without it; a CFF2 font's is the line's top, moved to its
            // center by half the font's own thickness (none when it gives 0).
            let (position, thickness) = font.post().map_or((0.1, 0.0), |post| {
                (
                    -em(f32::from(post.underline_position().to_i16())),
                    em(f32::from(post.underline_thickness().to_i16())).abs(),
                )
            });
            let position = if kind == OutlineKind::Cff2 {
                position + thickness / 2.0
            } else {
                position
            };
            (position, thickness, bbox_bottom)
        }
    };
    let underline_thickness = if thickness > 0.0 {
        thickness
    } else {
        UNDERLINE_THICKNESS
    };

    Metrics {
        ascent,
        descent,
        line_gap,
        source,
        cap_height,
        x_height,
        d_height,
        em_box_top,
        underline_position,
        underline_thickness,
        bbox_bottom,
        underline_bbox_bottom,
    }
}

/// A CFF font's underline, from its top DICT, in font units positive below the baseline: the
/// position (the line's center, 100 by default), the thickness (50 by default) and the bottom of
/// `FontBBox` (`None` when it doesn't reach below the baseline). `None` when the table can't be
/// read.
fn cff_underline(font: &FontRef) -> Option<(f32, f32, Option<f32>)> {
    let cff = font.cff().ok()?;
    let top = cff.top_dicts().get(0)?;
    let (mut position, mut thickness, mut floor) = (-100.0, 50.0, None);
    for entry in entries(top, None).map_while(Result::ok) {
        match entry {
            Entry::UnderlinePosition(v) => position = v.to_f32(),
            Entry::UnderlineThickness(v) => thickness = v.to_f32(),
            Entry::FontBbox(b) => floor = Some(-b[1].to_f32()).filter(|f| *f > 0.0),
            _ => {}
        }
    }
    Some((-position, thickness.abs(), floor))
}

/// The line's ascent, descent (positive) and gap in font units, and where they come from:
/// OS/2's typo values unless they are empty or `head` flag 12 is set, else `hhea`'s; `None`
/// when both are empty.
fn line_metrics(
    font: &FontRef,
    coords: &[NormalizedCoord],
) -> Option<(f32, f32, f32, MetricsSource)> {
    let hhea_asked = font
        .head()
        .is_ok_and(|head| head.flags().bits() & (1 << 12) != 0);
    let os2 = font.os2().ok().filter(|_| !hhea_asked);
    if let Some(os2) = os2 {
        let delta = |tag: &[u8; 4]| mvar_delta(font, coords, tag);
        let ascent = f32::from(os2.s_typo_ascender()) + delta(b"hasc");
        // A descender stored with the wrong sign, positive, is read as meant.
        let descent = (f32::from(os2.s_typo_descender()) + delta(b"hdsc")).abs();
        let gap = (f32::from(os2.s_typo_line_gap()) + delta(b"hlgp")).abs();
        if ascent + descent > 0.0 {
            return Some((ascent, descent, gap, MetricsSource::Typo));
        }
    }
    let hhea = font.hhea().ok()?;
    let ascent = f32::from(hhea.ascender().to_i16());
    let descent = -f32::from(hhea.descender().to_i16());
    let gap = f32::from(hhea.line_gap().to_i16()).abs();
    (ascent + descent > 0.0).then_some((ascent, descent, gap, MetricsSource::Hhea))
}

/// The `MVAR` delta of value `tag` at `coords`, in font units; 0 at the default location or
/// without `MVAR`.
fn mvar_delta(font: &FontRef, coords: &[NormalizedCoord], tag: &[u8; 4]) -> f32 {
    if coords.is_empty() {
        return 0.0;
    }
    font.mvar()
        .ok()
        .and_then(|mvar| mvar.metric_delta(Tag::new(tag), coords))
        .map_or(0.0, |delta| delta.to_f32())
}

/// The bottom and top of a character's outline in font units, at `location`: the exact extremes
/// of its curves. `None` when the font doesn't map the character or its outline is empty.
fn glyph_extent(font: &FontRef, location: LocationRef, c: char) -> Option<(f32, f32)> {
    let glyph = font.charmap().map(c).filter(|g| g.to_u32() != 0)?;
    let mut path = Path::default();
    let settings = DrawSettings::unhinted(Size::unscaled(), location);
    font.outline_glyphs()
        .get(glyph)?
        .draw(settings, &mut path)
        .ok()?;
    path.bounds()
        .map(|[_, bottom, _, top]| (bottom as f32, top as f32))
}
