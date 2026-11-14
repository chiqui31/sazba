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
//!   times its size and the horizontal scale. The paragraph's desired glyph scaling widens every
//!   character but tabs, and its desired word spacing widens spaces further. Faux bold adds
//!   0.027 em to each character's advance, rounded to whole font units and scaled the same way.
//! * **Space after each character.** Tracking and the paragraph's desired letter spacing (a
//!   fraction of the font's space, tabs left out) are added after each character, unscaled; the
//!   line's last character doesn't count its tracking in the line's width. Then comes the
//!   kerning of the pair it starts: the font's, measured from the outlines, or a fixed amount
//!   (see [`Kerning`]).
//! * **Scales and shift.** The horizontal scale widens glyphs and advances, the vertical scale
//!   heightens glyphs from the baseline, and the baseline shift moves a span up.
//! * **Lines.** Text is cut into lines at every return (`breaks.rs`). The first baseline is the
//!   origin's; each next one is lower by its line's leading, the largest of its characters'
//!   (see [`CharacterStyle::leading`]). A paragraph's first line is also lower by the space after
//!   the previous paragraph and the space before its own. An empty line takes the leading of
//!   the return that ends it.
//! * **Alignment.** Each line is placed on the origin as its paragraph is aligned (see
//!   [`Alignment`]).

mod breaks;
mod language;
mod paragraph;
mod shape;
mod style;

pub use breaks::{ambiguous_return, hard_return, soft_return};
pub(crate) use breaks::{paragraphs, written};
pub use language::Language;
pub use paragraph::{Alignment, ParagraphStyle};
pub(crate) use shape::{Glyph, shape};
pub(crate) use style::{
    AUTO_LEADING, FAUX_BOLD, FAUX_ITALIC_DEGREES, POSITION_SHIFT, POSITION_SIZE, SMALL_CAPS_SIZE,
};
pub use style::{Caps, CharacterStyle, Kerning, Position, Span};

use crate::Result;
use crate::font::Optical;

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
    /// How much it is widened: the horizontal scale, times the glyph scaling.
    pub(crate) x_scale: f64,
}

/// A line of spans, set. Its glyphs and reaches are in text space, along its own baseline.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    /// Where its baseline is, below the first line's.
    pub(crate) baseline: f64,
    /// Where it starts, right of the origin.
    pub(crate) left: f64,
    /// The glyphs, in drawing order.
    pub(crate) glyphs: Vec<Placed>,
    /// For each span, where it starts and ends along the line, with the space after its
    /// characters; `None` for a span without glyphs.
    pub(crate) reach: Vec<Option<(f64, f64)>>,
    /// The width: the advances and the space after each character, without the last one's
    /// tracking.
    pub(crate) width: f64,
    /// The top of the highest em box, above the baseline (negative).
    pub(crate) top: f64,
    /// The bottom of the lowest font bounding box, below the baseline.
    pub(crate) bottom: f64,
}

/// The style of paragraph `i`: its own in `styles`, else the last one there, else the default.
pub(crate) fn paragraph_style(styles: &[ParagraphStyle], i: usize) -> ParagraphStyle {
    styles.get(i).or(styles.last()).cloned().unwrap_or_default()
}

/// Sets `spans` on as many lines as their returns make, each paragraph in its style from
/// `styles` (see [`paragraph_style`]). Fails when a run can't be shaped.
pub(crate) fn set_lines(spans: &[Span], styles: &[ParagraphStyle]) -> Result<Vec<Line>> {
    let mut optical = Optical::default();
    let mut lines: Vec<Line> = Vec::new();
    let mut space_after = 0.0;
    for l in breaks::lines(spans) {
        let ps = paragraph_style(styles, l.paragraph);
        let mut line = set_line(&l.spans, l.end, &ps, &mut optical)?;
        // The line's leading: the largest of its spans', else its return's.
        let leading = |s: &Span| s.style.leading.unwrap_or(ps.auto_leading * s.style.size);
        let leading = l
            .spans
            .iter()
            .filter(|s| !s.text.is_empty())
            .map(leading)
            .reduce(f32::max)
            .or(l.spans.get(l.end).map(leading))
            .unwrap_or(0.0);
        line.baseline = match lines.last() {
            Some(previous) => {
                let space = if l.first {
                    space_after + ps.space_before
                } else {
                    0.0
                };
                previous.baseline + f64::from(leading) + f64::from(space)
            }
            None => 0.0,
        };
        space_after = ps.space_after;
        let first = if l.first { ps.first_line_indent } else { 0.0 };
        let left = f64::from(first)
            + match ps.alignment {
                Alignment::Left => f64::from(ps.start_indent),
                Alignment::Center => -line.width / 2.0,
                Alignment::Right => -line.width - f64::from(ps.end_indent),
            };
        line.left = left;
        for g in &mut line.glyphs {
            g.x += left;
        }
        for (a, b) in line.reach.iter_mut().flatten() {
            *a += left;
            *b += left;
        }
        lines.push(line);
    }
    Ok(lines)
}

/// What a character is, for the space set after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// A space (U+0020 and the other spaces, no-break ones included).
    Space,
    /// A tab.
    Tab,
    /// Any other character.
    Other,
}

/// A character as shaped (a cluster): its glyphs, in drawing order, and what places them.
#[derive(Clone, Debug)]
struct Cluster {
    /// The span it belongs to.
    span: usize,
    /// The run it was shaped in, and its offset in the run's text: in a run set right to left,
    /// the character drawn after it comes before it in the text.
    run: usize,
    at: usize,
    glyphs: Vec<Glyph>,
    /// The size it is drawn at, in pixels to the em, and how far it is raised.
    size: f64,
    shift: f64,
    kind: Kind,
}

/// Whether `c` is a space: U+0020, the no-break spaces and the spaces of set widths.
fn is_space(c: char) -> bool {
    matches!(
        c,
        ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{202f}' | '\u{205f}' | '\u{3000}'
    )
}

/// Sets `spans`, which hold no return, on one line in paragraph style `ps`; an empty line takes
/// the size of span `end`. Fails when a run can't be shaped.
fn set_line(
    spans: &[Span],
    end: usize,
    ps: &ParagraphStyle,
    optical: &mut Optical,
) -> Result<Line> {
    let clusters = shape_runs(spans)?;
    let (words, letters, glyph_scale) = (
        f64::from(ps.word_spacing[1]),
        f64::from(ps.letter_spacing[1]),
        f64::from(ps.glyph_scaling[1]),
    );
    let mut glyphs = Vec::new();
    let mut reach: Vec<Option<(f64, f64)>> = vec![None; spans.len()];
    let mut pen = 0.0;
    let mut last_after = 0.0;
    for (k, c) in clusters.iter().enumerate() {
        let st = &spans[c.span].style;
        let (hs, vs) = (f64::from(st.horizontal_scale), f64::from(st.vertical_scale));
        // How much the advances are stretched, and how much the glyphs are widened.
        let (stretch, widen) = match c.kind {
            Kind::Space => (words * glyph_scale, glyph_scale),
            Kind::Tab => (1.0, 1.0),
            Kind::Other => (glyph_scale, glyph_scale),
        };
        let start = pen;
        for g in &c.glyphs {
            glyphs.push(Placed {
                span: c.span,
                id: g.id,
                x: pen + f64::from(g.x_offset) * c.size * hs * widen,
                y: -c.shift - f64::from(g.y_offset) * c.size * vs,
                size: c.size,
                x_scale: hs * widen,
            });
            pen += f64::from(g.advance) * c.size * hs * stretch;
        }
        if st.faux_bold {
            let upem = f64::from(st.font.font().units_per_em());
            pen += (f64::from(FAUX_BOLD) * upem).round() / upem * c.size * hs;
        }
        // After the character: tracking and letter spacing, then the kerning of the pair it
        // starts.
        let tracking = f64::from(st.tracking) / 1000.0 * c.size;
        last_after = tracking;
        let mut after = tracking;
        if c.kind != Kind::Tab && letters != 0.0 {
            after += letters * f64::from(st.font.space_advance()) * c.size;
        }
        if let Some(next) = clusters.get(k + 1) {
            after += kerning(spans, c, next, optical);
        }
        pen += after;
        let r = &mut reach[c.span];
        *r = Some(r.map_or((start, pen), |(a, b)| (a.min(start), b.max(pen))));
    }
    let width = pen - last_after;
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
        left: 0.0,
        glyphs,
        reach,
        width,
        top: if top.is_finite() { top } else { 0.0 },
        bottom: if bottom.is_finite() { bottom } else { 0.0 },
    })
}

/// The characters of `spans`, shaped run by run, in drawing order.
fn shape_runs(spans: &[Span]) -> Result<Vec<Cluster>> {
    let mut clusters: Vec<Cluster> = Vec::new();
    let mut first = 0;
    let mut run = 0;
    while first < spans.len() {
        // The run: the spans from `first` set in the same font and language, with the same
        // features.
        let style = &spans[first].style;
        let features = style.features();
        let end = first
            + spans[first..]
                .iter()
                .take_while(|s| {
                    s.style.font == style.font
                        && s.style.language == style.language
                        && s.style.features() == features
                })
                .count();
        let spans_of_run = &spans[first..end];
        // The characters drawn, and where each span starts in them.
        let mut starts = Vec::with_capacity(spans_of_run.len());
        let mut text = String::new();
        for span in spans_of_run {
            starts.push(text.len());
            text.extend(span.text.chars().map(|c| span.style.drawn(c).0));
        }
        for g in shape(&style.font, &text, &features, style.language)? {
            if let Some(c) = clusters.last_mut() {
                if c.run == run && c.at == g.cluster {
                    c.glyphs.push(g);
                    continue;
                }
            }
            // The last span with text starting at or before the glyph's character (an empty span
            // starts where the next does).
            let index = (0..spans_of_run.len())
                .rev()
                .find(|&i| starts[i] <= g.cluster && !spans_of_run[i].text.is_empty())
                .unwrap_or(0);
            let span = &spans_of_run[index];
            let typed = g
                .cluster
                .checked_sub(starts[index])
                .and_then(|at| span.text.get(at..))
                .and_then(|t| t.chars().next());
            let scale = typed.map_or(1.0, |c| span.style.drawn(c).1);
            let (size, shift) = span.style.placed_size();
            let kind = match typed {
                Some('\t') => Kind::Tab,
                Some(c) if is_space(c) => Kind::Space,
                _ => Kind::Other,
            };
            clusters.push(Cluster {
                span: first + index,
                run,
                at: g.cluster,
                glyphs: vec![g],
                size: f64::from(size * scale),
                shift: f64::from(shift),
                kind,
            });
        }
        first = end;
        run += 1;
    }
    Ok(clusters)
}

/// The kerning between cluster `c` and the next one drawn, `next`, in pixels: as the pair's first
/// character says (see [`Kerning`]). The font's own kerning is the shaper's, so 0 here.
fn kerning(spans: &[Span], c: &Cluster, next: &Cluster, optical: &mut Optical) -> f64 {
    let backward = c.run == next.run && next.at < c.at;
    let first = if backward { next } else { c };
    match spans[first.span].style.kerning {
        Kerning::Metrics => 0.0,
        Kerning::Manual(k) => f64::from(k) / 1000.0 * first.size,
        Kerning::Optical => {
            let font = &spans[c.span].style.font;
            let measured = !backward
                && c.kind == Kind::Other
                && next.kind == Kind::Other
                && *font == spans[next.span].style.font
                && (c.size - next.size).abs() < 1e-9;
            let (Some(l), Some(r)) = (c.glyphs.last(), next.glyphs.first()) else {
                return 0.0;
            };
            if !measured {
                return 0.0;
            }
            optical
                .pair(font, l.id, r.id, c.size as f32)
                .map_or(0.0, |k| f64::from(k) * c.size)
        }
    }
}
