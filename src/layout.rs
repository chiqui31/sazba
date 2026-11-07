//! Setting a line of spans: each glyph's place in text space (pixels, the origin at the start of
//! the baseline, y down), and the line's box.
//!
//! * **Runs.** Consecutive spans in the same font with the same shaping features are shaped
//!   together, so kerning, ligatures and joining carry across a change of colour, size or
//!   spacing. A new font or new features start a new run.
//! * **Advances.** A glyph's advance is the font's (rounded to whole font units by the shaper),
//!   times the size and the horizontal scale. Tracking is added after each character (cluster),
//!   unscaled; the line's last one doesn't count in its width.
//! * **Scales and shift.** The horizontal scale widens glyphs and advances, the vertical scale
//!   heightens glyphs from the baseline, and the baseline shift moves a span up.

mod shape;
mod style;

pub use shape::{Glyph, shape};
pub use style::{CharStyle, Span};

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
}

/// A line of spans, set.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    /// The glyphs, in drawing order.
    pub(crate) glyphs: Vec<Placed>,
    /// The width: the advances and tracking, without the last character's tracking.
    pub(crate) width: f64,
    /// The top of the highest em box, above the baseline (negative).
    pub(crate) top: f64,
    /// The bottom of the lowest font bounding box, below the baseline.
    pub(crate) bottom: f64,
}

/// Sets `spans` on one line. Fails when a run can't be shaped.
pub(crate) fn set_line(spans: &[Span]) -> Result<Line> {
    let mut glyphs = Vec::new();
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
        // Where each span starts in the run's text.
        let mut starts = Vec::with_capacity(run.len());
        let mut text = String::new();
        for span in run {
            starts.push(text.len());
            text.push_str(&span.text);
        }
        let shaped: Vec<Glyph> = shape(&style.font, &text, &features)?;
        for (k, g) in shaped.iter().enumerate() {
            // The last span with text starting at or before the glyph's character (an empty span
            // starts where the next does).
            let index = (0..run.len())
                .rev()
                .find(|&i| starts[i] <= g.cluster && !run[i].text.is_empty())
                .unwrap_or(0);
            let st = &run[index].style;
            let (size, hs, vs) = (
                f64::from(st.size),
                f64::from(st.horizontal_scale),
                f64::from(st.vertical_scale),
            );
            glyphs.push(Placed {
                span: first + index,
                id: g.id,
                x: pen + f64::from(g.x_offset) * size * hs,
                y: -f64::from(st.baseline_shift) - f64::from(g.y_offset) * size * vs,
            });
            pen += f64::from(g.advance) * size * hs;
            // Tracking after the character: after the cluster's last glyph.
            if shaped
                .get(k + 1)
                .is_none_or(|next| next.cluster != g.cluster)
            {
                last_tracking = f64::from(st.tracking) / 1000.0 * size;
                pen += last_tracking;
            }
        }
        first = end;
    }

    // The box: the highest em box top and the lowest bounding box bottom of the spans with text,
    // each at its size, scale and shift.
    let mut sized: Vec<&Span> = spans.iter().filter(|s| !s.text.is_empty()).collect();
    if sized.is_empty() {
        sized.extend(spans.first());
    }
    let (mut top, mut bottom) = (f64::INFINITY, f64::NEG_INFINITY);
    for span in sized {
        let st = &span.style;
        let m = st.font.metrics();
        let height = f64::from(st.size) * f64::from(st.vertical_scale);
        let shift = f64::from(st.baseline_shift);
        top = top.min(-f64::from(m.em_box_top) * height - shift);
        bottom = bottom.max(f64::from(m.bbox_bottom) * height - shift);
    }
    Ok(Line {
        glyphs,
        width: pen - last_tracking,
        top: if top.is_finite() { top } else { 0.0 },
        bottom: if bottom.is_finite() { bottom } else { 0.0 },
    })
}
