//! Setting spans on lines: each glyph's place and size in text space (pixels, y down), each span's
//! reach along its line, and each line's box. The origin is the point of Point Type, where the
//! first baseline starts, or the top left corner of Paragraph Type's box or of the bounds of Area
//! Type's shape (see [`Frame`]).
//! Vertical type sets columns instead (see [`Orientation`]), which follow each other right to
//! left; there the point is the top of the first column's center.
//!
//! * **Runs.** Consecutive spans in the same font with the same shaping features are shaped
//!   together, so kerning, ligatures and joining carry across a change of color, size or
//!   spacing. A new font or new features start a new run.
//! * **Directions.** Each line is cut where its bidi direction changes (Unicode's algorithm, from
//!   the paragraph's direction): each part is shaped in its own direction and the parts are put
//!   in visual order, trailing spaces at the paragraph's end. Columns are left to right. Digits
//!   are drawn and ordered by their language or as set (`digits.rs`).
//! * **Characters drawn.** All caps draws capitals; small caps draws the font's small capitals,
//!   or lowercase letters as capitals at 70 % in a font without them.
//! * **Sizes.** Superscripts and subscripts are 58.3 % of the size, raised or lowered by a third
//!   of it.
//! * **Advances.** A glyph's advance is the font's (rounded to whole font units by the shaper),
//!   times its size and the horizontal scale. The paragraph's desired glyph scaling widens every
//!   character but tabs, and its desired word spacing widens spaces further. Faux bold adds
//!   0.027 em to each character's advance, rounded to whole font units and scaled the same way,
//!   but not upright in a column.
//! * **Space after each character.** Tracking and the paragraph's desired letter spacing (a
//!   fraction of the font's space) are added after each character but tabs; the line's last
//!   character doesn't count its tracking in the line's width. Then comes the kerning of the pair
//!   it starts: the font's, measured from the outlines, or a fixed amount (see [`Kerning`]).
//!   All are multiplied by the horizontal scale, down a column too, except a fixed amount of
//!   kerning there, by the vertical one.
//! * **Japanese spacing.** The paragraph's mojikumi set widens or narrows Japanese punctuation
//!   and puts a quarter em next to Western characters; tsume trims side bearings (see
//!   `japanese.rs`).
//! * **Scales and shift.** The horizontal scale widens glyphs and advances, the vertical scale
//!   heightens glyphs from the baseline, and the baseline shift moves a span up. Character
//!   alignment moves a smaller span across the line (see [`CharacterAlignment`]).
//! * **Tabs.** A tab draws nothing and ends at the first tab stop past the text before it, so it
//!   is as long as it takes to get there; stops are 36 pixels apart from the frame's edge,
//!   indents counted in, at any resolution (see [`Tabs`]). In a box or shape, only what follows a
//!   line's last tab is aligned or justified, between that tab's stop and the line's end: the
//!   rest stays at the line's start, set as an unjustified line, and so does a whole line that
//!   ends with a tab. At a point, the line is aligned whole; on a path, a line with a tab starts
//!   at the path's start.
//! * **Lines.** Text is cut into lines at every return (`breaks.rs`), and in a box where a line
//!   would run past it (see [`wrap`]). The first baseline is the origin's, or in a box a measure
//!   of the first line below its top (see [`FirstBaseline`]); each next one is lower by its
//!   line's leading, the largest of its characters' (see [`CharacterStyle::leading`]).
//!   Top-to-top leading measures the previous line's leading from its highest em box's top to
//!   this line's instead (see [`LeadingType`]); columns are always the previous column's leading
//!   apart, from right edge to right edge. A paragraph's first line is also lower by the space
//!   after the previous paragraph and the space before its own. An empty line takes the leading
//!   of the return that ends it. In a box, lines below it are hidden.
//! * **Shapes.** In a shape, each line has a place of its own, as long as the shape is wide there
//!   (`area.rs`); all else is as in a box.
//! * **Hyphenation.** In a box, a word that doesn't fit may break with a hyphen, at a point of
//!   its language's patterns, as the paragraph's settings allow (`hyphen.rs`).
//! * **Justification.** In a box, a justified line is set again at the spacing that fills it
//!   (`justify.rs`).
//! * **Hanging punctuation.** Under Roman hanging punctuation, the marks at the ends of a box's
//!   lines hang past its sides, needing no room there (`hanging.rs`).
//! * **Alignment.** Each line is placed on the origin as its paragraph is aligned (see
//!   [`Alignment`]); in a column, left is top and right is bottom.
//! * **Columns.** In vertical type each character stands upright or turns 90° clockwise
//!   (`vertical.rs`). Upright characters are shaped top to bottom in a font with vertical metrics,
//!   which give their advances and where each sits in its cell; in a font without, each takes one
//!   em from the em box's top; the paragraph's glyph scaling widens them across the column, not
//!   down it. The horizontal scale widens every glyph across the column, turned or not, and the
//!   vertical scale stretches it and its advance down it. Upright text takes the font's vertical
//!   forms and kerning (`vert`, `vkrn`, `vpal` with metrics kerning), without ligatures, contextual
//!   alternates or horizontal kerning. Turned glyphs keep their horizontal advances, as whitespace
//!   does, their baseline half the em box from the column's center; a space between two turned
//!   characters turns with them, so a right-to-left phrase reads down the column as its horizontal
//!   line does, turned.
//! * **Tate-Chu-Yoko.** In a column, consecutive characters with
//!   [`CharacterStyle::tate_chu_yoko`] are shaped as horizontal type and set across the column
//!   in one upright block, one em of their largest size tall, times its vertical scale.

mod area;
mod breaks;
mod compose;
mod digits;
mod hanging;
mod hyphen;
mod japanese;
mod justify;
mod kashida;
mod language;
mod paragraph;
mod path;
mod shape;
mod style;
pub(crate) mod vertical;

pub use area::Shape;
pub use breaks::{ambiguous_return, hard_return, soft_return};
pub(crate) use breaks::{paragraphs, written};
pub(crate) use hyphen::Dictionaries;
pub use hyphen::{Hyphenation, HyphenationPatterns};
pub use japanese::{Burasagari, CharacterAlignment, Kinsoku, KinsokuOrder, Mojikumi};
pub use language::Language;
pub use paragraph::{Alignment, Composer, Direction, KashidaWidth, LeadingType, ParagraphStyle};
pub(crate) use path::Along;
pub use path::Path;
use shape::shape_in;
pub(crate) use shape::{Glyph, shape};
pub(crate) use style::{
    AUTO_LEADING, FAUX_BOLD, FAUX_ITALIC_DEGREES, POSITION_SHIFT, POSITION_SIZE, SMALL_CAPS_SIZE,
};
pub use style::{Caps, CharacterStyle, Digits, JapaneseForms, Kerning, Position, Span};
pub(crate) use vertical::sideways;

use std::collections::HashMap;

use crate::Result;
use crate::font::Optical;
use area::{Area, Slot};
use hanging::Hang;
use justify::{Fill, Flex};
use kashida::Lengthen;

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
    /// How much it is widened along its baseline and heightened from it: the horizontal scale,
    /// times the glyph scaling, and the vertical scale; the other way round when it is turned.
    pub(crate) x_scale: f64,
    pub(crate) y_scale: f64,
    /// Whether it is turned 90° clockwise, its baseline running down a column.
    pub(crate) turned: bool,
    /// Where its character's advance starts and ends along the line, in text space: type on a
    /// path places it by its middle.
    pub(crate) along: (f64, f64),
}

/// A line of spans, set: a column in vertical type. Its glyphs are in text space; its reaches
/// along the line, from where it starts.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    /// Where it is across: its baseline below the origin, or how far its center is left of it.
    pub(crate) baseline: f64,
    /// Where it starts along: right of the origin, or below it.
    pub(crate) left: f64,
    /// The glyphs, in drawing order.
    pub(crate) glyphs: Vec<Placed>,
    /// For each span, where it starts and ends along the line, with the space after its
    /// characters; `None` for a span without glyphs.
    pub(crate) reach: Vec<Option<(f64, f64)>>,
    /// The length: the advances and the space after each character, without the last one's
    /// tracking. A justified line's trailing spaces count as wide as they are unjustified.
    pub(crate) width: f64,
    /// Across, from the baseline: the top of the highest em box (negative) and the bottom of the
    /// lowest font bounding box; in a column, half the widest em left and right of its center.
    pub(crate) top: f64,
    pub(crate) bottom: f64,
    /// The length of its kashidas, in pixels, and how many it has.
    pub(crate) kashidas: f64,
    pub(crate) kashida_count: usize,
    /// How many gaps it may open between Arabic letters (see `kashida.rs`), in a justified line.
    pub(crate) gaps: usize,
    /// Its leading: the largest of its characters'.
    pub(crate) leading: f64,
    /// The top of its highest em box above the baseline (negative), its characters' baseline
    /// shift left out (see [`vertical::em_top`]).
    pub(crate) em_top: f64,
    /// Its characters, without the return that ends it or the hyphen it was broken with, and
    /// whether it was.
    pub(crate) text: String,
    pub(crate) hyphenated: bool,
    /// Where its text starts and ends along it, from its start, without the breaking spaces it
    /// ends on (see [`content`]).
    pub(crate) content: (f64, f64),
}

/// The style of paragraph `i`: its own in `styles`, else the last one there, else the default.
pub(crate) fn paragraph_style(styles: &[ParagraphStyle], i: usize) -> ParagraphStyle {
    styles.get(i).or(styles.last()).cloned().unwrap_or_default()
}

/// What text is set in: a point, a box, a closed shape or a path, Photoshop's Point Type,
/// Paragraph Type, Area Type and Type on a Path.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Frame {
    /// A point (Point Type): a new line at every return only. The point is the first
    /// baseline's origin, or in vertical type the top of the first column's center.
    #[default]
    Point,
    /// A box (Paragraph Type), in pixels: lines also wrap where they would run past its sides,
    /// columns past its bottom. The box's top left corner is where the text is placed. Text that
    /// doesn't fit in it is hidden, from the first line below its bottom or the first character
    /// wider than its lines; Photoshop shows it again when the box grows.
    Box {
        /// The box's width, in pixels: more than 0.
        width: f32,
        /// The box's height, in pixels: more than 0.
        height: f32,
        /// Where its first line goes (see [`FirstBaseline`]).
        first_baseline: FirstBaseline,
    },
    /// A closed shape (Area Type), as a box whose lines are as long as the shape is wide there,
    /// or its columns as long as it is high there: see [`Shape`]. The top left corner of the
    /// shape's bounds is where the text is placed.
    Shape {
        /// The shape.
        shape: Shape,
        /// Where its first line goes, below the top of its bounds (see [`FirstBaseline`]).
        first_baseline: FirstBaseline,
    },
    /// A path (Type on a Path): one line along it, set as from a point and then bent along the
    /// path, the text after its first return hidden: see [`Path`]. The top left corner of the
    /// path's bounds is where the text is placed.
    Path {
        /// The path.
        path: Path,
        /// Where the text starts, in pixels along the path from its first point: 0 or more on an
        /// open path, anywhere round a closed one.
        start: f32,
        /// Where it ends, in pixels along the path from its first point: past `start` on an open
        /// path, anywhere round a closed one. `None` for the end of an open path, or once round
        /// a closed one.
        end: Option<f32>,
        /// Whether it runs the other way, on the other side of the path: from `end` back toward
        /// `start`.
        flip: bool,
    },
}

impl Frame {
    /// Its width and height, in pixels: a shape's are its bounds'. `None` for a point or a path,
    /// whose lines don't wrap.
    pub(crate) fn size(&self) -> Option<(f64, f64)> {
        match self {
            Frame::Point | Frame::Path { .. } => None,
            Frame::Box { width, height, .. } => Some((f64::from(*width), f64::from(*height))),
            Frame::Shape { shape, .. } => {
                let (width, height) = shape.size();
                Some((f64::from(width), f64::from(height)))
            }
        }
    }
}

/// Where a box's first baseline goes, below its top (the text frame's First Baseline setting).
///
/// In vertical type the first column's center goes that far inside the box's right edge, less
/// half the largest cap height, or under [`FirstBaselineMode::Leading`] half the largest size.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FirstBaseline {
    /// What sets the distance, from the characters of the first line.
    pub mode: FirstBaselineMode,
    /// When more than 0, the distance itself, in pixels, whatever the mode. 0 by default; it
    /// can't be negative.
    pub offset: f32,
}

/// What sets a box's first baseline (see [`FirstBaseline`]): a measure of the first line's
/// characters, the largest of them, each at its size, its baseline shift and vertical scale left
/// out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FirstBaselineMode {
    /// The top of `d` (see [`Metrics::d_height`](crate::Metrics::d_height)), with half the stroke
    /// faux bold adds. Not [`Metrics::ascent`](crate::Metrics::ascent), whose value is different in
    /// most fonts.
    #[default]
    Ascent,
    /// The cap height (see [`Metrics::cap_height`](crate::Metrics::cap_height)).
    CapHeight,
    /// The line's leading.
    Leading,
    /// The x-height (see [`Metrics::x_height`](crate::Metrics::x_height)).
    XHeight,
}

/// How far past a box's edge a baseline (a column's edge, in vertical type) may be and its line
/// still be shown, in pixels.
const OVERFLOW_SLACK: f64 = 0.5;

/// The most baselines a paragraph has in a shape.
const MOST_ROWS: usize = 100_000;

/// The most times a paragraph is broken in a shape until its baselines go by the characters on
/// them.
const MOST_PASSES: usize = 12;

/// How far a line may run past its box's room and still fit, in pixels: the rounding of a box's
/// size, which is kept in single precision.
const FIT_SLACK: f64 = 0.005;

/// How far apart tab stops are, in pixels.
pub(crate) const TAB_STOPS: f64 = 36.0;

/// How close to a tab stop text ends on it, in pixels: a tab there goes on to the next stop.
const STOP_SLACK: f64 = 1e-4;

/// Lines set, and what setting them found.
#[derive(Clone, Debug)]
pub(crate) struct Setting {
    /// The lines shown.
    pub(crate) lines: Vec<Line>,
    /// Whether lines were hidden for not fitting in the box.
    pub(crate) overflow: bool,
    /// The languages of words that would have been hyphenated but have no hyphenation patterns,
    /// each once.
    pub(crate) unhyphenated: Vec<Language>,
}

/// Sets `spans` on lines (columns, in vertical type), each paragraph in its style from `styles`
/// (see [`paragraph_style`]): a new line at every return, and in a box where a line would run
/// past it (see [`wrap`]), hyphenated with `dictionaries`. Fails when a run can't be shaped.
///
/// The every-line composer weighs only the lines a box shows: a paragraph whose lines run past
/// the box's bottom is broken again for as many lines as it shows, until they all show.
///
/// In a shape, a paragraph is first broken with every baseline as high as its largest characters
/// need, then again with each as high as those the last pass put on it, until they agree.
pub(crate) fn set_lines(
    spans: &[Span],
    styles: &[ParagraphStyle],
    orientation: Orientation,
    frame: &Frame,
    dictionaries: &Dictionaries,
) -> Result<Setting> {
    let vertical = orientation == Orientation::Vertical;
    let mut optical = Optical::default();
    let mut lines: Vec<Line> = Vec::new();
    let mut unhyphenated = Vec::new();
    let mut space_after = 0.0;
    // The frame's length along the lines, and across them; its first baseline; and its shape.
    let room = frame.size().map(|(width, height)| match vertical {
        true => (height, width),
        false => (width, height),
    });
    let (first_baseline, area) = match frame {
        Frame::Point | Frame::Path { .. } => (FirstBaseline::default(), None),
        Frame::Box { first_baseline, .. } => (*first_baseline, None),
        Frame::Shape {
            shape,
            first_baseline,
        } => (*first_baseline, Some(shape.area(vertical))),
    };
    for l in breaks::lines(spans) {
        // On a path, only the first line is set.
        if matches!(frame, Frame::Path { .. }) && !lines.is_empty() {
            return Ok(Setting {
                lines,
                overflow: true,
                unhyphenated,
            });
        }
        let ps = paragraph_style(styles, l.paragraph);
        // In a shape, the sizes of the paragraph's baselines, the last one for every one after it,
        // and the indents, which its slots take in.
        let sized = sizing_spans(&l.spans, l.end);
        let mut rows = vec![RowSize::of(&sized, &ps, first_baseline, vertical)];
        let indents = (f64::from(ps.start_indent), f64::from(ps.end_indent));
        // On a path, a line with a tab starts at the path's start, whatever its alignment.
        let from_start = matches!(frame, Frame::Path { .. }) && tabbed(&l.spans);
        let ps = match area {
            None if from_start => ParagraphStyle {
                alignment: Alignment::Left,
                ..ps
            },
            Some(_) => ParagraphStyle {
                start_indent: 0.0,
                end_indent: 0.0,
                ..ps
            },
            None => ps,
        };
        let mut passes = 0;
        let (placed, overflow, languages) = loop {
            passes += 1;
            // The places of its lines in a shape.
            let slots = (area.as_ref()).map(|area| {
                let space = match l.first && !lines.is_empty() {
                    true => f64::from(space_after + ps.space_before),
                    false => 0.0,
                };
                let above = above_row(&lines, vertical);
                slots(area, &rows, above, space, indents, &ps, vertical)
            });
            // How long its lines are: in a shape, those past its slots are as long as the longest.
            let rtl = right_to_left(&ps, vertical);
            let rooms: Vec<Room> = match (&slots, room) {
                (Some(slots), Some((along, _))) => {
                    let longest = slots.iter().map(|s| s.width).fold(1.0, f64::max);
                    let before = |s: &Slot| match rtl {
                        true => along - s.left - s.width,
                        false => s.left,
                    };
                    (slots.iter().map(|s| (before(s), s.width)))
                        .chain([(0.0, longest)])
                        .map(|(before, length)| Room::new(length, before))
                        .collect()
                }
                (_, Some((along, _))) => vec![Room::new(along, 0.0)],
                (_, None) => Vec::new(),
            };
            // The every-line composer breaks a paragraph whose box hides some of its lines again,
            // for the lines shown.
            let mut most_lines = None;
            let mut found = Vec::new();
            let set = loop {
                // The languages without patterns of the lines this pass breaks.
                let mut languages = Vec::new();
                let (pieces, cut_short) = match room {
                    Some(_) => {
                        let hyphenation = (dictionaries, &mut languages);
                        wrap(
                            &l,
                            &ps,
                            &mut optical,
                            vertical,
                            &rooms,
                            most_lines,
                            hyphenation,
                        )?
                    }
                    None => {
                        let indent = if l.first { ps.first_line_indent } else { 0.0 };
                        let tabs = Tabs::new(f64::from(ps.start_indent + indent));
                        let (mut line, measures) = set_line(
                            &l.spans,
                            l.end,
                            &ps,
                            Lengthen::default(),
                            &mut optical,
                            vertical,
                            tabs,
                        )?;
                        // On a path, a line a little too long is squeezed, unless it has tabs.
                        if let (
                            Frame::Path {
                                path, start, end, ..
                            },
                            false,
                            false,
                        ) = (frame, vertical, tabbed(&l.spans))
                        {
                            let room = path.room(f64::from(*start), end.map(f64::from));
                            path::squeeze(&mut line, &measures, room);
                        }
                        line.text = l.spans.iter().map(|s| s.text.as_str()).collect();
                        if line.text.ends_with(breaks::breaking_space) {
                            let chars: Vec<char> = line.text.chars().collect();
                            line.content = content(&measures, &chars, false, 1.0);
                        }
                        let piece = Wrapped {
                            content: (0.0, line.width),
                            line,
                            spans: l.spans.clone(),
                            first: l.first,
                            slot: 0,
                        };
                        (vec![piece], false)
                    }
                };
                if let Some(slots) = &slots {
                    found = row_sizes(&pieces, slots, &l, &ps, (first_baseline, vertical));
                }
                let above = (lines.last(), space_after);
                let places = Places {
                    room,
                    first_baseline,
                    slots: slots.as_deref(),
                };
                let (placed, hidden) = place(pieces, &l, &ps, places, vertical, above);
                let shown = placed.len();
                let again = hidden
                    && shown > 0
                    && ps.composer == Composer::EveryLine
                    && most_lines.is_none_or(|most| slots.is_none() && shown < most);
                if !again {
                    break (placed, hidden || cut_short, languages);
                }
                most_lines = Some(slots.as_ref().map_or(shown, Vec::len));
            };
            let size = |k: usize| rows.get(k).or(rows.last());
            let agree = (found.iter().enumerate()).all(|(k, found)| size(k) == Some(found));
            if agree || passes == MOST_PASSES {
                break set;
            }
            rows = found;
        };
        for language in languages {
            if !unhyphenated.contains(&language) {
                unhyphenated.push(language);
            }
        }
        if !placed.is_empty() {
            space_after = ps.space_after;
        }
        lines.extend(placed);
        if overflow {
            return Ok(Setting {
                lines,
                overflow: true,
                unhyphenated,
            });
        }
    }
    Ok(Setting {
        lines,
        overflow: false,
        unhyphenated,
    })
}

/// How a baseline (a column's center, in vertical type) of a shape is placed and measured, from
/// the characters on it, in the shape as its lines see it (see `Shape::area`).
#[derive(Clone, Copy, Debug, PartialEq)]
struct RowSize {
    /// Its leading, and the top of its highest em box (see [`line_measures`]), or in a column
    /// half its widest em, negative.
    leading: f64,
    top: f64,
    /// How far above and below it its room is measured: from nine tenths of the largest height
    /// of `d` above it, or in a column across as much, centered on it.
    band: (f64, f64),
    /// Where it goes below the shape's top (or left of its right edge) when it is the first.
    first: f64,
}

impl RowSize {
    /// That of characters of spans `sized` in paragraph style `ps`, `first_baseline` placing the
    /// first one, on a column when `vertical`.
    fn of(
        sized: &[&Span],
        ps: &ParagraphStyle,
        first_baseline: FirstBaseline,
        vertical: bool,
    ) -> RowSize {
        let (leading, em_top) = line_measures(sized, ps);
        let (offset, half_cap) = first_offset(sized, ps, first_baseline);
        let d_height = (sized.iter())
            .map(|s| s.style.font.metrics().d_height * s.style.placed_size(false).0)
            .fold(0.0, f32::max);
        let band = area::BAND * f64::from(d_height);
        if vertical {
            let half = (sized.iter())
                .map(|s| f64::from(s.style.size) / 2.0)
                .fold(0.0, f64::max);
            return RowSize {
                leading,
                top: -half,
                band: (band / 2.0, band / 2.0),
                first: offset - half_cap,
            };
        }
        RowSize {
            leading,
            top: em_top,
            band: (band, 0.0),
            first: offset,
        }
    }
}

/// The sizes of the baselines that the lines `pieces` of `l` take in `slots`, down to the last one
/// with a line. One whose slots are all empty goes by the characters after it.
fn row_sizes(
    pieces: &[Wrapped],
    slots: &[Slot],
    l: &breaks::LineSpans,
    ps: &ParagraphStyle,
    (first_baseline, vertical): (FirstBaseline, bool),
) -> Vec<RowSize> {
    let mut out = Vec::new();
    let mut pieces = (pieces.iter())
        .filter_map(|p| Some((slots.get(p.slot)?.row, p)))
        .peekable();
    while let Some(&(row, _)) = pieces.peek() {
        let mut sized = Vec::new();
        while let Some((_, piece)) = pieces.next_if(|(r, _)| *r == row) {
            sized.extend(sizing_spans(&piece.spans, l.end));
        }
        out.resize(row + 1, RowSize::of(&sized, ps, first_baseline, vertical));
    }
    out
}

/// The last baseline of `lines` (columns, when `vertical`) as a line above another: its baseline,
/// its leading and its top (see [`RowSize`]), the largest of its lines'.
fn above_row(lines: &[Line], vertical: bool) -> Option<(f64, f64, f64)> {
    let last = lines.last()?;
    let top = |line: &Line| if vertical { line.top } else { line.em_top };
    let row = (lines.iter().rev()).take_while(|line| line.baseline == last.baseline);
    Some(row.fold(
        (last.baseline, last.leading, top(last)),
        |(baseline, leading, highest), line| {
            (baseline, leading.max(line.leading), highest.min(top(line)))
        },
    ))
}

/// The slots of a paragraph in style `ps` in `area`, down to its bottom: its baselines as high as
/// `rows`, the last one for every one after it, below the one `above` with `space` between them.
/// Its slots are `indents` narrower (see [`Area::slots`]). In vertical type (`vertical`), its
/// columns, leftward from the one `above`; their slots' baselines are where columns are, left of
/// the shape's right edge, negative.
fn slots(
    area: &Area,
    rows: &[RowSize],
    above: Option<(f64, f64, f64)>,
    space: f64,
    indents: (f64, f64),
    ps: &ParagraphStyle,
    vertical: bool,
) -> Vec<Slot> {
    let rtl = !vertical && ps.direction == Direction::RightToLeft;
    // A column's place in the turned area, from its center's.
    let across = if vertical { area.height } else { 0.0 };
    let mut out = Vec::new();
    let mut above = above.map(|(baseline, leading, top)| (baseline + across, leading, top));
    let mut space = space;
    for row in 0..MOST_ROWS {
        let Some(size) = rows.get(row).or(rows.last()) else {
            break;
        };
        let baseline = match above {
            // A column the leading of the one before from its edge; at least a pixel past it.
            Some(above) if vertical => (above.0 + above.2 + above.1 - size.top).max(above.0 + 1.0),
            Some(above) => next_baseline(above, ps, size.leading, size.top).max(above.0 + 1.0),
            None => size.first,
        };
        let baseline = baseline + std::mem::take(&mut space);
        if baseline > area.height + OVERFLOW_SLACK {
            break;
        }
        let found = area.slots(row, baseline, size.band, indents, rtl);
        out.extend(found.into_iter().map(|slot| Slot {
            baseline: slot.baseline - across,
            ..slot
        }));
        above = Some((baseline, size.leading, size.top));
    }
    out
}

/// Where a paragraph's lines go: the frame's length along them and across them (`None` for a
/// point), its first baseline and, in a shape, the paragraph's slots.
#[derive(Clone, Copy)]
struct Places<'a> {
    room: Option<(f64, f64)>,
    first_baseline: FirstBaseline,
    slots: Option<&'a [Slot]>,
}

/// Places the lines `pieces` that `l`, a line ended by a return, wraps into, in paragraph style
/// `ps`, in `places`, below the baseline `above` gives, with the space after the paragraph above
/// it. Stops before the first line past the edge of the box or shape, which the second value says.
fn place(
    pieces: Vec<Wrapped>,
    l: &breaks::LineSpans,
    ps: &ParagraphStyle,
    places: Places,
    vertical: bool,
    (above, space_after): (Option<&Line>, f32),
) -> (Vec<Line>, bool) {
    let Places {
        room,
        first_baseline,
        slots,
    } = places;
    let mut out: Vec<Line> = Vec::new();
    for piece in pieces {
        let Wrapped {
            mut line,
            spans: line_spans,
            first,
            content,
            slot,
        } = piece;
        let slot = match slots.map(|slots| slots.get(slot)) {
            Some(None) => return (out, true),
            found => found.flatten(),
        };
        let sized = sizing_spans(&line_spans, l.end);
        (line.leading, line.em_top) = line_measures(&sized, ps);
        line.baseline = match (slot, out.last().or(above), room) {
            (Some(slot), ..) => slot.baseline,
            (None, Some(previous), _) => {
                let space = f64::from(if first {
                    space_after + ps.space_before
                } else {
                    0.0
                });
                if vertical {
                    // The previous column's leading, from its right edge to this one's.
                    previous.baseline + previous.top + previous.leading + space - line.top
                } else {
                    let above = (previous.baseline, previous.leading, previous.em_top);
                    next_baseline(above, ps, line.leading, line.em_top) + space
                }
            }
            (None, None, None) => 0.0,
            // The first column's center: the first baseline's offset less half the cap height
            // or the size inside the box's right edge.
            (None, None, Some((_, across))) if vertical => {
                let (offset, half) = first_offset(&sized, ps, first_baseline);
                offset - half - across
            }
            (None, None, Some(_)) => first_offset(&sized, ps, first_baseline).0,
        };
        if let Some((_, across)) = room {
            let hidden = if vertical {
                -line.baseline - line.bottom < -OVERFLOW_SLACK
            } else {
                line.baseline > across + OVERFLOW_SLACK
            };
            if hidden {
                return (out, true);
            }
        }
        let indent = if first { ps.first_line_indent } else { 0.0 };
        let (indent, start, end) = (
            f64::from(indent),
            f64::from(ps.start_indent),
            f64::from(ps.end_indent),
        );
        // A right-to-left paragraph measures its start and first-line indents from the right, its
        // end indent from the left.
        let rtl = !vertical && ps.direction == Direction::RightToLeft;
        let left = match room {
            // A point: each line aligned on it, then the first line moved by its indent.
            None if rtl => {
                -indent
                    + match ps.alignment.unjustified() {
                        Alignment::Center => -line.width / 2.0,
                        Alignment::Right => -line.width - start,
                        _ => end,
                    }
            }
            None => {
                indent
                    + match ps.alignment.unjustified() {
                        Alignment::Center => -line.width / 2.0,
                        Alignment::Right => -line.width - end,
                        _ => start,
                    }
            }
            // A box: each line aligned between its indents. A shape: in its slot.
            Some((along, _)) => {
                let (from, along) = slot.map_or((0.0, along), |s| (s.left, s.width));
                let (lo, hi) = if rtl {
                    (end, along - start - indent)
                } else {
                    (start + indent, along - end)
                };
                let width = content.1 - content.0;
                let at = match ps.alignment.unjustified() {
                    Alignment::Center => (lo + hi - width) / 2.0,
                    Alignment::Right => hi - width,
                    _ => lo,
                };
                from + at - content.0
            }
        };
        line.left = left;
        for g in &mut line.glyphs {
            g.along = (g.along.0 + left, g.along.1 + left);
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
        out.push(line);
    }
    (out, false)
}

/// The spans that size the line set from `spans`: those with text, else the one at `end`, its
/// return's.
fn sizing_spans(spans: &[Span], end: usize) -> Vec<&Span> {
    let mut sized: Vec<&Span> = spans.iter().filter(|s| !s.text.is_empty()).collect();
    if sized.is_empty() {
        sized.extend(spans.get(end));
    }
    sized
}

/// The leading of a line of spans `sized` in paragraph style `ps`, the largest of theirs, and the
/// top of its highest em box (see [`Line::em_top`]).
fn line_measures(sized: &[&Span], ps: &ParagraphStyle) -> (f64, f64) {
    let leading = (sized.iter())
        .map(|s| s.style.leading.unwrap_or(ps.auto_leading * s.style.size))
        .fold(0.0, f32::max);
    let em_top = (sized.iter())
        .map(|s| {
            let (size, _) = s.style.placed_size(false);
            -f64::from(vertical::em_top(&s.style.font))
                * f64::from(size)
                * f64::from(s.style.vertical_scale)
        })
        .fold(0.0, f64::min);
    (f64::from(leading), em_top)
}

/// The baseline of a line of horizontal type below another, given that one's baseline, leading and
/// the top of its highest em box, from the line's own `leading` and `em_top`, as its leading type
/// measures it (see [`LeadingType`]).
fn next_baseline(
    (above, above_leading, above_top): (f64, f64, f64),
    ps: &ParagraphStyle,
    leading: f64,
    em_top: f64,
) -> f64 {
    if ps.leading_type == LeadingType::TopToTop {
        // The line above's leading, from its em box's top to this one's.
        above + above_top + above_leading - em_top
    } else {
        above + leading
    }
}

/// A box's first baseline below its top for a first line of `spans` in paragraph style `ps`, as
/// `first` says (see [`FirstBaseline`]). Also how far that baseline is right of the first
/// column's center in vertical type: half the largest cap height, or under Leading half the
/// largest size.
fn first_offset(spans: &[&Span], ps: &ParagraphStyle, first: FirstBaseline) -> (f64, f64) {
    let (mut offset, mut cap, mut em) = (0.0_f64, 0.0_f64, 0.0_f64);
    for s in spans {
        let st = &s.style;
        let m = st.font.metrics();
        let size = f64::from(st.placed_size(false).0);
        let measure = match first.mode {
            FirstBaselineMode::Ascent => {
                let bold = if st.faux_bold {
                    f64::from(FAUX_BOLD) / 2.0 * size
                } else {
                    0.0
                };
                f64::from(m.d_height) * size + bold
            }
            FirstBaselineMode::CapHeight => f64::from(m.cap_height) * size,
            FirstBaselineMode::Leading => {
                f64::from(st.leading.unwrap_or(ps.auto_leading * st.size))
            }
            FirstBaselineMode::XHeight => f64::from(m.x_height) * size,
        };
        offset = offset.max(measure);
        cap = cap.max(f64::from(m.cap_height) * size);
        em = em.max(size);
    }
    if first.offset > 0.0 {
        offset = f64::from(first.offset);
    }
    let half = match first.mode {
        FirstBaselineMode::Leading => em / 2.0,
        _ => cap / 2.0,
    };
    (offset, half)
}

/// A line as wrapped in a box: set, with its spans (see [`breaks::LineSpans`]), whether it
/// starts its paragraph, where the text that it is aligned by starts and ends along it, and, in a
/// shape, which of its paragraph's slots it takes.
struct Wrapped {
    line: Line,
    spans: Vec<Span>,
    first: bool,
    content: (f64, f64),
    slot: usize,
}

/// How long a line may be, in pixels, and its tab stops.
#[derive(Clone, Copy, Debug)]
struct Room {
    length: f64,
    tabs: Tabs,
}

impl Room {
    /// A room `length` pixels long that starts `before` pixels after the frame's edge.
    fn new(length: f64, before: f64) -> Room {
        Room {
            length,
            tabs: Tabs::new(before),
        }
    }
}

/// The tab stops of a line, or of a part of it between tabs: every [`TAB_STOPS`] from the frame's
/// edge.
#[derive(Clone, Copy, Debug)]
struct Tabs {
    /// How far from that edge the line starts.
    before: f64,
    /// For a part of a line, the largest size on the whole line, which characters are aligned
    /// against.
    largest: Option<f64>,
    /// Whether it is a part that follows a tab: its first mark doesn't hang.
    follows: bool,
}

impl Tabs {
    /// The stops of a line that starts `before` pixels after the frame's edge.
    fn new(before: f64) -> Tabs {
        Tabs {
            before,
            largest: None,
            follows: false,
        }
    }

    /// The same stops for a line that starts `by` pixels further.
    fn moved(self, by: f64) -> Tabs {
        Tabs {
            before: self.before + by,
            ..self
        }
    }

    /// How long a tab is `pen` pixels after the line's start: it reaches the next stop, never one
    /// it is already at.
    fn width(&self, pen: f64) -> f64 {
        let at = self.before + pen;
        (((at + STOP_SLACK) / TAB_STOPS).floor() + 1.0) * TAB_STOPS - at
    }
}

/// Whether `spans` hold a tab.
fn tabbed(spans: &[Span]) -> bool {
    spans.iter().any(|s| s.text.contains('\t'))
}

/// The lines that `l`, a line ended by a return, makes in a box or a shape, its lines as long as
/// `rooms`, the last one for every line after it, in paragraph style `ps`, as its composer breaks
/// them. The every-line composer chooses every break at once, for at most `most_lines` lines, and
/// may squeeze a ragged line or set the paragraph at 98 % or 101 % (see `compose.rs`); it leaves a
/// paragraph with a character, or a No Break run, wider than a line to the single-line composer.
/// The second value says whether text is left that doesn't fit.
///
/// The single-line composer takes as many characters on each line as fit between its indents,
/// and ends it at the last place it may break before the first one that doesn't fit (see
/// [`breaks::may_break`], [`breaks::word_breaks`], [`breaks::ellipsis_breaks`] and
/// [`Kinsoku`]), or before that character when there is none: a ragged line never runs past its
/// edge. A character fits without the space after it. Breaking spaces where a line wraps stay at
/// its end and take no room. A line whose first character doesn't fit isn't set, nor one that
/// would end between two characters in No Break: it and the text after it don't fit in the box.
///
/// In a shape, a line that neither a word nor a hyphenated part of one fits is left empty; a word
/// that fits none of the lines left is cut in the first that one of its characters fits.
///
/// The word that doesn't fit is hyphenated instead, at the last of its break points that leaves
/// the line fitting with its hyphen (see `hyphen.rs`), unless:
///
/// * the line isn't justified and would end within the hyphenation zone of its edge without
///   that word;
/// * the lines before it already end with as many hyphens in a row as the paragraph allows.
///
/// A justified line fits when it fits shrunk to the minimum of every spacing, and is then set to
/// the box's width (see `justify.rs`); one that only fits so is weighed against the line one
/// break shorter, stretched, and the cheaper is kept. The paragraph's last line, justified with
/// [`Alignment::JustifyAll`] only, doesn't shrink; a line ended by a soft return is justified.
///
/// `hyphenation` holds the patterns of each language, and gathers the languages of words that
/// would have been hyphenated but have none.
fn wrap(
    l: &breaks::LineSpans,
    ps: &ParagraphStyle,
    optical: &mut Optical,
    vertical: bool,
    rooms: &[Room],
    most_lines: Option<usize>,
    hyphenation: (&Dictionaries, &mut Vec<Language>),
) -> Result<(Vec<Wrapped>, bool)> {
    let (dictionaries, unhyphenated) = hyphenation;
    let chars: Vec<char> = l.spans.iter().flat_map(|s| s.text.chars()).collect();
    // Each character's span.
    let mut span_of = Vec::with_capacity(chars.len());
    for (i, s) in l.spans.iter().enumerate() {
        span_of.extend(std::iter::repeat_n(i, s.text.chars().count()));
    }
    let block = |i: usize| vertical && l.spans[span_of[i]].style.tate_chu_yoko;
    let words = breaks::word_breaks(&chars);
    let ellipses = breaks::ellipsis_breaks(&chars);
    // Whether a line may end before character `i`: never inside a Tate-Chu-Yoko block or between
    // two characters set in No Break, nor where the paragraph's kinsoku set forbids it.
    let breakable = |i: usize| {
        i > 0
            && i < chars.len()
            && (breaks::may_break(chars[i - 1], chars[i]) || words[i] || ellipses[i])
            && !(block(i - 1) && block(i))
            && !unbroken(&l.spans, &span_of, i)
            && !ps.kinsoku.forbids(chars[i - 1], chars[i])
    };
    let blank = |i: usize| chars.get(i).is_some_and(|&c| breaks::breaking_space(c));
    // Whether character `i` may hang past the end of the line it ends (see [`Burasagari`]).
    let hangs = |i: usize| ps.kinsoku.hangs(ps.burasagari, chars[i]);
    // A justified paragraph's lines hold their kashidas, one tatweel each.
    let lengthen = match ps.alignment.justified() {
        true => ps.kashida_width.reserved(),
        false => Lengthen::default(),
    };
    // A line's tabs are measured anew where it starts.
    let tabs = rooms.first().map_or(Tabs::new(0.0), |r| r.tabs);
    let (whole, measures) = set_line(&l.spans, l.end, ps, lengthen, optical, vertical, tabs)?;
    let mut setter = Setter {
        l,
        ps,
        vertical,
        rooms,
        slot: 0,
        chars: &chars,
        span_of: &span_of,
        whole: Some(whole),
        end_justified: ps.alignment == Alignment::JustifyAll || !l.last,
        scale: 1.0,
    };
    // An empty line, as either composer sets it.
    if chars.is_empty() {
        let line = setter.set(0, 0, false, true, optical)?;
        return Ok((line.into_iter().collect(), false));
    }
    if ps.composer == Composer::EveryLine {
        let hyphenation = (dictionaries, &mut *unhyphenated);
        let lines = (&measures[..], most_lines);
        let composed = every_line(&setter, lines, &breakable, optical, hyphenation)?;
        if let Some(composed) = composed {
            // A paragraph set narrowed or widened is set with its glyph scaling scaled so.
            let scaled;
            let mut scaled_setter;
            let setter = if composed.scale == 1.0 {
                &mut setter
            } else {
                scaled = ParagraphStyle {
                    glyph_scaling: ps.glyph_scaling.map(|g| g * composed.scale as f32),
                    ..ps.clone()
                };
                scaled_setter = Setter {
                    ps: &scaled,
                    whole: None,
                    scale: composed.scale,
                    ..setter
                };
                &mut scaled_setter
            };
            let mut out = Vec::new();
            let mut start = 0;
            for (end, hyphenated, slot) in composed.ends {
                setter.slot = slot;
                out.extend(setter.set(start, end, hyphenated, true, optical)?);
                start = end;
            }
            return Ok((out, start < chars.len()));
        }
    }
    // The flex of the text of characters `from..to` after its last tab, without the spaces it
    // ends on.
    let flex_of = |from: usize, to: usize| {
        let end = (from..to)
            .rev()
            .find(|&i| !blank(i))
            .map_or(from, |i| i + 1);
        let from = (from..end)
            .rev()
            .find(|&i| chars[i] == '\t')
            .map_or(from, |i| i + 1);
        let first = measures.partition_point(|m| m.index < from);
        let last = measures.partition_point(|m| m.index < end);
        Flex::of(&measures[first..last])
    };
    let settings = &ps.hyphenation;
    let justified = ps.alignment.justified();
    let mut out = Vec::new();
    let mut start = 0;
    let mut hyphens_in_a_row = 0;
    // In a shape, the first slot that only some characters of the next word fit, while a later one
    // that it fits is looked for; then whether there is none, and the word is cut in that slot.
    let mut unfit = None;
    let mut cut_here = rooms.len() < 2;
    loop {
        let (room, tabs) = (setter.room(start), setter.tabs(start));
        // The longest stretch from `start` that fits, ending where it may break: the character
        // that doesn't fit, the last two breaks before it, and where the line's text would end
        // at each. Justified, what the line may shrink counts.
        let from = measures.partition_point(|m| m.index < start);
        let narrow =
            (measures.get(from)).is_some_and(|m| !blank(m.index) && m.width > room + FIT_SLACK);
        if narrow && cut_here {
            return Ok((out, true));
        }
        // Its first and last characters are as long as they are at a line's start and end.
        let first = measures.get(from).filter(|m| !blank(m.index));
        let mut width = -first.map_or(0.0, |m| m.edges.0);
        let (mut text_end, mut flex) = (0.0, Flex::default());
        let (mut over, mut last, mut previous) = (None, None, None);
        // What the characters so far may lose for one their kinsoku set pushes in.
        let mut inside = 0.0;
        // The same where the line would stop fitting without shrinking, for a last line.
        let mut unshrunk = None;
        for m in &measures[from..] {
            if m.index > start && breakable(m.index) {
                previous = last;
                last = Some((m.index, text_end));
            }
            // Only the text after a line's last tab is spread or shrunk.
            if m.kind == Kind::Tab {
                width += tabs.width(width);
                (flex, inside) = (Flex::default(), 0.0);
                continue;
            }
            if !blank(m.index) && m.index > start {
                let mut with = flex;
                with.push(m);
                let mut give = if justified { with.shrink(ps) } else { 0.0 };
                if pushes_in(ps, chars[m.index - 1], chars[m.index]) {
                    give += inside + m.aki.lead + m.aki.end;
                }
                // A mark that may hang needs no room at the line's end.
                let needs = if hangs(m.index) {
                    0.0
                } else {
                    m.width - m.edges.1
                };
                if width + needs > room + FIT_SLACK && unshrunk.is_none() {
                    unshrunk = Some((m.index, last, previous));
                }
                if width + needs - give > room + FIT_SLACK {
                    over = Some(m.index);
                    break;
                }
            }
            if !blank(m.index) {
                text_end = width + m.width - m.edges.1;
                inside += m.aki.dots + m.aki.shrink;
            }
            flex.push(m);
            width += m.width + m.after;
        }
        // The rest of the text fits only shrunk: the paragraph's last line doesn't shrink.
        if let (None, Some(at), true, false) = (over, unshrunk, justified, setter.end_justified) {
            (over, last, previous) = (Some(at.0), at.1, at.2);
        }
        // Where the line may end, best first: the overflowing word's hyphenation points, then
        // the last break, or the overflowing character, then the breaks before.
        let mut ends: Vec<(usize, bool)> = Vec::new();
        if let Some(over) = over {
            let zoned =
                !justified && last.is_some_and(|(_, end)| room - end <= f64::from(settings.zone));
            let allowed = settings.enabled && !zoned && hyphens_in_a_row < settings.most_in_a_row();
            // The word the character belongs to, or the one it follows, as a comma does.
            let at = (start..=over)
                .rev()
                .take_while(|&i| !blank(i))
                .find(|&i| hyphen::in_word(chars[i]));
            let word = at
                .and_then(|at| hyphen::word_at(&chars, at))
                .filter(|_| allowed)
                .filter(|w| hyphen::hyphenable(&chars, w, settings))
                .filter(|w| cuttable(&l.spans, &span_of, w));
            if let (Some(word), Some(at)) = (word, at) {
                let language = l.spans[span_of[at]].style.language;
                match dictionaries.get(language) {
                    Some(patterns) => {
                        let after = last.map_or(start, |(b, _)| b);
                        let cluster = |p: usize| measures.binary_search_by_key(&p, |m| m.index);
                        let points = hyphen::points(&chars, &word, settings, patterns);
                        ends.extend(
                            points
                                .into_iter()
                                .rev()
                                .filter(|&p| p > after && p <= over && cluster(p).is_ok())
                                .filter(|&p| !unbroken(&l.spans, &span_of, p))
                                .map(|p| (p, true)),
                        );
                    }
                    None if !unhyphenated.contains(&language) => unhyphenated.push(language),
                    None => {}
                }
            }
        }
        // In a shape, a slot that neither a word nor a hyphenated part of one fits stays empty.
        if !cut_here && (narrow || (over.is_some() && last.is_none() && ends.is_empty())) {
            if !narrow {
                unfit.get_or_insert(setter.slot);
            }
            // The last length is for the lines past the slots.
            cut_here = setter.slot + 2 >= rooms.len();
            setter.slot += 1;
            if let (true, Some(first)) = (cut_here, unfit) {
                setter.slot = first;
            }
            continue;
        }
        let end = match (over, last) {
            // Characters kept together that no line fits: they and the text after them are hidden.
            (Some(over), None) if ends.is_empty() && unbroken(&l.spans, &span_of, over) => {
                return Ok((out, true));
            }
            (None, _) => chars.len(),
            (Some(_), Some((b, _))) => b,
            (Some(over), None) => over,
        };
        // Justified, a line that only fits shrunk against the one a break shorter, stretched.
        if let (true, Some(_), Some((b, at_b)), Some((b0, at_b0))) =
            (justified, over, last, previous)
        {
            let fill = |to: usize, text: f64| Fill::new(flex_of(start, to), room - text, ps);
            if at_b > room && fill(b0, at_b0).cost(ps) < fill(b, at_b).cost(ps) {
                ends.push((b0, false));
            }
        }
        ends.push((end, false));
        ends.extend(
            (start + 1..end)
                .rev()
                .filter(|&i| breakable(i) && !ends.contains(&(i, false)))
                .map(|i| (i, false))
                .collect::<Vec<_>>(),
        );
        // Set as it is: the first end that leaves the line fitting, else the last one.
        let count = ends.len();
        for (k, &(end, hyphenated)) in ends.iter().enumerate() {
            let Some(wrapped) = setter.set(start, end, hyphenated, k + 1 == count, optical)? else {
                continue;
            };
            out.push(wrapped);
            hyphens_in_a_row = if hyphenated { hyphens_in_a_row + 1 } else { 0 };
            if end == chars.len() {
                return Ok((out, false));
            }
            start = end;
            setter.slot += 1;
            (unfit, cut_here) = (None, setter.slot + 1 >= rooms.len());
            break;
        }
    }
}

/// Whether characters `i - 1` and `i`, each in the span of `spans` that `span_of` says, are both
/// set in No Break: a line doesn't end between them.
fn unbroken(spans: &[Span], span_of: &[usize], i: usize) -> bool {
    let set = |i: usize| spans[span_of[i]].style.no_break;
    i > 0 && i < span_of.len() && set(i - 1) && set(i)
}

/// Whether No Break leaves a place in `word` for a hyphen (see [`unbroken`]).
fn cuttable(spans: &[Span], span_of: &[usize], word: &hyphen::Word) -> bool {
    let (first, last) = (word.parts.first(), word.parts.last());
    let whole = first.map_or(0, |p| p.start)..last.map_or(0, |p| p.end);
    whole.skip(1).any(|i| !unbroken(spans, span_of, i))
}

/// What sets the lines of a paragraph wrapped in a box: the paragraph (`l`, its characters, and
/// each one's span), its style, how long its lines are (see [`wrap`]) and which of those rooms
/// the line being set takes, the paragraph set on one line until a line takes it whole, and
/// whether its last line is justified.
struct Setter<'a> {
    l: &'a breaks::LineSpans,
    ps: &'a ParagraphStyle,
    vertical: bool,
    rooms: &'a [Room],
    slot: usize,
    chars: &'a [char],
    span_of: &'a [usize],
    whole: Option<Line>,
    end_justified: bool,
    /// The scale the every-line composer sets the paragraph at (see `compose.rs`): its hanging
    /// marks hang by their width at 100 %.
    scale: f64,
}

impl Setter<'_> {
    /// The room of the line that starts at character `start`, between its indents.
    fn room(&self, start: usize) -> f64 {
        let room = self.rooms.get(self.slot).or(self.rooms.last());
        room.map_or(0.0, |r| r.length) - self.indents(start)
    }

    /// The tab stops of the line that starts at character `start`.
    fn tabs(&self, start: usize) -> Tabs {
        let room = self.rooms.get(self.slot).or(self.rooms.last());
        let tabs = room.map_or(Tabs::new(0.0), |r| r.tabs);
        tabs.moved(self.indents(start) - f64::from(self.ps.end_indent))
    }

    /// What the indents take from the line that starts at character `start`.
    fn indents(&self, start: usize) -> f64 {
        let ps = self.ps;
        let indent = if self.l.first && start == 0 {
            ps.first_line_indent
        } else {
            0.0
        };
        f64::from(ps.start_indent + ps.end_indent + indent)
    }

    /// The line of characters `start..end`, ending with a hyphen or not. After its last tab, it is
    /// set as a line of its own (see [`Setter::fill`]) in the room left past that tab's stop, and
    /// aligned there; before it, or when it ends with a tab, its text is set as it is, from the
    /// line's start. `None` when it runs past its room, unless `anyway`.
    fn set(
        &mut self,
        start: usize,
        end: usize,
        hyphenated: bool,
        anyway: bool,
        optical: &mut Optical,
    ) -> Result<Option<Wrapped>> {
        let (l, ps, vertical) = (self.l, self.ps, self.vertical);
        let (room, tabs) = (self.room(start), self.tabs(start));
        let text = &self.chars[start..end];
        let Some(tab) = text.iter().rposition(|&c| c == '\t') else {
            return self.fill((start, end), hyphenated, anyway, (room, tabs), optical);
        };
        let mut spans = cut(&l.spans, start..end);
        let largest = Some(largest_size(&spans));
        let tabs = Tabs { largest, ..tabs };
        // The text up to the last tab, or all of it when only spaces follow that tab.
        let ends_there = text[tab..].iter().all(|&c| breaks::breaking_space(c));
        let mut set_head = |to: usize| -> Result<(Line, (f64, f64))> {
            let head = cut(&l.spans, start..to);
            let text = &self.chars[start..to];
            let mut set = |tabs| {
                let lengthen = Lengthen::default();
                set_line(&head, l.end, ps, lengthen, optical, vertical, tabs)
                    .map(|(line, m)| (line, content(&m, text, false, self.scale)))
            };
            let (line, extent) = set(tabs)?;
            // The stops stay where they are when the line's first mark hangs before its start.
            match extent.0 == 0.0 || right_to_left(ps, vertical) {
                true => Ok((line, extent)),
                false => set(tabs.moved(-extent.0)),
            }
        };
        let (mut head, extent) = set_head(if ends_there { end } else { start + tab + 1 })?;
        let hung = if right_to_left(ps, vertical) {
            0.0
        } else {
            extent.0
        };
        let left = room + hung - head.width;
        let (needs, room_needed) = match ends_there {
            true => (extent.1 - extent.0, room),
            false => (0.0, left),
        };
        if needs > room_needed + FIT_SLACK && !anyway {
            return Ok(None);
        }
        let mut line = if ends_there || left <= 0.0 {
            if !ends_there {
                head = set_head(end)?.0;
            }
            if right_to_left(ps, vertical) {
                head.shift(room - head.width, vertical);
                head.content = (room - extent.1, room - extent.0);
            } else {
                head.content = extent;
            }
            head
        } else {
            let tabs = Tabs {
                follows: true,
                ..tabs.moved(head.width)
            };
            let place = (left, tabs);
            let tail = (start + tab + 1, end);
            let Some(tail) = self.fill(tail, hyphenated, anyway, place, optical)? else {
                return Ok(None);
            };
            let (mut line, extent) = (tail.line, tail.content);
            let width = extent.1 - extent.0;
            let at = match ps.alignment.unjustified() {
                Alignment::Center => (left - width) / 2.0,
                Alignment::Right => left - width,
                _ => 0.0,
            };
            if hyphenated {
                spans[self.span_of[end - 1]].text.push('-');
            }
            if right_to_left(ps, vertical) {
                line.shift(at - extent.0, vertical);
                head.shift(room - head.width, vertical);
                head.content = (at, room);
                head.width = room;
            } else {
                let at = head.width + at;
                line.shift(at - extent.0, vertical);
                head.content = (hung, at + width);
                head.width = at - extent.0 + line.width;
            }
            head.absorb(line);
            head
        };
        line.text = self.chars[start..end].iter().collect();
        line.hyphenated = hyphenated;
        Ok(Some(Wrapped {
            line,
            spans,
            first: l.first && start == 0,
            // It fills its room, whatever its alignment.
            content: (hung, hung + room),
            slot: self.slot,
        }))
    }

    /// The text of characters `start..end`, without tabs, ending with a hyphen or not, as a line
    /// in a room `room` pixels long. Justified, or run past its room by the every-line composer,
    /// it is set again at the spacing that fills its room, then once more for what shaping
    /// changed. Justified, it runs past its room when it does with a tatweel per Arabic-script
    /// word part (see `kashida.rs`). `None` when it runs past its room, unless `anyway`.
    fn fill(
        &mut self,
        (start, end): (usize, usize),
        hyphenated: bool,
        anyway: bool,
        (room, tabs): (f64, Tabs),
        optical: &mut Optical,
    ) -> Result<Option<Wrapped>> {
        let (l, ps, vertical) = (self.l, self.ps, self.vertical);
        let wrapped = end < self.chars.len();
        let justify = ps.alignment.justified() && (wrapped || self.end_justified);
        let every_line = ps.composer == Composer::EveryLine;
        let mut spans = cut(&l.spans, start..end);
        let mut text = self.chars[start..end].to_vec();
        if hyphenated {
            spans[self.span_of[end - 1]].text.push('-');
            text.push('-');
        }
        let mut reserved = match justify {
            true => ps.kashida_width.reserved(),
            false => Lengthen::default(),
        };
        // The whole line when it is the last and fits as it is, else the line set again: in a
        // justified paragraph the whole line holds kashidas, which an unjustified line doesn't.
        // Also, when the line's last mark hangs past its room (see [`Burasagari`]), its width,
        // and the rooms its mojikumi set gives (see [`japanese::Aki`]).
        let mut plain = Vec::new();
        let (mut line, mut extent, mut flex, hang, rooms) = match self.whole.take() {
            Some(line)
                if start == 0
                    && !wrapped
                    && !ps.alignment.justified()
                    && !ps.roman_hanging
                    && !text.last().is_some_and(|&c| breaks::breaking_space(c))
                    && line.width <= room + FIT_SLACK =>
            {
                let width = line.width;
                (
                    line,
                    (0.0, width),
                    Flex::default(),
                    None,
                    japanese::Aki::default(),
                )
            }
            _ => {
                let (line, measures) =
                    set_line(&spans, l.end, ps, reserved, optical, vertical, tabs)?;
                let extent = content(&measures, &text, hyphenated, self.scale);
                let last = text.iter().rposition(|&c| !breaks::breaking_space(c));
                let hang = last
                    .filter(|&i| ps.kinsoku.hangs(ps.burasagari, text[i]))
                    .filter(|_| extent.1 - extent.0 > room + FIT_SLACK)
                    .and_then(|i| measures.iter().find(|m| m.index == i))
                    .map(|m| m.width);
                let rooms = line_rooms(&measures, &text);
                let flex = text_flex(&measures, &text);
                plain = measures;
                (line, extent, flex, hang, rooms)
            }
        };
        // A line that takes in a character its kinsoku set keeps off the next line's start
        // loses what it runs past its room from the rooms its mojikumi set gives.
        let last = text.iter().rposition(|&c| !breaks::breaking_space(c));
        let pushed =
            hang.is_none() && last.is_some_and(|i| i > 0 && pushes_in(ps, text[i - 1], text[i]));
        let over = extent.1 - extent.0 - room;
        if pushed && over > FIT_SLACK {
            reserved.aki = japanese::Moved::shrunk(over, rooms);
            let (set, measures) = set_line(&spans, l.end, ps, reserved, optical, vertical, tabs)?;
            (line, extent, flex) = (
                set,
                content(&measures, &text, hyphenated, self.scale),
                text_flex(&measures, &text),
            );
        }
        // A hanging mark takes the room past the line's edge. The line is spread to fill its room
        // without it, but a justified line under Regular burasagari stays as it is.
        let room = room + hang.unwrap_or(0.0);
        let unspread = hang.is_some() && justify && ps.burasagari == Burasagari::Regular;
        let give = match (justify, ps.composer) {
            (false, _) => 0.0,
            (true, Composer::SingleLine) => flex.shrink(ps),
            (true, Composer::EveryLine) => flex.shrink_twice(ps),
        };
        if extent.1 - extent.0 - give > room + FIT_SLACK && !anyway {
            return Ok(None);
        }
        let squeeze = every_line && extent.1 - extent.0 > room + FIT_SLACK;
        if (justify || squeeze || hang.is_some()) && !unspread {
            // Set with its kashidas, one per word. The slack goes to them first, up to their
            // longest, then to the word spaces; in an Arabic line without word spaces, to the
            // gaps between letters that don't join, or nowhere. A line that shrinks shrinks its
            // spacings.
            let mut lengthen = reserved;
            let mut stretch = 0.0;
            if justify {
                lengthen = Lengthen {
                    aki: reserved.aki,
                    ..ps.kashida_width.drawn()
                };
                let (set, measures) =
                    set_line(&spans, l.end, ps, lengthen, optical, vertical, tabs)?;
                (line, extent, flex) = (
                    set,
                    content(&measures, &text, hyphenated, self.scale),
                    text_flex(&measures, &text),
                );
                stretch = line_rooms(&measures, &text).stretch;
            }
            let mut slack = room - (extent.1 - extent.0);
            // Kashidas that don't all fit whole: as many as do, with what the line may shrink.
            let count = line.kashida_count;
            if justify && ps.kashida_width.whole() && count > 0 {
                let each = line.kashidas / count as f64;
                let fitting = (slack + line.kashidas + flex.shrink(ps) + FIT_SLACK) / each;
                if fitting < count as f64 {
                    lengthen.most = fitting.max(0.0) as usize;
                    let (set, measures) =
                        set_line(&spans, l.end, ps, lengthen, optical, vertical, tabs)?;
                    (line, extent, flex) = (
                        set,
                        content(&measures, &text, hyphenated, self.scale),
                        text_flex(&measures, &text),
                    );
                    slack = room - (extent.1 - extent.0);
                }
            } else if line.kashidas > 0.0 && slack > 0.0 {
                let extra = slack.min(line.kashidas * (ps.kashida_width.most() - 1.0));
                lengthen.tatweels += extra / line.kashidas;
                slack -= extra;
            }
            // Under a mojikumi set, the space it lets a justified line widen first.
            if justify && !pushed && slack > FIT_SLACK && stretch > 0.0 {
                lengthen.aki.stretch = (slack / stretch).min(1.0);
                let (set, measures) =
                    set_line(&spans, l.end, ps, lengthen, optical, vertical, tabs)?;
                (line, extent, flex) = (
                    set,
                    content(&measures, &text, hyphenated, self.scale),
                    text_flex(&measures, &text),
                );
                slack = room - (extent.1 - extent.0);
            }
            if justify && kashida::joined(&text) && !flex.has_spaces() && slack >= 0.0 {
                let gaps = line.gaps;
                if gaps > 0 && slack > 0.0 {
                    lengthen.gaps = slack / gaps as f64;
                }
                let (set, measures) =
                    set_line(&spans, l.end, ps, lengthen, optical, vertical, tabs)?;
                (line, extent) = (set, content(&measures, &text, hyphenated, self.scale));
            } else {
                let mut fill = Fill::new(flex, slack, ps);
                for _ in 0..2 {
                    let style = fill.style(ps);
                    let (set, measures) =
                        set_line(&spans, l.end, &style, lengthen, optical, vertical, tabs)?;
                    (line, extent) = (set, content(&measures, &text, hyphenated, self.scale));
                    let rest = room - (extent.1 - extent.0);
                    if rest.abs() < 0.01 {
                        break;
                    }
                    flex = text_flex(&measures, &text);
                    fill = Fill::new(flex, rest, &style);
                }
            }
        }
        if justify {
            // Filled, the line ends with the spaces it ends on as wide as they are unfilled.
            let kept = text.iter().rposition(|&c| !breaks::breaking_space(c));
            let trailing: f64 = (plain.iter())
                .filter(|m| kept.is_none_or(|kept| m.index > kept))
                .map(|m| m.width)
                .sum();
            line.width = extent.1 + trailing;
        }
        line.text = self.chars[start..end].iter().collect();
        (line.hyphenated, line.content) = (hyphenated, extent);
        Ok(Some(Wrapped {
            line,
            spans,
            first: l.first && start == 0,
            content: extent,
            slot: self.slot,
        }))
    }
}

/// The every-line composer's lines of the paragraph `setter` sets, whose characters `measures`
/// measure on one line, in at most `most_lines` lines, where `breakable` says a line may end (see
/// `compose.rs`): where each line ends and whether with a hyphen, and the scale the paragraph is
/// set at; `None` when a character, or characters kept together by No Break, are wider than a
/// line.
/// `hyphenation` holds the patterns of each language, and gathers the languages without patterns
/// of words that a line wraps before or cuts, which might have been hyphenated.
fn every_line(
    setter: &Setter,
    (measures, most_lines): (&[Measure], Option<usize>),
    breakable: &dyn Fn(usize) -> bool,
    optical: &mut Optical,
    hyphenation: (&Dictionaries, &mut Vec<Language>),
) -> Result<Option<compose::Composed>> {
    let (dictionaries, unhyphenated) = hyphenation;
    let (l, ps, chars) = (setter.l, setter.ps, setter.chars);
    let settings = &ps.hyphenation;
    let blank: Vec<bool> = chars.iter().map(|&c| breaks::breaking_space(c)).collect();
    let cluster = |p: usize| measures.binary_search_by_key(&p, |m| m.index).is_ok();
    // The hyphenation points of every word, each hyphen as wide as in the span of the character
    // before it; the words without patterns, with their languages.
    let mut hyphens = HashMap::new();
    let mut widths: HashMap<usize, f64> = HashMap::new();
    let mut unpatterned = Vec::new();
    let mut i = 0;
    while settings.enabled && i < chars.len() {
        let Some(word) = hyphen::word_at(chars, i) else {
            i += 1;
            continue;
        };
        let end = word.parts.last().map_or(i + 1, |p| p.end);
        if hyphen::hyphenable(chars, &word, settings) && cuttable(&l.spans, setter.span_of, &word) {
            let language = l.spans[setter.span_of[i]].style.language;
            match dictionaries.get(language) {
                Some(patterns) => {
                    let last_word = l.last && !chars[end..].iter().any(|&c| hyphen::in_word(c));
                    for p in hyphen::points(chars, &word, settings, patterns) {
                        if !cluster(p) || unbroken(&l.spans, setter.span_of, p) {
                            continue;
                        }
                        let span = setter.span_of[p - 1];
                        let width = match widths.get(&span) {
                            Some(&width) => width,
                            None => {
                                let dash = Span::new("-", l.spans[span].style.clone());
                                let (line, _) = set_line(
                                    &[dash],
                                    0,
                                    ps,
                                    Lengthen::default(),
                                    optical,
                                    setter.vertical,
                                    Tabs::new(0.0),
                                )?;
                                widths.insert(span, line.width);
                                line.width
                            }
                        };
                        hyphens.insert(p, compose::Hyphen { width, last_word });
                    }
                }
                None => unpatterned.push((i..end, language)),
            }
        }
        i = end;
    }
    let breaks: Vec<bool> = (0..chars.len()).map(breakable).collect();
    let kept: Vec<bool> = (0..chars.len())
        .map(|i| unbroken(&l.spans, setter.span_of, i))
        .collect();
    let hanging: Vec<bool> = chars
        .iter()
        .map(|&c| ps.kinsoku.hangs(ps.burasagari, c))
        .collect();
    let pushed: Vec<bool> = (0..chars.len())
        .map(|i| i > 0 && pushes_in(ps, chars[i - 1], chars[i]))
        .collect();
    let paragraph = compose::Paragraph {
        measures,
        blank: &blank,
        hanging: &hanging,
        pushed: &pushed,
        mojikumi: ps.mojikumi != Mojikumi::None,
        breaks: &breaks,
        kept: &kept,
        hyphens: &hyphens,
        rooms: setter.rooms,
        indents: (setter.indents(0), setter.indents(1)),
        end_indent: f64::from(ps.end_indent),
        justified: ps.alignment.justified(),
        end_justified: setter.end_justified,
        most_hyphens: settings.most_in_a_row(),
        most_lines,
        widenable: !ps.alignment.justified() && mostly_cjk(chars),
    };
    let composed = paragraph.compose(ps);
    // A word without patterns that a line wraps before or cuts might have been hyphenated.
    for &(end, ..) in composed.iter().flat_map(|c| &c.ends) {
        let first = (end..chars.len()).find(|&i| !blank[i]).unwrap_or(end);
        let word = unpatterned
            .iter()
            .find(|(w, _)| (w.start < end && end < w.end) || w.start == first);
        if let Some(&(_, language)) = word {
            if !unhyphenated.contains(&language) {
                unhyphenated.push(language);
            }
        }
    }
    Ok(composed)
}

/// Whether more than half of `chars`, whitespace left out, are Chinese, Japanese or Korean.
fn mostly_cjk(chars: &[char]) -> bool {
    let shown = chars.iter().filter(|c| !c.is_whitespace());
    let (cjk, all) = shown.fold((0, 0), |(cjk, all), &c| {
        (cjk + usize::from(vertical::is_cjk(c)), all + 1)
    });
    2 * cjk > all
}

/// Where the text of a wrapped line starts and ends along it, without the breaking spaces it
/// ends on: `measures` are its characters' (`chars`), the last a hyphen the line was broken with
/// when `hyphenated`, set at `scale` (its marks hang by their width at 100 %).
fn content(measures: &[Measure], chars: &[char], hyphenated: bool, scale: f64) -> (f64, f64) {
    let trailing = chars
        .iter()
        .rposition(|&c| !breaks::breaking_space(c))
        .map_or(0, |i| i + 1);
    let kept = || measures.iter().filter(|m| m.index < trailing);
    let (Some(first), Some(last)) = (kept().next(), kept().next_back()) else {
        return (0.0, 0.0);
    };
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for m in kept() {
        lo = lo.min(m.start);
        hi = hi.max(m.start + m.width);
    }
    // Less the marks that hang past its ends (see `hanging.rs`), but not a hyphen the line was
    // broken with. Set at a scale, the first mark hangs by its width at 100 %, and the rest of the
    // line moves with it.
    let Hang { start, more, .. } = first.hang;
    let end = if hyphenated { 0.0 } else { last.hang.end };
    let moved = (start + more) / scale - start;
    (lo + start + moved, hi - end + moved)
}

/// The flex of a line's text (`chars`, its characters as `measures` measure them), without the
/// breaking spaces it ends on.
fn text_flex(measures: &[Measure], chars: &[char]) -> Flex {
    let kept = chars
        .iter()
        .rposition(|&c| !breaks::breaking_space(c))
        .map_or(0, |i| i + 1);
    Flex::of(&measures[..measures.partition_point(|m| m.index < kept)])
}

/// Whether a line that ends with characters `a` and `b` takes `b` in: its paragraph's kinsoku set
/// forbids a line to end between them, and its order pushes in first. Such a line may lose
/// the room its mojikumi set gives (see [`japanese::Aki`]).
fn pushes_in(ps: &ParagraphStyle, a: char, b: char) -> bool {
    ps.kinsoku_order == KinsokuOrder::PushInFirst && ps.kinsoku.forbids(a, b)
}

/// The rooms a mojikumi set gives a line's text (`chars`, its characters as `measures` measure
/// them), without the breaking spaces it ends on: what it may widen first, justified; what it
/// may lose inside; and before and after its last character (see [`japanese::Aki`]).
fn line_rooms(measures: &[Measure], chars: &[char]) -> japanese::Aki {
    let kept = chars
        .iter()
        .rposition(|&c| !breaks::breaking_space(c))
        .map_or(0, |i| i + 1);
    let text = &measures[..measures.partition_point(|m| m.index < kept)];
    let Some((last, inside)) = text.split_last() else {
        return japanese::Aki::default();
    };
    japanese::Aki {
        stretch: inside.iter().map(|m| m.aki.stretch).sum(),
        dots: inside.iter().map(|m| m.aki.dots).sum(),
        shrink: inside.iter().map(|m| m.aki.shrink).sum(),
        lead: last.aki.lead,
        end: last.aki.end,
    }
}

/// `spans` cut to characters `range` of their text, each span kept, empty when it has none.
fn cut(spans: &[Span], range: std::ops::Range<usize>) -> Vec<Span> {
    let mut at = 0;
    spans
        .iter()
        .map(|s| {
            let n = s.text.chars().count();
            let (from, to) = (range.start.clamp(at, at + n), range.end.clamp(at, at + n));
            let text: String = s.text.chars().skip(from - at).take(to - from).collect();
            at += n;
            Span::new(text, s.style.clone())
        })
        .collect()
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
    /// In a column, whether it is set across it in a Tate-Chu-Yoko block (see
    /// [`CharacterStyle::tate_chu_yoko`]).
    block: bool,
    /// The character as typed, if the cluster starts one.
    character: Option<char>,
    /// Its first character's index in the line's characters.
    index: usize,
    /// The piece of text it was shaped in, and its offset in the line's text: in a piece set right
    /// to left, the character drawn after it comes before it in the text.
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

/// A character's room along its line (a Tate-Chu-Yoko block's, for the block), for wrapping.
#[derive(Clone, Copy, Debug)]
struct Measure {
    /// Its first character's index in the line's characters: it holds the characters up to the
    /// next measure's.
    index: usize,
    /// Where it starts along the line, and its length: its advances and the Japanese spacing
    /// around it.
    start: f64,
    width: f64,
    /// The space after it: letter spacing and `spacing`, its tracking and the manual or optical
    /// kerning of the pair it starts.
    after: f64,
    spacing: f64,
    /// What it is, and its advances: what word spacing (a space's) or glyph scaling (another
    /// character's) widens.
    kind: Kind,
    advance: f64,
    /// The unit of letter spacing after it: its font's space, at its size and horizontal scale; 0
    /// after a tab, whose length depends on where its line starts (see [`Tabs`]).
    unit: f64,
    /// How much shorter it is when it starts a line and when it ends one (see
    /// [`japanese::edges`]).
    edges: (f64, f64),
    /// How the space its mojikumi set puts around it may change (see [`japanese::Aki`]).
    aki: japanese::Aki,
    /// How far a box's line hangs past its sides when it starts or ends there, under Roman
    /// hanging punctuation: also in `edges`.
    hang: Hang,
}

/// Whether lines in paragraph style `ps` start at their right end.
fn right_to_left(ps: &ParagraphStyle, vertical: bool) -> bool {
    !vertical && ps.direction == Direction::RightToLeft
}

impl Line {
    /// Moves everything on the line `by` pixels along it, a column when `vertical`.
    fn shift(&mut self, by: f64, vertical: bool) {
        for g in &mut self.glyphs {
            g.along = (g.along.0 + by, g.along.1 + by);
            if vertical {
                g.y += by;
            } else {
                g.x += by;
            }
        }
        for (a, b) in self.reach.iter_mut().flatten() {
            *a += by;
            *b += by;
        }
    }

    /// Takes in what `other`, another part of the same line, draws, already in its place.
    fn absorb(&mut self, other: Line) {
        self.glyphs.extend(other.glyphs);
        for (r, o) in self.reach.iter_mut().zip(other.reach) {
            *r = match (*r, o) {
                (Some((a, b)), Some((c, d))) => Some((a.min(c), b.max(d))),
                (r, o) => r.or(o),
            };
        }
        (self.top, self.bottom) = (self.top.min(other.top), self.bottom.max(other.bottom));
        self.kashidas += other.kashidas;
        self.kashida_count += other.kashida_count;
        self.gaps += other.gaps;
    }
}

/// Sets `spans`, which hold no return, on one line in paragraph style `ps`; an empty line takes
/// the size of span `end`. Its Arabic-script words are lengthened as `lengthen` says (see
/// `kashida.rs`). Each part of it between tabs is set on its own, and starts where the tab before
/// it ends, at one of the stops `tabs`. Also gives each character's room on the line, in the order
/// of the text. Fails when a run can't be shaped.
fn set_line(
    spans: &[Span],
    end: usize,
    ps: &ParagraphStyle,
    lengthen: Lengthen,
    optical: &mut Optical,
    vertical: bool,
    tabs: Tabs,
) -> Result<(Line, Vec<Measure>)> {
    let largest = tabs.largest.unwrap_or_else(|| largest_size(spans));
    let mut set = |spans: &[Span]| set_part(spans, end, ps, lengthen, optical, vertical, largest);
    if !tabbed(spans) {
        let (line, mut measures) = set(spans)?;
        if let Some(first) = measures.first_mut().filter(|_| tabs.follows) {
            first.edges.0 -= first.hang.start;
            (first.hang.start, first.hang.more) = (0.0, 0.0);
        }
        return Ok((line, measures));
    }
    let chars: Vec<char> = spans.iter().flat_map(|s| s.text.chars()).collect();
    let rtl = right_to_left(ps, vertical);
    let mut whole: Option<(Line, Vec<Measure>)> = None;
    let mut start = 0;
    // Each part, with the tab that ends it.
    for part in chars.split_inclusive(|&c| c == '\t') {
        let to = start + part.len();
        let (mut line, mut measures) = set(&cut(spans, start..to))?;
        for m in &mut measures {
            m.index += start;
        }
        let before = whole.as_ref().map_or(0.0, |(line, _)| line.width);
        if let Some(tab) = measures.last_mut().filter(|m| m.kind == Kind::Tab) {
            let width = tabs.width(before + line.width);
            tab.width = width;
            // The span of the tab reaches as far as it does.
            let mut at = 0;
            let holds = |s: &Span| {
                at += s.text.chars().count();
                at >= to
            };
            let span = spans.iter().position(holds).unwrap_or(0);
            if rtl {
                line.shift(width, vertical);
                let index = tab.index;
                for m in measures.iter_mut().filter(|m| m.index != index) {
                    m.start += width;
                }
                if let Some(Some(reach)) = line.reach.get_mut(span) {
                    reach.0 = 0.0;
                }
            } else if let Some(Some(reach)) = line.reach.get_mut(span) {
                reach.1 = line.width + width;
            }
            line.width += width;
        }
        whole = Some(match whole {
            None => (line, measures),
            Some((mut whole, mut all)) => {
                // Text from right to left goes on to the left of what comes before it.
                if rtl {
                    whole.shift(line.width, vertical);
                    all.iter_mut().for_each(|m| m.start += line.width);
                } else {
                    line.shift(before, vertical);
                    measures.iter_mut().for_each(|m| m.start += before);
                }
                whole.width += line.width;
                whole.absorb(line);
                all.append(&mut measures);
                (whole, all)
            }
        });
        start = to;
    }
    match whole {
        Some((mut line, measures)) => {
            line.content = (0.0, line.width);
            Ok((line, measures))
        }
        None => set(spans),
    }
}

/// Sets `spans`, a line or a part of one with at most a tab at its end, which takes no room, as
/// [`set_line`] does. `largest` is the largest size on the whole line.
fn set_part(
    spans: &[Span],
    end: usize,
    ps: &ParagraphStyle,
    lengthen: Lengthen,
    optical: &mut Optical,
    vertical: bool,
    largest: f64,
) -> Result<(Line, Vec<Measure>)> {
    let clusters = shape_runs(spans, vertical, ps.direction == Direction::RightToLeft)?;
    // The characters, each with its span.
    let typed: Vec<(char, usize)> = match lengthen == Lengthen::default() || vertical {
        true => Vec::new(),
        false => (spans.iter().enumerate())
            .flat_map(|(i, s)| s.text.chars().map(move |c| (c, i)))
            .collect(),
    };
    let (chars, span_of): (Vec<char>, Vec<usize>) = typed.into_iter().unzip();
    // Whether the font draws the letter at `b` of word part `part` as it is after a tatweel: the
    // same glyphs, or none of its own (in a ligature).
    let same = |part: std::ops::Range<usize>, b: usize| {
        let style = &spans[span_of[b]].style;
        let features = style.features();
        let text: String = chars[part.clone()].iter().collect();
        let at: usize = chars[part.start..b].iter().map(|c| c.len_utf8()).sum();
        let mut lengthened = text.clone();
        lengthened.insert(at, '\u{640}');
        let glyphs = |text: &str, at: usize| {
            shape(&style.font, text, &features, style.language)
                .map(|g| g.into_iter().filter(|g| g.cluster == at).map(|g| g.id))
                .map(Iterator::collect::<Vec<u32>>)
        };
        let tatweel = '\u{640}'.len_utf8();
        match (glyphs(&text, at), glyphs(&lengthened, at + tatweel)) {
            (Ok(before), Ok(after)) => before.is_empty() || before == after,
            _ => false,
        }
    };
    // Whether the font takes the letter at `i`, joined to the one before it, apart before letters
    // take their joined forms.
    let mut split = |i: usize| {
        let style = &spans[span_of[i]].style;
        let features = style.features();
        let mut unjoined = features.clone();
        unjoined.extend(["isol", "init", "medi", "fina"].map(|tag| (tag, 0)));
        let apart = |text: &str, at: usize, features: &[(&str, u32)]| {
            shape(&style.font, text, features, style.language)
                .is_ok_and(|g| g.iter().filter(|g| g.cluster == at).count() > 1)
        };
        let after = if kashida::joins_next(&chars, i) {
            "\u{640}"
        } else {
            ""
        };
        let joined = format!("\u{640}{}{after}", chars[i]);
        apart(&chars[i].to_string(), 0, &unjoined)
            && apart(&joined, '\u{640}'.len_utf8(), &features)
    };
    // The letters a kashida follows, and those a gap opens after, by index.
    let points = match lengthen.tatweels > 0.0 {
        true => {
            let mut takes = |part, b| !split(b) && same(part, b);
            let points = kashida::points(&chars, lengthen.parts, &mut takes);
            kashida::first(points, &chars, lengthen.most)
        }
        false => Vec::new(),
    };
    let mut words = chars.split(|&c| breaks::breaking_space(c));
    let gaps = match words.nth(1).is_none_or(<[char]>::is_empty) && words.all(<[char]>::is_empty) {
        true => kashida::gaps(&chars, &mut split),
        false => Vec::new(),
    };
    let (mut kashidas, mut kashida_count) = (0.0, 0);
    let spacing = japanese::spacing(spans, &clusters, ps.mojikumi, vertical);
    let edges = japanese::edges(spans, &clusters, ps.mojikumi, &spacing);
    let last_content = clusters.iter().rposition(|c| c.kind == Kind::Other);
    // Under a mojikumi set, a justified line's letter spacing widens each gap in proportion to
    // the width of the character before it, and only the gaps the set lets it widen.
    let shares = ps.mojikumi != Mojikumi::None && ps.alignment.justified();
    let moved = lengthen.aki;
    let aligned = aligned(spans, largest, vertical);
    let (words, letters, glyph_scale) = (
        f64::from(ps.word_spacing[1]),
        f64::from(ps.letter_spacing[1]),
        f64::from(ps.glyph_scaling[1]),
    );
    let mut glyphs = Vec::new();
    let mut measures = Vec::with_capacity(clusters.len());
    let mut reach: Vec<Option<(f64, f64)>> = vec![None; spans.len()];
    let mut pen = 0.0;
    let mut last_after = 0.0;
    let mut block_end = 0;
    for (k, (c, space)) in clusters.iter().zip(&spacing).enumerate() {
        if k < block_end {
            continue;
        }
        let st = &spans[c.span].style;
        if c.kind == Kind::Tab {
            // It draws nothing, and is as long as its stop is far (see [`set_line`]).
            last_after = 0.0;
            measures.push(Measure {
                index: c.index,
                start: pen,
                width: 0.0,
                after: 0.0,
                spacing: 0.0,
                kind: Kind::Tab,
                advance: 0.0,
                unit: 0.0,
                edges: (0.0, 0.0),
                aki: japanese::Aki::default(),
                hang: Hang::default(),
            });
            let r = &mut reach[c.span];
            *r = Some(r.map_or((pen, pen), |(a, b)| (a.min(pen), b.max(pen))));
            continue;
        }
        if c.block {
            block_end = k + clusters[k..].iter().take_while(|c| c.block).count();
            last_after = 0.0;
            let start = pen;
            set_block(
                spans,
                &clusters[k..block_end],
                ps,
                &aligned,
                optical,
                &mut glyphs,
                &mut reach,
                &mut pen,
            );
            let index = clusters[k..block_end].iter().map(|c| c.index).min();
            measures.push(Measure {
                index: index.unwrap_or(c.index),
                start,
                width: pen - start,
                after: 0.0,
                spacing: 0.0,
                kind: Kind::Other,
                advance: 0.0,
                unit: 0.0,
                edges: (0.0, 0.0),
                aki: japanese::Aki::default(),
                hang: Hang::default(),
            });
            continue;
        }
        let shift = c.shift + aligned[c.span];
        let (hs, vs) = (f64::from(st.horizontal_scale), f64::from(st.vertical_scale));
        let upright = !c.cells.is_empty();
        // A column's glyphs are widened across it by their horizontal scale and stretched down it
        // by their vertical one, upright or turned.
        let (x_scale, y_scale) = if vertical && !upright {
            (vs, hs)
        } else {
            (hs, vs)
        };
        let scale = if vertical { vs } else { hs };
        // How much the paragraph stretches the advances, and widens the glyphs: across the column
        // only when upright.
        let (stretch, widen) = match c.kind {
            _ if upright => (1.0, glyph_scale),
            Kind::Space => (words * glyph_scale, glyph_scale),
            Kind::Tab | Kind::Other => (glyph_scale, glyph_scale),
        };
        let along = scale * stretch;
        let before = pen;
        // A kashida, tatweels end to end as long as it is, the last one overlapping the one
        // before, or a gap: left of the letter it follows (the letters run right to left).
        if points.binary_search(&c.index).is_ok() {
            if let Some((id, advance)) = st.font.tatweel() {
                let step = f64::from(advance) * c.size * along;
                let length = step * lengthen.tatweels;
                let mut at = 0.0;
                while step > 0.0 && at < length - FIT_SLACK {
                    glyphs.push(Placed {
                        span: c.span,
                        id,
                        x: pen + at.min(length - step),
                        y: -shift,
                        size: c.size,
                        x_scale: x_scale * widen,
                        y_scale,
                        turned: false,
                        along: (
                            pen + at.min(length - step),
                            pen + at.min(length - step) + step,
                        ),
                    });
                    at += step;
                }
                pen += length;
                kashidas += length;
                kashida_count += 1;
            }
        }
        if gaps.binary_search(&c.index).is_ok() {
            pen += lengthen.gaps;
        }
        // The space around it, moved within its rooms.
        let (mut space_before, mut space_after, mut gap) = (
            space.before + moved.stretch * space.stretch.0,
            space.after + moved.stretch * space.stretch.1,
            space.gap * (1.0 + moved.stretch),
        );
        space_before -= moved.dots * space.dot.0;
        if Some(k) == last_content {
            space_after -= moved.end * space.end;
        } else {
            space_before -= moved.shrink * space.shrink.0;
            space_after -= moved.dots * space.dot.1 + moved.shrink * space.shrink.1;
            gap -= moved.shrink * space.gap / 2.0;
        }
        pen += space_before * c.size * along;
        let start = pen;
        let first_glyph = glyphs.len();
        let mut advance = 0.0;
        for (i, g) in c.glyphs.iter().enumerate() {
            let (x, y) = match c.cells.get(i) {
                // Upright: centered on the column, its baseline below the top of its cell; the
                // shift moves it right.
                Some(&(width, origin)) => (
                    -width * c.size * hs * widen / 2.0 + shift,
                    pen + origin * c.size * vs,
                ),
                // Turned in a column: its baseline half the em box left of the column's center.
                None if vertical => {
                    let center = f64::from(vertical::rotated_baseline(&st.font));
                    (
                        (f64::from(g.y_offset) - center) * c.size * hs + shift,
                        pen + f64::from(g.x_offset) * c.size * vs * widen,
                    )
                }
                None => (
                    pen + f64::from(g.x_offset) * c.size * hs * widen,
                    -shift - f64::from(g.y_offset) * c.size * vs,
                ),
            };
            glyphs.push(Placed {
                span: c.span,
                id: g.id,
                x,
                y,
                size: c.size,
                x_scale: x_scale * widen,
                y_scale,
                turned: vertical && !upright,
                along: (0.0, 0.0),
            });
            pen += f64::from(g.advance) * c.size * along;
            advance += f64::from(g.advance) * c.size * along;
        }
        for g in &mut glyphs[first_glyph..] {
            g.along = (start, pen);
        }
        if st.faux_bold && !upright {
            let upem = f64::from(st.font.font().units_per_em());
            pen += (f64::from(FAUX_BOLD) * upem).round() / upem * c.size * scale;
        }
        pen += space_after * c.size * along + gap;
        let width = pen - before;
        // After the character: tracking and letter spacing, then the kerning of the pair it
        // starts.
        let tracking = f64::from(st.tracking) / 1000.0 * c.size * hs;
        last_after = tracking;
        let mut after = tracking;
        let unit = match c.kind {
            _ if shares => f64::from(st.font.space_advance()) * c.size * hs * space.share,
            _ => f64::from(st.font.space_advance()) * c.size * hs,
        };
        after += letters * unit;
        let kern = clusters
            .get(k + 1)
            .filter(|next| next.kind != Kind::Tab)
            .map_or(0.0, |next| kerning(spans, c, next, optical, vertical));
        after += kern;
        pen += after;
        measures.push(Measure {
            index: c.index,
            start: before,
            width,
            after,
            spacing: tracking + kern,
            kind: if upright { Kind::Other } else { c.kind },
            advance: if upright { 0.0 } else { advance },
            unit,
            edges: (edges[k].0 * c.size * along, edges[k].1 * c.size * along),
            aki: japanese::Aki {
                stretch: (space.stretch.0 + space.stretch.1) * c.size * along + space.gap,
                dots: (space.dot.0 + space.dot.1) * c.size * along,
                shrink: (space.shrink.0 + space.shrink.1) * c.size * along + space.gap / 2.0,
                lead: space.dot.0 * c.size * along,
                end: space.end * c.size * along,
            },
            hang: Hang::default(),
        });
        let r = &mut reach[c.span];
        *r = Some(r.map_or((start, pen), |(a, b)| (a.min(start), b.max(pen))));
    }
    measures.sort_by_key(|m| m.index);
    if ps.roman_hanging && (vertical || ps.direction == Direction::LeftToRight) {
        let text: Vec<char> = spans.iter().flat_map(|s| s.text.chars()).collect();
        let hangs = hanging::hangs(&measures, &text);
        for (m, hang) in measures.iter_mut().zip(hangs) {
            m.hang = hang;
            m.edges = (m.edges.0 + hang.start, m.edges.1 + hang.end);
        }
    }
    let width = pen - last_after;
    for (_, b) in reach.iter_mut().flatten() {
        *b = b.min(width);
    }

    // The box: the highest em box top and the lowest bounding box bottom of the spans with text,
    // each at its size, scale and shift; in a column, half the widest em either side.
    let mut sized: Vec<usize> = (0..spans.len())
        .filter(|&i| !spans[i].text.is_empty())
        .collect();
    if sized.is_empty() && end < spans.len() {
        sized.push(end);
    }
    let (mut top, mut bottom) = (f64::INFINITY, f64::NEG_INFINITY);
    if vertical {
        let half = sized
            .iter()
            .map(|&i| f64::from(spans[i].style.size) / 2.0)
            .fold(0.0, f64::max);
        (top, bottom) = (-half, half);
        sized.clear();
    }
    for i in sized {
        let st = &spans[i].style;
        let m = st.font.metrics();
        let (size, shift) = st.placed_size(false);
        let height = f64::from(size) * f64::from(st.vertical_scale);
        let shift = f64::from(shift) + aligned[i];
        top = top.min(-f64::from(vertical::em_top(&st.font)) * height - shift);
        bottom = bottom.max(f64::from(m.bbox_bottom) * height - shift);
    }
    let line = Line {
        baseline: 0.0,
        left: 0.0,
        glyphs,
        reach,
        width,
        top: if top.is_finite() { top } else { 0.0 },
        bottom: if bottom.is_finite() { bottom } else { 0.0 },
        kashidas,
        kashida_count,
        gaps: gaps.len(),
        leading: 0.0,
        em_top: 0.0,
        text: String::new(),
        hyphenated: false,
        content: (0.0, width),
    };
    Ok((line, measures))
}

/// Sets `block`, the clusters of a Tate-Chu-Yoko block, at `pen` down a column: across it, as
/// they would be on a horizontal line, centered on the column, their baseline the largest em box
/// top below `pen`. The block takes the largest of its sizes down the column, each times its
/// vertical scale, its characters' tracking staying across it. Their baseline shift and character
/// alignment move them up within the block.
#[allow(clippy::too_many_arguments)]
fn set_block(
    spans: &[Span],
    block: &[Cluster],
    ps: &ParagraphStyle,
    aligned: &[f64],
    optical: &mut Optical,
    glyphs: &mut Vec<Placed>,
    reach: &mut [Option<(f64, f64)>],
    pen: &mut f64,
) {
    let (words, letters, glyph_scale) = (
        f64::from(ps.word_spacing[1]),
        f64::from(ps.letter_spacing[1]),
        f64::from(ps.glyph_scaling[1]),
    );
    let first = glyphs.len();
    let (mut across, mut width) = (0.0, 0.0);
    let (mut size, mut top) = (0.0_f64, 0.0_f64);
    for (k, c) in block.iter().enumerate() {
        let st = &spans[c.span].style;
        let (hs, vs) = (f64::from(st.horizontal_scale), f64::from(st.vertical_scale));
        let (stretch, widen) = match c.kind {
            Kind::Space => (words * glyph_scale, glyph_scale),
            Kind::Tab | Kind::Other => (glyph_scale, glyph_scale),
        };
        size = size.max(c.size * vs);
        top = top.max(f64::from(vertical::em_top(&st.font)) * c.size * vs);
        let shift = c.shift + aligned[c.span];
        for g in &c.glyphs {
            glyphs.push(Placed {
                span: c.span,
                id: g.id,
                x: across + f64::from(g.x_offset) * c.size * hs * widen,
                y: -shift - f64::from(g.y_offset) * c.size * vs,
                size: c.size,
                x_scale: hs * widen,
                y_scale: vs,
                turned: false,
                along: (0.0, 0.0),
            });
            across += f64::from(g.advance) * c.size * hs * stretch;
        }
        if st.faux_bold {
            let upem = f64::from(st.font.font().units_per_em());
            across += (f64::from(FAUX_BOLD) * upem).round() / upem * c.size * hs;
        }
        width = across;
        across += f64::from(st.tracking) / 1000.0 * c.size * hs;
        if letters != 0.0 {
            across += letters * f64::from(st.font.space_advance()) * c.size * hs;
        }
        if let Some(next) = block.get(k + 1) {
            across += kerning(spans, c, next, optical, false);
        }
    }
    let start = *pen;
    for g in &mut glyphs[first..] {
        g.x -= width / 2.0;
        g.y += *pen + top;
        g.along = (start, start + size);
    }
    *pen += size;
    for c in block {
        let r = &mut reach[c.span];
        *r = Some(r.map_or((start, *pen), |(a, b)| (a.min(start), b.max(*pen))));
    }
}

/// The largest size of those of a line's `spans` with text.
fn largest_size(spans: &[Span]) -> f64 {
    (spans.iter())
        .filter(|s| !s.text.is_empty())
        .map(|s| f64::from(s.style.placed_size(false).0))
        .fold(0.0, f64::max)
}

/// How far each of a line's `spans` is moved up (right, in a column) by its character alignment,
/// against `largest`, the largest size on the line.
fn aligned(spans: &[Span], largest: f64, vertical: bool) -> Vec<f64> {
    let size = |s: &Span| f64::from(s.style.placed_size(false).0);
    spans
        .iter()
        .map(|s| {
            s.style
                .alignment
                .shift(&s.style.font, size(s), largest, vertical)
        })
        .collect()
}

/// The characters of `spans`, shaped run by run, in drawing order. A run is a stretch of spans
/// in the same font and language, with the same features. In a line, runs are also cut where
/// the bidi direction changes (Unicode's algorithm, from the paragraph's direction), shaped in
/// their own direction and put in visual order. In a column, each run is cut where characters
/// change between upright and turned (see [`upright_pieces`]); a Tate-Chu-Yoko run is shaped as
/// horizontal type.
fn shape_runs(spans: &[Span], vertical: bool, right_to_left: bool) -> Result<Vec<Cluster>> {
    // The characters drawn, and where each span starts in them.
    let mut starts = Vec::with_capacity(spans.len());
    let mut text = String::new();
    // The characters typed, then drawn, and those that stand for them in the bidi algorithm.
    let typed: Vec<(char, &CharacterStyle)> = (spans.iter())
        .flat_map(|s| s.text.chars().map(|c| (c, &s.style)))
        .collect();
    let mut drawn = digits::drawn(&typed).into_iter();
    let mut ordered = String::new();
    for span in spans {
        starts.push(text.len());
        for (_, (shown, stands)) in span.text.chars().zip(&mut drawn) {
            text.push(span.style.drawn(shown).0);
            ordered.push(stands);
        }
    }
    let start_of = |i: usize| starts.get(i).copied().unwrap_or(text.len());
    // Each character's index, by its offset in the text.
    let mut index_of = vec![0; text.len() + 1];
    for (k, (at, _)) in text.char_indices().enumerate() {
        index_of[at] = k;
    }
    index_of[text.len()] = text.chars().count();
    // The second character of each pair kerned by a non-zero manual amount: set without the
    // font's proportional widths, as Photoshop sets it.
    let mut fixed: Vec<std::ops::Range<usize>> = Vec::new();
    for (i, span) in spans.iter().enumerate() {
        if !matches!(span.style.kerning, Kerning::Manual(k) if k != 0) {
            continue;
        }
        for (at, c) in text[start_of(i)..start_of(i + 1)].char_indices() {
            let next = start_of(i) + at + c.len_utf8();
            if let Some(n) = text[next..].chars().next() {
                fixed.push(next..next + n.len_utf8());
            }
        }
    }
    // The ranges of `fixed` inside `from..to`, from `from`.
    let fixed_in = |from: usize, to: usize| -> Vec<std::ops::Range<usize>> {
        fixed
            .iter()
            .filter(|r| r.start >= from && r.end <= to)
            .map(|r| r.start - from..r.end - from)
            .collect()
    };
    // The runs: their spans and features.
    let mut runs: Vec<(std::ops::Range<usize>, Features)> = Vec::new();
    let mut first = 0;
    while first < spans.len() {
        let style = &spans[first].style;
        let features = style.features();
        let end = first
            + spans[first..]
                .iter()
                .take_while(|s| {
                    s.style.font == style.font
                        && s.style.language == style.language
                        && s.style.tate_chu_yoko == style.tate_chu_yoko
                        && s.style.features() == features
                })
                .count();
        runs.push((first..end, features));
        first = end;
    }
    // The glyphs, each with the piece it was shaped in and its cell if upright in a column.
    let mut shaped: Vec<(usize, Piece)> = Vec::new();
    if vertical {
        for (piece, (range, features)) in runs.iter().enumerate() {
            let style = &spans[range.start].style;
            let from = start_of(range.start);
            let piece_text = &text[from..start_of(range.end)];
            let glyphs = if style.tate_chu_yoko {
                let glyphs = shape_in(
                    &style.font,
                    piece_text,
                    features,
                    style.language,
                    shape::Flow::Guessed,
                    &fixed_in(from, start_of(range.end)),
                )?;
                glyphs.into_iter().map(|g| (g, None)).collect()
            } else {
                let offsets: Vec<usize> = range.clone().map(|i| start_of(i) - from).collect();
                let fixed = fixed_in(from, start_of(range.end));
                upright_pieces(
                    &spans[range.clone()],
                    &offsets,
                    piece_text,
                    features,
                    &fixed,
                )?
            };
            for (mut g, cell) in glyphs {
                g.cluster += from;
                shaped.push((piece, (g, cell)));
            }
        }
    } else {
        let mut piece = 0;
        let offsets: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
        let offset_of = |at: usize| {
            let k = ordered[..at].chars().count();
            offsets.get(k).copied().unwrap_or(text.len())
        };
        for (level_run, rtl) in visual_runs(&ordered, right_to_left) {
            let level_run = offset_of(level_run.start)..offset_of(level_run.end);
            // The runs' parts in this level run, in logical order, then in visual order.
            let mut parts: Vec<(usize, std::ops::Range<usize>)> = runs
                .iter()
                .enumerate()
                .filter_map(|(k, (range, _))| {
                    let from = start_of(range.start).max(level_run.start);
                    let to = start_of(range.end).min(level_run.end);
                    (from < to).then_some((k, from..to))
                })
                .collect();
            if rtl {
                parts.reverse();
            }
            for (k, part) in parts {
                let (range, features) = &runs[k];
                let style = &spans[range.start].style;
                let flow = shape::Flow::Across { right_to_left: rtl };
                let part_text = &text[part.clone()];
                let fixed = fixed_in(part.start, part.end);
                let mut glyphs = shape_in(
                    &style.font,
                    part_text,
                    features,
                    style.language,
                    flow,
                    &fixed,
                )?;
                // Arabic diacritics, moved as their spans say.
                if spans[range.clone()]
                    .iter()
                    .any(|s| s.style.diacritics != (0, 0))
                {
                    let characters = shape::drawn_characters(
                        &style.font,
                        part_text,
                        features,
                        style.language,
                        flow,
                        &fixed,
                    )?;
                    for (g, &at) in glyphs.iter_mut().zip(&characters) {
                        // A ligature's marks come with its letters: they have no advance.
                        let end = characters.iter().filter(|&&c| c > at).min();
                        let mut drawn = part_text[at..end.copied().unwrap_or(part_text.len())]
                            .chars()
                            .take(if g.advance == 0.0 { usize::MAX } else { 1 });
                        let below = drawn.find_map(kashida::mark);
                        let moved = typed.get(index_of[part.start + at]);
                        if let (Some(below), Some((_, style))) = (below, moved) {
                            let (right, away) = style.diacritics;
                            g.x_offset += right as f32 / 1000.0;
                            g.y_offset += away as f32 / if below { -1000.0 } else { 1000.0 };
                        }
                    }
                }
                for mut g in glyphs {
                    g.cluster += part.start;
                    shaped.push((piece, (g, None)));
                }
                piece += 1;
            }
        }
    }
    let mut clusters: Vec<Cluster> = Vec::new();
    for (run, (g, cell)) in shaped {
        if let Some(c) = clusters.last_mut() {
            if c.run == run && c.at == g.cluster {
                c.glyphs.push(g);
                c.cells.extend(cell);
                continue;
            }
        }
        // The last span with text starting at or before the glyph's character (an empty span
        // starts where the next does).
        let index = (0..spans.len())
            .rev()
            .find(|&i| starts[i] <= g.cluster && !spans[i].text.is_empty())
            .unwrap_or(0);
        let span = &spans[index];
        let typed = (index_of.get(g.cluster))
            .and_then(|&k| typed.get(k))
            .map(|&(c, _)| c);
        let scale = typed.map_or(1.0, |c| span.style.drawn(c).1);
        // A Tate-Chu-Yoko block is set as a horizontal line is.
        let (size, shift) = span
            .style
            .placed_size(vertical && !span.style.tate_chu_yoko);
        let kind = match typed {
            Some('\t') => Kind::Tab,
            Some(c) if is_space(c) => Kind::Space,
            _ => Kind::Other,
        };
        clusters.push(Cluster {
            span: index,
            block: vertical && span.style.tate_chu_yoko && kind != Kind::Tab,
            character: typed,
            index: index_of.get(g.cluster).copied().unwrap_or(0),
            run,
            at: g.cluster,
            glyphs: vec![g],
            cells: cell.into_iter().collect(),
            size: f64::from(size * scale),
            shift: f64::from(shift),
            kind,
        });
    }
    Ok(clusters)
}

/// The level runs of a line's `text` in visual order, each with whether it runs right to left:
/// Unicode's bidi algorithm from the paragraph's direction, the line's trailing whitespace taking
/// the paragraph's direction. A left-to-right line without right-to-left characters is one run.
pub(crate) fn visual_runs(text: &str, right_to_left: bool) -> Vec<(std::ops::Range<usize>, bool)> {
    use unicode_bidi::{BidiInfo, Level};
    if text.is_empty() {
        return Vec::new();
    }
    if !right_to_left && !text.chars().any(may_be_right_to_left) {
        return vec![(0..text.len(), false)];
    }
    let level = if right_to_left {
        Level::rtl()
    } else {
        Level::ltr()
    };
    let info = BidiInfo::new(text, Some(level));
    let mut out = Vec::new();
    for paragraph in &info.paragraphs {
        let (levels, runs) = info.visual_runs(paragraph, paragraph.range.clone());
        for run in runs {
            let rtl = levels.get(run.start).is_some_and(|l| l.is_rtl());
            out.push((run, rtl));
        }
    }
    out
}

/// Whether `c` may make a line's text right to left: a right-to-left script, or a bidi control
/// that starts right-to-left text.
fn may_be_right_to_left(c: char) -> bool {
    matches!(
        u32::from(c),
        0x0590..=0x08FF
            | 0xFB1D..=0xFDFF
            | 0xFE70..=0xFEFF
            | 0x10800..=0x10FFF
            | 0x1E800..=0x1EFFF
            | 0x200F
            | 0x202B
            | 0x202E
            | 0x2067
    )
}

/// OpenType features and their values, as the shaper takes them.
type Features = Vec<(&'static str, u32)>;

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
    fixed: &[std::ops::Range<usize>],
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
    let proportional = style.kerning == Kerning::Metrics || style.proportional_metrics;
    let mut upright_features: Vec<(&str, u32)> = features
        .iter()
        .copied()
        .filter(|(tag, _)| !matches!(*tag, "palt" | "hkna"))
        .collect();
    upright_features.push(("vert", 1));
    for tag in ["liga", "clig", "dlig", "calt", "kern", "palt"] {
        upright_features.push((tag, 0));
    }
    upright_features.push(("vkrn", u32::from(style.kerning == Kerning::Metrics)));
    upright_features.push(("vpal", u32::from(proportional && down)));
    if style.kana {
        upright_features.push(("vkna", 1));
    }
    let mut out = Vec::new();
    for (k, &(from, up)) in cuts.iter().enumerate() {
        let to = cuts.get(k + 1).map_or(text.len(), |&(at, _)| at);
        let piece = &text[from..to];
        let fixed: Vec<std::ops::Range<usize>> = fixed
            .iter()
            .filter(|r| r.start >= from && r.end <= to)
            .map(|r| r.start - from..r.end - from)
            .collect();
        if !up {
            let flow = shape::Flow::Guessed;
            for mut g in shape_in(font, piece, features, style.language, flow, &fixed)? {
                g.cluster += from;
                out.push((g, None));
            }
            continue;
        }
        let flow = if down {
            shape::Flow::Down
        } else {
            shape::Flow::Guessed
        };
        for mut g in shape_in(font, piece, &upright_features, style.language, flow, &fixed)? {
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
                        let center_up = em_top - 0.5;
                        cell = (
                            across - 2.0 * (across - (x0 + x1)),
                            em_top - (2.0 * center_up - (y0 + y1)),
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
/// characters in a column aren't kerned from their outlines: they keep full-width cells. It is
/// multiplied by the horizontal scale, but a fixed amount down a column (`down`) by the vertical
/// one.
fn kerning(spans: &[Span], c: &Cluster, next: &Cluster, optical: &mut Optical, down: bool) -> f64 {
    let backward = c.run == next.run && next.at < c.at;
    let first = if backward { next } else { c };
    match spans[first.span].style.kerning {
        Kerning::Metrics => 0.0,
        Kerning::Manual(k) => {
            let style = &spans[first.span].style;
            let scale = if down {
                style.vertical_scale
            } else {
                style.horizontal_scale
            };
            f64::from(k) / 1000.0 * first.size * f64::from(scale)
        }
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
                .map_or(0.0, |k| {
                    f64::from(k) * c.size * f64::from(spans[c.span].style.horizontal_scale)
                })
        }
    }
}
