//! Setting spans on lines: each glyph's place and size in text space (pixels, the origin at the
//! start of the first baseline, y down), each span's reach along its line, and each line's box.
//! Vertical type sets columns instead (see [`Orientation`]): the origin is the top of the first
//! column's center, and columns follow each other right to left.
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
//!   [`Alignment`]); in a column, left is top and right is bottom.
//! * **Columns.** In vertical type each character stands upright or turns 90° clockwise
//!   (`vertical.rs`). Upright characters are shaped top to bottom in a font with vertical
//!   metrics, which give their advances and where each sits in its cell; in a font without, each
//!   takes one em from the em box's top. Whitespace keeps its horizontal width. Upright text
//!   takes the font's vertical forms and kerning (`vert`, `vkrn`, `vpal` with metrics kerning),
//!   without ligatures, contextual alternates or horizontal kerning. Turned glyphs keep their
//!   horizontal advances, their baseline half the em box from the column's center; a space between
//!   two turned characters turns with them, so a right-to-left phrase reads down the column as
//!   its horizontal line does, turned.

mod breaks;
mod language;
mod paragraph;
mod shape;
mod style;
mod vertical;

pub use breaks::{ambiguous_return, hard_return, soft_return};
pub(crate) use breaks::{paragraphs, written};
pub use language::Language;
pub use paragraph::{Alignment, ParagraphStyle};
use shape::shape_in;
pub(crate) use shape::{Glyph, shape};
pub(crate) use style::{
    AUTO_LEADING, FAUX_BOLD, FAUX_ITALIC_DEGREES, POSITION_SHIFT, POSITION_SIZE, SMALL_CAPS_SIZE,
};
pub use style::{Caps, CharacterStyle, Kerning, Position, Span};

use crate::Result;
use crate::font::Optical;

/// Which way text runs: Photoshop's horizontal and vertical type.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Orientation {
    /// Lines left to right, one below the other.
    #[default]
    Horizontal,
    /// Columns top to bottom, one left of the other.
    Vertical,
}

/// A glyph placed in text space.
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
    /// Whether it is turned 90° clockwise, its baseline running down a column.
    pub(crate) turned: bool,
}

/// A line of spans, set: a column in vertical type. Its glyphs are in text space; its reaches
/// along the line, from where it starts.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    /// Where it is across: its baseline below the first line's, or how far its center is left
    /// of the first column's.
    pub(crate) baseline: f64,
    /// Where it starts along: right of the origin, or below it.
    pub(crate) left: f64,
    /// The glyphs, in drawing order.
    pub(crate) glyphs: Vec<Placed>,
    /// For each span, where it starts and ends along the line, with the space after its
    /// characters; `None` for a span without glyphs.
    pub(crate) reach: Vec<Option<(f64, f64)>>,
    /// The length: the advances and the space after each character, without the last one's
    /// tracking.
    pub(crate) width: f64,
    /// Across, from the baseline: the top of the highest em box (negative) and the bottom of the
    /// lowest font bounding box; in a column, half the widest em left and right of its center.
    pub(crate) top: f64,
    pub(crate) bottom: f64,
}

/// The style of paragraph `i`: its own in `styles`, else the last one there, else the default.
pub(crate) fn paragraph_style(styles: &[ParagraphStyle], i: usize) -> ParagraphStyle {
    styles.get(i).or(styles.last()).cloned().unwrap_or_default()
}

/// Sets `spans` on as many lines (columns, in vertical type) as their returns make, each
/// paragraph in its style from `styles` (see [`paragraph_style`]). Fails when a run can't be
/// shaped.
pub(crate) fn set_lines(
    spans: &[Span],
    styles: &[ParagraphStyle],
    orientation: Orientation,
) -> Result<Vec<Line>> {
    let vertical = orientation == Orientation::Vertical;
    let mut optical = Optical::default();
    let mut lines: Vec<Line> = Vec::new();
    let mut space_after = 0.0;
    for l in breaks::lines(spans) {
        let ps = paragraph_style(styles, l.paragraph);
        let mut line = set_line(&l.spans, l.end, &ps, &mut optical, vertical)?;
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
            if vertical {
                (g.x, g.y) = (g.x - line.baseline, g.y + left);
            } else {
                (g.x, g.y) = (g.x + left, g.y + line.baseline);
            }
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
    /// The glyphs. Upright in a column, each advance runs down it.
    glyphs: Vec<Glyph>,
    /// Upright in a column: for each glyph, its width (centered on the column) and how far its
    /// baseline is below the top of its cell, in em. Empty otherwise.
    cells: Vec<(f64, f64)>,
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
    vertical: bool,
) -> Result<Line> {
    let clusters = shape_runs(spans, vertical)?;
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
        let upright = !c.cells.is_empty();
        // How much the advances are stretched, and how much the glyphs are widened. Upright in
        // a column, neither.
        let (stretch, widen) = match c.kind {
            _ if upright => (1.0, 1.0),
            Kind::Space => (words * glyph_scale, glyph_scale),
            Kind::Tab => (1.0, 1.0),
            Kind::Other => (glyph_scale, glyph_scale),
        };
        let start = pen;
        for (i, g) in c.glyphs.iter().enumerate() {
            let (x, y) = match c.cells.get(i) {
                // Upright: centered on the column, its baseline below the top of its cell; the
                // shift moves it right.
                Some(&(width, origin)) => {
                    (-width * c.size * hs / 2.0 + c.shift, pen + origin * c.size)
                }
                // Turned in a column: its baseline half the em box left of the column's center.
                None if vertical => {
                    let centre = f64::from(vertical::rotated_baseline(&st.font));
                    (
                        (f64::from(g.y_offset) - centre) * c.size * vs + c.shift,
                        pen + f64::from(g.x_offset) * c.size * hs * widen,
                    )
                }
                None => (
                    pen + f64::from(g.x_offset) * c.size * hs * widen,
                    -c.shift - f64::from(g.y_offset) * c.size * vs,
                ),
            };
            glyphs.push(Placed {
                span: c.span,
                id: g.id,
                x,
                y,
                size: c.size,
                x_scale: hs * widen,
                turned: vertical && !upright,
            });
            let along = if upright { 1.0 } else { hs * stretch };
            pen += f64::from(g.advance) * c.size * along;
        }
        if st.faux_bold {
            let upem = f64::from(st.font.font().units_per_em());
            let along = if upright { 1.0 } else { hs };
            pen += (f64::from(FAUX_BOLD) * upem).round() / upem * c.size * along;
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
    // each at its size, scale and shift; in a column, half the widest em either side.
    let mut sized: Vec<&Span> = spans.iter().filter(|s| !s.text.is_empty()).collect();
    if sized.is_empty() {
        sized.extend(spans.get(end));
    }
    let (mut top, mut bottom) = (f64::INFINITY, f64::NEG_INFINITY);
    if vertical {
        let half = sized
            .iter()
            .map(|s| f64::from(s.style.size) / 2.0)
            .fold(0.0, f64::max);
        (top, bottom) = (-half, half);
        sized.clear();
    }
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

/// The characters of `spans`, shaped run by run, in drawing order; in a column, each run cut
/// where characters change between upright and turned (see [`upright_pieces`]).
fn shape_runs(spans: &[Span], vertical: bool) -> Result<Vec<Cluster>> {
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
        let pieces = if vertical {
            upright_pieces(spans_of_run, &starts, &text, &features)?
        } else {
            let glyphs = shape(&style.font, &text, &features, style.language)?;
            glyphs.into_iter().map(|g| (g, None)).collect()
        };
        for (g, cell) in pieces {
            if let Some(c) = clusters.last_mut() {
                if c.run == run && c.at == g.cluster {
                    c.glyphs.push(g);
                    c.cells.extend(cell);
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
                cells: cell.into_iter().collect(),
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

/// A glyph, and its cell when upright in a column (see [`Cluster::cells`]).
type Piece = (Glyph, Option<(f64, f64)>);

/// The glyphs of a run's `text` in a column (each span of `spans` starting at its offset in
/// `starts`), in drawing order, each upright one with its cell (see [`Cluster::cells`]). The
/// text is cut where characters change between upright and turned ([`vertical::upright`]), and
/// each piece shaped apart: turned ones as in horizontal type, upright ones with the font's
/// vertical forms and kerning, and top to bottom in a font with vertical metrics.
fn upright_pieces(
    spans: &[Span],
    starts: &[usize],
    text: &str,
    features: &[(&'static str, u32)],
) -> Result<Vec<Piece>> {
    let style = &spans[0].style;
    let font = &style.font;
    let span_at = |at: usize| {
        (0..spans.len())
            .rev()
            .find(|&i| starts[i] <= at)
            .unwrap_or(0)
    };
    // Each character's orientation. A space between two turned characters turns with them, so
    // that a right-to-left phrase stays one piece: the horizontal line, turned.
    let mut orientations: Vec<(usize, char, bool)> = Vec::new();
    let mut previous = None;
    for (at, c) in text.char_indices() {
        let rotate = !spans[span_at(at)].style.standard_vertical_roman;
        let up = vertical::upright(c, font, rotate, previous);
        previous = Some(up);
        orientations.push((at, c, up));
    }
    let blank = |c: char| is_space(c) || c == '\t';
    for i in 0..orientations.len() {
        if !blank(orientations[i].1) {
            continue;
        }
        let before = orientations[..i].iter().rev().find(|o| !blank(o.1));
        let after = orientations[i + 1..].iter().find(|o| !blank(o.1));
        if let (Some(b), Some(a)) = (before, after) {
            if !b.2 && !a.2 {
                orientations[i].2 = false;
            }
        }
    }
    // The pieces of one orientation.
    let mut cuts: Vec<(usize, bool)> = Vec::new();
    for &(at, _, up) in &orientations {
        if cuts.last().is_none_or(|&(_, last)| last != up) {
            cuts.push((at, up));
        }
    }
    let down = vertical::has_vertical_metrics(font);
    let upem = f64::from(font.font().units_per_em());
    let em_top = f64::from(vertical::em_top(font));
    let metrics = style.kerning == Kerning::Metrics;
    let mut upright_features: Vec<(&str, u32)> = features
        .iter()
        .copied()
        .filter(|(tag, _)| *tag != "palt")
        .collect();
    upright_features.push(("vert", 1));
    for tag in ["liga", "clig", "dlig", "calt", "kern", "palt"] {
        upright_features.push((tag, 0));
    }
    upright_features.push(("vkrn", u32::from(metrics)));
    upright_features.push(("vpal", u32::from(metrics && down)));
    let mut out = Vec::new();
    for (k, &(from, up)) in cuts.iter().enumerate() {
        let to = cuts.get(k + 1).map_or(text.len(), |&(at, _)| at);
        let piece = &text[from..to];
        if !up {
            for mut g in shape(font, piece, features, style.language)? {
                g.cluster += from;
                out.push((g, None));
            }
            continue;
        }
        for mut g in shape_in(font, piece, &upright_features, style.language, down)? {
            g.cluster += from;
            let c = text[g.cluster..].chars().next().unwrap_or(' ');
            let across = horizontal_advance(font, g.id).unwrap_or(1.0);
            let blank = c == '\t' || is_space(c);
            let (width, origin) = if down && !(g.advance == 0.0 && across > 0.0 && !blank) {
                // Top to bottom: the offsets moved the cell's top center to the glyph's origin.
                if blank {
                    g.advance = across as f32;
                }
                (-2.0 * f64::from(g.x_offset), -f64::from(g.y_offset))
            } else {
                // One em per character from the em box's top (a zero vertical advance is missing
                // data, set the same way); whitespace keeps its width.
                g.advance = if blank { across as f32 } else { 1.0 };
                let mut cell = (across, em_top);
                // A comma or full stop without a vertical form: moved to the cell's top right,
                // its ink reflected about the cell's center.
                if vertical::reflects(c) && !vertical::has_vertical_form(font, c) {
                    if let Some((x0, y0, x1, y1)) = vertical::ink_across(font, g.id) {
                        let (x0, y0, x1, y1) = (
                            f64::from(x0) / upem,
                            f64::from(y0) / upem,
                            f64::from(x1) / upem,
                            f64::from(y1) / upem,
                        );
                        let centre_up = em_top - 0.5;
                        cell = (
                            across - 2.0 * (across - (x0 + x1)),
                            em_top - (2.0 * centre_up - (y0 + y1)),
                        );
                    }
                }
                cell
            };
            g.x_offset = 0.0;
            g.y_offset = 0.0;
            out.push((g, Some((width, origin))));
        }
    }
    Ok(out)
}

/// The glyph's horizontal advance in em.
fn horizontal_advance(instance: &crate::Instance, id: u32) -> Option<f64> {
    use skrifa::MetadataProvider;
    let face = instance.font().face().ok()?;
    let location = skrifa::instance::LocationRef::new(instance.coords());
    let advance = face
        .glyph_metrics(skrifa::instance::Size::unscaled(), location)
        .advance_width(skrifa::GlyphId::new(id))?;
    Some(f64::from(advance) / f64::from(instance.font().units_per_em()))
}

/// The kerning between cluster `c` and the next one drawn, `next`, in pixels: as the pair's first
/// character says (see [`Kerning`]). The font's own kerning is the shaper's, so 0 here. Upright
/// characters in a column aren't kerned from their outlines: they keep full-width cells.
fn kerning(spans: &[Span], c: &Cluster, next: &Cluster, optical: &mut Optical) -> f64 {
    let backward = c.run == next.run && next.at < c.at;
    let first = if backward { next } else { c };
    match spans[first.span].style.kerning {
        Kerning::Metrics => 0.0,
        Kerning::Manual(k) => f64::from(k) / 1000.0 * first.size,
        Kerning::Optical => {
            let font = &spans[c.span].style.font;
            let measured = !backward
                && c.cells.is_empty()
                && next.cells.is_empty()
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
