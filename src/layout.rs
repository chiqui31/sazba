//! Setting spans on lines: each glyph's place and size in text space (pixels, the origin at the
//! start of the first baseline, y down), each span's reach along its line, and each line's box.
//!
//! * **Runs.** Consecutive spans in the same font with the same shaping features are shaped
//!   together, so kerning, ligatures and joining carry across a change of color, size or
//!   spacing. A new font or new features start a new run.
//! * **Characters drawn.** All caps draws capitals; small caps draws the font's small capitals,
//!   or lowercase letters as capitals at 70 % in a font without them.
//! * **Sizes.** Superscripts and subscripts are 58.3 % of the size, raised or lowered by a third
//!   of it.
//! * **Advances.** A glyph's advance is the font's (rounded to whole font units by the shaper),
//!   times its size and the horizontal scale. Faux bold adds 0.027 em to each character's
//!   advance, rounded to whole font units and scaled the same way. Tracking is added after each
//!   character (cluster), unscaled; the line's last one doesn't count in its width.
//! * **Scales and shift.** The horizontal scale widens glyphs and advances, the vertical scale
//!   heightens glyphs from the baseline, and the baseline shift moves a span up.
//! * **Lines.** Text is cut into lines at every return (`breaks.rs`). The first baseline is the
//!   origin's; each next one is lower by its line's leading, 120 % of the largest type size on
//!   it. An empty line takes the size of the return that ends it.

mod breaks;
mod shape;
mod style;

pub(crate) use breaks::written;
pub use breaks::{ambiguous_return, hard_return, soft_return};
pub use shape::{Glyph, shape};
pub(crate) use style::{
    AUTO_LEADING, FAUX_BOLD, FAUX_ITALIC_DEGREES, POSITION_SHIFT, POSITION_SIZE, SMALL_CAPS_SIZE,
};
pub use style::{Caps, CharStyle, Position, Span};

use crate::Result;

/// A glyph placed on the line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Placed {
    /// The span the glyph belongs to.
    pub(crate) span: usize,
    /// The glyph's index in its span's font.
    pub(crate) id: u32,
    /// Where its origin goes, in text space.
    pub(crate) x: f64,
    pub(crate) y: f64,
    /// The size it is drawn at, in pixels to the em.
    pub(crate) size: f64,
}

/// A line of spans, set. Its glyphs and reaches are measured from the start of its own baseline.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    /// Where its baseline is, below the first line's.
    pub(crate) baseline: f64,
    /// The glyphs, in drawing order.
    pub(crate) glyphs: Vec<Placed>,
    /// For each span, where it starts and ends along the line, with its tracking; `None` for a
    /// span without glyphs.
    pub(crate) reach: Vec<Option<(f64, f64)>>,
    /// The width: the advances and tracking, without the last character's tracking.
    pub(crate) width: f64,
    /// The top of the highest em box, above the baseline (negative).
    pub(crate) top: f64,
    /// The bottom of the lowest font bounding box, below the baseline.
    pub(crate) bottom: f64,
}

/// Sets `spans` on as many lines as their returns make. Fails when a run can't be shaped.
pub(crate) fn set_lines(spans: &[Span]) -> Result<Vec<Line>> {
    let mut lines: Vec<Line> = Vec::new();
    for l in breaks::lines(spans) {
        let mut line = set_line(&l.spans, l.end)?;
        // The line's leading: the largest of its spans', else its return's.
        let sizes = l.spans.iter().filter(|s| !s.text.is_empty());
        let size = sizes
            .map(|s| s.style.size)
            .reduce(f32::max)
            .or(l.spans.get(l.end).map(|s| s.style.size))
            .unwrap_or(0.0);
        line.baseline = match lines.last() {
            Some(previous) => previous.baseline + f64::from(AUTO_LEADING * size),
            None => 0.0,
        };
        lines.push(line);
    }
    Ok(lines)
}

/// Sets `spans`, which hold no return, on one line; an empty line takes the size of span `end`.
/// Fails when a run can't be shaped.
fn set_line(spans: &[Span], end: usize) -> Result<Line> {
    let mut glyphs = Vec::new();
    let mut reach: Vec<Option<(f64, f64)>> = vec![None; spans.len()];
    let mut pen = 0.0;
    let mut last_tracking = 0.0;
    let mut first = 0;
    while first < spans.len() {
        // The run: the spans from `first` set in the same font with the same features.
        let style = &spans[first].style;
        let features = style.features();
        let end = first
            + spans[first..]
                .iter()
                .take_while(|s| s.style.font == style.font && s.style.features() == features)
                .count();
        let run = &spans[first..end];
        // The characters drawn, and where each span starts in them.
        let mut starts = Vec::with_capacity(run.len());
        let mut text = String::new();
        for span in run {
            starts.push(text.len());
            text.extend(span.text.chars().map(|c| span.style.drawn(c).0));
        }
        let upem = f64::from(style.font.font().units_per_em());
        let shaped: Vec<Glyph> = shape(&style.font, &text, &features)?;
        for (k, g) in shaped.iter().enumerate() {
            // The last span with text starting at or before the glyph's character (an empty span
            // starts where the next does).
            let index = (0..run.len())
                .rev()
                .find(|&i| starts[i] <= g.cluster && !run[i].text.is_empty())
                .unwrap_or(0);
            let span = &run[index];
            let st = &span.style;
            let typed = span.text[g.cluster - starts[index]..].chars().next();
            let scale = typed.map_or(1.0, |c| st.drawn(c).1);
            let (size, shift) = st.placed_size();
            let size = f64::from(size * scale);
            let (hs, vs) = (f64::from(st.horizontal_scale), f64::from(st.vertical_scale));
            let start = pen;
            glyphs.push(Placed {
                span: first + index,
                id: g.id,
                x: pen + f64::from(g.x_offset) * size * hs,
                y: -f64::from(shift) - f64::from(g.y_offset) * size * vs,
                size,
            });
            pen += f64::from(g.advance) * size * hs;
            // After the character (the cluster's last glyph): faux bold's widening and tracking.
            if shaped
                .get(k + 1)
                .is_none_or(|next| next.cluster != g.cluster)
            {
                if st.faux_bold {
                    pen += (f64::from(FAUX_BOLD) * upem).round() / upem * size * hs;
                }
                last_tracking = f64::from(st.tracking) / 1000.0 * size;
                pen += last_tracking;
            }
            let r = &mut reach[first + index];
            *r = Some(r.map_or((start, pen), |(a, b)| (a.min(start), b.max(pen))));
        }
        first = end;
    }
    let width = pen - last_tracking;
    for (_, b) in reach.iter_mut().flatten() {
        *b = b.min(width);
    }

    // The box: the highest em box top and the lowest bounding box bottom of the spans with text,
    // each at its size, scale and shift.
    let mut sized: Vec<&Span> = spans.iter().filter(|s| !s.text.is_empty()).collect();
    if sized.is_empty() {
        sized.extend(spans.get(end));
    }
    let (mut top, mut bottom) = (f64::INFINITY, f64::NEG_INFINITY);
    for span in sized {
        let st = &span.style;
        let m = st.font.metrics();
        let (size, shift) = st.placed_size();
        let height = f64::from(size) * f64::from(st.vertical_scale);
        top = top.min(-f64::from(m.em_box_top) * height - f64::from(shift));
        bottom = bottom.max(f64::from(m.bbox_bottom) * height - f64::from(shift));
    }
    Ok(Line {
        baseline: 0.0,
        glyphs,
        reach,
        width,
        top: if top.is_finite() { top } else { 0.0 },
        bottom: if bottom.is_finite() { bottom } else { 0.0 },
    })
}
