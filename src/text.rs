//! Text as a layer holds it: spans in their character styles, paragraphs in their paragraph
//! styles, set from a point, in a box or a shape, or along a path (Photoshop's Point Type,
//! Paragraph Type, Area Type and Type on a Path) and drawn.

use crate::curves::Path;
use crate::layout::{Alignment, paragraph_style};
use crate::layout::{Along, Dictionaries, FAUX_BOLD, FAUX_ITALIC_DEGREES, Frame, Line, set_lines};
use crate::layout::{ambiguous_return, paragraphs, sideways, vertical, written};
use crate::render::{Group, Placement, ink, outline, paint};
use crate::units::Units;
use crate::warp::{Patch, WARPED_GROWTH, Warp};
use crate::{
    AntiAlias, CharacterStyle, Error, Image, Orientation, ParagraphStyle, Result, Shape, Span,
};

/// How far an underline or a strikethrough bent along a path may be from its straight pieces, in
/// pixels.
const BENT_TOLERANCE: f64 = 1.0 / 64.0;

/// The longest straight piece of an underline or a strikethrough bent along a path, in pixels.
const BENT_CHORD: f64 = 2.0;

/// Text: spans of text, each in its own style, one after the other on a baseline, starting a new
/// line at every return (see [`hard_return`] and [`soft_return`]), and in a box or a shape where a
/// line would run past it. It is set from a point, in a box or in a shape, or along a path (see
/// [`Frame`]): the point, or the top left corner of the box or of the shape's or path's bounds, is
/// where the layer is placed (see [`Document::add`]).
///
/// [`hard_return`]: crate::hard_return
/// [`soft_return`]: crate::soft_return
/// [`Document::add`]: crate::Document::add
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    /// The spans, in the order of the text: at least one.
    pub spans: Vec<Span>,
    /// The paragraphs' styles, in the order of the text: paragraph `i` takes style `i`, and the
    /// paragraphs past the last style take it. Empty, every paragraph takes the default style.
    /// There can't be more styles than paragraphs.
    pub paragraphs: Vec<ParagraphStyle>,
    /// How the type is fitted to the pixels, Smooth by default.
    pub anti_alias: AntiAlias,
    /// Lines or columns, horizontal by default.
    pub orientation: Orientation,
    /// A point, a box, a shape or a path, a point by default.
    pub frame: Frame,
    /// How the text is warped (Photoshop's Type > Warp Text); not by default.
    pub warp: Option<Warp>,
    /// How the text is turned, scaled, skewed or flipped about where the layer is placed, as
    /// Photoshop's Free Transform does: `[xx, xy, yx, yy]`, the point `(x, y)` of the text, from
    /// the layer's position, drawn at `(xx·x + yx·y, xy·x + yy·y)` from it. The text is set as
    /// without it, then drawn through it; a warp bends the text first. [`Text::IDENTITY`] by
    /// default. Each value is at most [`Text::MAX_TRANSFORM`] either way, and the determinant
    /// `xx·yy − xy·yx` at least [`Text::MIN_TRANSFORM_AREA`] either way.
    pub transform: [f64; 4],
}

impl Text {
    /// The transform that leaves the text as it is set (see [`Text::transform`]).
    pub const IDENTITY: [f64; 4] = [1.0, 0.0, 0.0, 1.0];

    /// The largest value of a transform either way (see [`Text::transform`]): 100 times larger.
    pub const MAX_TRANSFORM: f64 = 100.0;

    /// The smallest determinant of a transform either way (see [`Text::transform`]), which is
    /// how much it scales an area: a hundredth of a hundredth.
    pub const MIN_TRANSFORM_AREA: f64 = 1e-4;

    /// `text` in `style`, every paragraph in the default paragraph style.
    pub fn new(text: impl Into<String>, style: CharacterStyle) -> Text {
        Text {
            spans: vec![Span::new(text, style)],
            paragraphs: Vec::new(),
            anti_alias: AntiAlias::default(),
            orientation: Orientation::default(),
            frame: Frame::default(),
            warp: None,
            transform: Text::IDENTITY,
        }
    }

    /// The text with `text` in `style` added at the end.
    pub fn then(mut self, text: impl Into<String>, style: CharacterStyle) -> Text {
        self.spans.push(Span::new(text, style));
        self
    }

    /// The text set in a box `width` by `height` pixels (Paragraph Type, see [`Frame::Box`]).
    pub fn in_box(mut self, width: f32, height: f32) -> Text {
        self.frame = Frame::Box {
            width,
            height,
            first_baseline: crate::FirstBaseline::default(),
        };
        self
    }

    /// The text set in a closed shape (Area Type, see [`Frame::Shape`]).
    pub fn in_shape(mut self, shape: Shape) -> Text {
        self.frame = Frame::Shape {
            shape,
            first_baseline: crate::FirstBaseline::default(),
        };
        self
    }

    /// The text along a path (Type on a Path, see [`Frame::Path`]), from its first point to its
    /// end or once round it.
    pub fn on_path(mut self, path: crate::Path) -> Text {
        self.frame = Frame::Path {
            path,
            start: 0.0,
            end: None,
            flip: false,
        };
        self
    }

    /// The text turned `degrees` clockwise about where the layer is placed, after its transform
    /// (see [`Text::transform`]).
    pub fn rotated(mut self, degrees: f64) -> Text {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let [xx, xy, yx, yy] = self.transform;
        // The turn after the transform: each column of the matrix turned.
        self.transform = [
            cos * xx - sin * xy,
            sin * xx + cos * xy,
            cos * yx - sin * yy,
            sin * yx + cos * yy,
        ];
        self
    }

    /// The text with every paragraph in `style`.
    pub fn paragraph(mut self, style: ParagraphStyle) -> Text {
        self.paragraphs = vec![style];
        self
    }

    /// The whole text: the spans' text, one after the other.
    pub fn text(&self) -> String {
        self.spans.iter().map(|s| s.text.as_str()).collect()
    }

    /// The characters of the text that break it without saying whether as a hard or a soft
    /// return ([`ambiguous_return`]), each taken as a hard return: `(byte offset in the text,
    /// character)`.
    ///
    /// [`ambiguous_return`]: crate::ambiguous_return
    pub(crate) fn ambiguous_returns(&self) -> Vec<(usize, char)> {
        self.text()
            .char_indices()
            .filter(|&(_, c)| ambiguous_return(c))
            .collect()
    }

    /// What the fonts lack for the text's characters, each as `(byte offset in the text,
    /// character)`.
    pub(crate) fn font_gaps(&self) -> FontGaps {
        let mut gaps = FontGaps::default();
        let vertical = self.orientation == Orientation::Vertical;
        let mut start = 0;
        let mut previous = None;
        for span in &self.spans {
            let instance = &span.style.font;
            let font = instance.font();
            let missing = font.missing(&span.text);
            for (at, c) in span.text.char_indices() {
                let found = (start + at, c);
                // In a column, as the layout tells upright characters from turned ones; a
                // Tate-Chu-Yoko block is set across.
                let up = vertical && !span.style.tate_chu_yoko && {
                    let rotate = !span.style.standard_vertical_roman;
                    let up = vertical::upright(c, instance, rotate, previous);
                    previous = Some(up);
                    up
                };
                if missing.binary_search_by_key(&at, |&(m, _)| m).is_ok() {
                    gaps.missing.push(found);
                    continue;
                }
                if latin_letter_or_digit(c) && zero_width(instance, c) {
                    gaps.zero_width.push(found);
                }
                if up && !c.is_whitespace() && vertical::zero_vertical_advance(instance, c) {
                    gaps.zero_height.push(found);
                }
            }
            start += span.text.len();
        }
        gaps
    }

    /// The name Photoshop gives a type layer: its text, with a space for each return.
    pub(crate) fn layer_name(&self) -> String {
        written(&self.spans)
            .iter()
            .map(|w| {
                if matches!(w.c, '\r' | '\u{3}') {
                    ' '
                } else {
                    w.c
                }
            })
            .collect()
    }

    /// The text with its lengths, given in `units`, in pixels. Fails when it has no span or more
    /// paragraph styles than paragraphs, a style or the warp is out of Photoshop's ranges (see
    /// [`CharacterStyle`], [`ParagraphStyle`] and [`Warp`]), point type is justified, its box
    /// isn't more than 0 pixels each way, its first baseline's offset is less than 0, its markers
    /// on a path aren't finite, or on an open path its start is less than 0 or its end isn't
    /// past its start, or it is warped on a path or with faux bold.
    pub(crate) fn in_pixels(&self, units: Units) -> Result<Text> {
        if self.spans.is_empty() {
            return Err(Error::Invalid("text needs at least one span".into()));
        }
        if let Frame::Box { width, height, .. } = self.frame {
            let size = |v: f32| v.is_finite() && v > 0.0;
            if !(size(width) && size(height)) {
                return Err(Error::Invalid(format!(
                    "a text box needs a width and height over 0 pixels, not {width} by {height}"
                )));
            }
        }
        if let Frame::Box { first_baseline, .. } | Frame::Shape { first_baseline, .. } = self.frame
        {
            let offset = first_baseline.offset;
            if !(offset.is_finite() && offset >= 0.0) {
                return Err(Error::Invalid(format!(
                    "a first baseline's offset is 0 pixels or more, not {offset}"
                )));
            }
        }
        if let Frame::Path {
            path, start, end, ..
        } = &self.frame
        {
            let open = !path.is_closed();
            let fine = start.is_finite()
                && end.is_none_or(f32::is_finite)
                && !(open && *start < 0.0)
                && !(open && end.is_some_and(|end| end <= *start));
            if !fine {
                let end = end.map_or("its end".to_string(), |end| end.to_string());
                return Err(Error::Invalid(format!(
                    "text on a path needs finite markers, on an open path from 0 pixels or more \
                     and its end past its start, not {start} to {end}"
                )));
            }
            if self.warp.is_some() {
                return Err(Error::Invalid(
                    "text on a path can't be warped, as in Photoshop".into(),
                ));
            }
        }
        let [xx, xy, yx, yy] = self.transform;
        let determinant = xx * yy - xy * yx;
        if !(self
            .transform
            .iter()
            .all(|v| v.abs() <= Text::MAX_TRANSFORM)
            && determinant.abs() >= Text::MIN_TRANSFORM_AREA)
        {
            return Err(Error::Invalid(format!(
                "a transform's values must be at most {} either way and its \
                 determinant at least {} either way, not {:?}",
                Text::MAX_TRANSFORM,
                Text::MIN_TRANSFORM_AREA,
                self.transform
            )));
        }
        if let Some(warp) = &self.warp {
            warp.check()?;
            if self.spans.iter().any(|s| s.style.faux_bold) {
                return Err(Error::Invalid(
                    "text with faux bold can't be warped, as in Photoshop".into(),
                ));
            }
        }
        for span in &self.spans {
            span.style.check(units)?;
            // A Tate-Chu-Yoko block is set left to right.
            if span.style.tate_chu_yoko {
                if let Some(c) = span.text.chars().find(|&c| sideways(c)) {
                    return Err(Error::Invalid(format!(
                        "Tate-Chu-Yoko takes left-to-right text, not {c:?} (U+{:04X})",
                        u32::from(c)
                    )));
                }
            }
        }
        let count = paragraphs(&self.spans);
        if self.paragraphs.len() > count {
            let paragraphs = if count == 1 {
                "paragraph"
            } else {
                "paragraphs"
            };
            return Err(Error::Invalid(format!(
                "{} paragraph styles for {count} {paragraphs}",
                self.paragraphs.len()
            )));
        }
        for style in &self.paragraphs {
            style.check(units)?;
            if self.frame == Frame::Point && style.alignment.justified() {
                return Err(Error::Invalid(
                    "point type can't be justified: set it in a box".into(),
                ));
            }
        }
        let px = |v: f32| units.to_pixels(v);
        let mut text = self.clone();
        for span in &mut text.spans {
            let s = &mut span.style;
            s.size = px(s.size);
            s.leading = s.leading.map(px);
            s.baseline_shift = px(s.baseline_shift);
        }
        for p in &mut text.paragraphs {
            for v in [
                &mut p.first_line_indent,
                &mut p.start_indent,
                &mut p.end_indent,
                &mut p.space_before,
                &mut p.space_after,
            ] {
                *v = px(*v);
            }
            // The zone is in points, whatever the type unit.
            p.hyphenation.zone *= units.ppi / 72.0;
        }
        Ok(text)
    }

    /// Where the text's lines go, its lengths in pixels (see [`Text::in_pixels`]), hyphenated with
    /// `dictionaries`. Fails when the text can't be shaped.
    pub(crate) fn layout(&self, dictionaries: &Dictionaries) -> Result<Layout> {
        let setting = set_lines(
            &self.spans,
            &self.paragraphs,
            self.orientation,
            &self.frame,
            dictionaries,
        )?;
        let vertical = self.orientation == Orientation::Vertical;
        let cut = self.along(&setting.lines).is_some_and(|along| {
            let mut glyphs = setting.lines.iter().flat_map(|l| &l.glyphs);
            glyphs.any(|g| along.place(g.along).is_none())
        });
        let lines = (setting.lines.into_iter())
            .map(|l| LayoutLine {
                start: l.left + l.content.0,
                end: l.left + l.content.1,
                baseline: if vertical { -l.baseline } else { l.baseline },
                text: l.text,
                hyphenated: l.hyphenated,
            })
            .collect();
        Ok(Layout {
            lines,
            overflow: setting.overflow || cut,
        })
    }

    /// On a path, where its one line, the first of `lines`, goes along it: between the markers,
    /// as the first paragraph is aligned, or from the start one with a tab. `None` in another
    /// frame.
    fn along(&self, lines: &[Line]) -> Option<Along> {
        let Frame::Path {
            path,
            start,
            end,
            flip,
        } = &self.frame
        else {
            return None;
        };
        let width = lines.first().map_or(0.0, |l| l.width);
        let tabbed = lines.first().is_some_and(|l| l.text.contains('\t'));
        let anchor = match paragraph_style(&self.paragraphs, 0).alignment.unjustified() {
            _ if tabbed => 0.0,
            Alignment::Center => 0.5,
            Alignment::Right => 1.0,
            _ => 0.0,
        };
        let size = self.spans.first().map_or(0.0, |s| f64::from(s.style.size));
        let markers = (f64::from(*start), end.map(f64::from), *flip);
        let vertical = self.orientation == Orientation::Vertical;
        Some(Along::new(path, markers, (width, anchor, size), vertical))
    }

    /// Sets and draws the text, its lengths in pixels (see [`Text::in_pixels`]), from `origin`
    /// on the canvas (see [`Frame`]), hyphenated with `dictionaries`, fitted to the pixels as its
    /// anti-aliasing says. Fails when the text can't be shaped or drawn.
    pub(crate) fn set(&self, origin: (f64, f64), dictionaries: &Dictionaries) -> Result<Set> {
        let setting = set_lines(
            &self.spans,
            &self.paragraphs,
            self.orientation,
            &self.frame,
            dictionaries,
        )?;
        let lines = setting.lines;
        let vertical = self.orientation == Orientation::Vertical;
        let aa = self.anti_alias;
        let warp = self.warp.filter(|warp| !warp.is_flat());
        let transformed = self.transform != Text::IDENTITY;
        let (ox, oy) = origin;
        let along = self.along(&lines);

        // The outlines on the canvas (pixels, y down), by span and contrast, each glyph's origin
        // on the setting's grid, unless a warp then bends them off it or a path moves them along
        // it. Faux italic slants them; faux bold grows them by half its widening on every side,
        // and Strong by its own growth.
        let mut by_span: Vec<Vec<Group>> = self.spans.iter().map(|_| Vec::new()).collect();
        let mut hinters = std::collections::HashMap::new();
        // Whether characters past a path's markers are hidden.
        let mut cut = false;
        for line in &lines {
            for g in &line.glyphs {
                let st = &self.spans[g.span].style;
                let bend = match along.as_ref().map(|along| along.place(g.along)) {
                    Some(None) => {
                        cut = true;
                        continue;
                    }
                    found => found.flatten(),
                };
                let scale = (g.x_scale, g.y_scale);
                let slant = if st.faux_italic {
                    FAUX_ITALIC_DEGREES.to_radians().tan()
                } else {
                    0.0
                };
                let at = (ox + g.x, oy + g.y);
                let free = warp.is_some() || bend.is_some() || transformed;
                let at = if free { at } else { aa.snap(at) };
                // Hinted at the glyph's height on the canvas: one hinter per span (one font) and
                // height. A turned, warped, transformed or path glyph isn't: the font's grid no
                // longer meets the pixels'.
                let height = g.size * scale.1;
                let hinter = hinters
                    .entry((g.span, height.to_bits()))
                    .or_insert_with(|| aa.hinter(&st.font, height));
                let hinter = (hinter.as_ref()).filter(|_| !g.turned && !free);
                let size = g.size as f32;
                let placement = Placement {
                    at,
                    scale,
                    slant,
                    turned: g.turned,
                };
                let Some(path) = outline(&st.font, g.id, size, placement, hinter)? else {
                    continue;
                };
                let path = match bend {
                    Some([a, b, c, d, e, f]) => path.map(|(x, y)| {
                        let (x, y) = (x - ox, y - oy);
                        (a * x + c * y + e + ox, b * x + d * y + f + oy)
                    }),
                    None => path,
                };
                let bold = if st.faux_bold {
                    f64::from(FAUX_BOLD) / 2.0 * g.size
                } else {
                    0.0
                };
                let path = if aa.bilevel() && bold > 0.0 {
                    // Pixels on or off: struck by whole pixels, at least one across, right and
                    // down.
                    let across = (2.0 * bold).round().max(1.0) / 2.0;
                    let down = (2.0 * bold).round() / 2.0;
                    path.embolden_xy(across, down)
                        .map(|(x, y)| (x + across, y + down))
                } else {
                    // A warped outline grows once bent.
                    let growth = if warp.is_some() { 0.0 } else { aa.growth() };
                    path.embolden(bold + growth)
                };
                let contrast = aa.contrast(g.size * scale.0.max(scale.1));
                let groups = &mut by_span[g.span];
                match groups.iter_mut().find(|group| group.contrast == contrast) {
                    Some(group) => group.paths.push(path),
                    None => groups.push(Group {
                        color: st.color,
                        contrast,
                        paths: vec![path],
                    }),
                }
            }
        }
        // The ink is the glyphs', in text space: the box Photoshop writes leaves the lines out.
        let glyphs: Vec<Path> = by_span
            .iter()
            .flatten()
            .flat_map(|group| group.paths.iter().cloned())
            .collect();
        let ink = ink(&glyphs).map(|[l, t, r, b]| [l - ox, t - oy, r - ox, b - oy]);
        // Underlines and strikethroughs, with their span's full-contrast glyphs, one shape where
        // they cross them.
        for (groups, span) in by_span.iter_mut().zip(&self.spans) {
            if span.style.underline || span.style.strikethrough {
                for path in groups.iter_mut().flat_map(|group| &mut group.paths) {
                    *path = std::mem::take(path).wound();
                }
            }
        }
        for line in &lines {
            for (i, span) in self.spans.iter().enumerate() {
                let Some((x0, x1)) = line.reach[i] else {
                    continue;
                };
                // On a path, bent along it.
                let straight = match vertical {
                    true => column_decorations(&self.spans, i, line),
                    false => decorations(&span.style, line, x0, x1),
                };
                let drawn = (straight.iter())
                    .map(|p| match &along {
                        Some(along) => p.chords(BENT_TOLERANCE, BENT_CHORD).map(|q| along.bend(q)),
                        None => p.clone(),
                    })
                    .map(|p| p.map(|(x, y)| (x + ox, y + oy)))
                    .collect::<Vec<_>>();
                if drawn.is_empty() {
                    continue;
                }
                let groups = &mut by_span[i];
                match groups.iter_mut().find(|group| group.contrast == 1.0) {
                    Some(group) => group.paths.extend(drawn),
                    None => groups.push(Group {
                        color: span.style.color,
                        contrast: 1.0,
                        paths: drawn,
                    }),
                }
            }
        }
        // The text box: across every line with its spaces, from the first line's highest em box
        // top to the last line's lowest bounding box bottom, grown to hold the ink and the box.
        // In vertical type: down every column, and across them from the leftmost em box side to the
        // rightmost.
        let start = lines.iter().map(|l| l.left).fold(f64::INFINITY, f64::min);
        let end = lines
            .iter()
            .map(|l| l.left + l.width)
            .fold(f64::NEG_INFINITY, f64::max);
        let (first, last) = match (lines.first(), lines.last()) {
            (Some(_), _) if vertical => (lines.iter())
                .map(|line| {
                    let sides = column_sides(&self.spans, line).unwrap_or((line.top, line.bottom));
                    (sides.0 - line.baseline, sides.1 - line.baseline)
                })
                .fold((f64::INFINITY, f64::NEG_INFINITY), |a, b| {
                    (a.0.min(b.0), a.1.max(b.1))
                }),
            (Some(first), Some(last)) => (first.baseline + first.top, last.baseline + last.bottom),
            _ => (0.0, 0.0),
        };
        let mut text_box = if vertical {
            [first, start, last, end]
        } else {
            [start, first, end, last]
        };
        let frame = match &self.frame {
            Frame::Path { path, .. } => {
                let (width, height) = path.size();
                Some((f64::from(width), f64::from(height)))
            }
            frame => frame.size(),
        };
        let frame = frame.map(|(width, height)| [0.0, 0.0, width, height]);
        // On a path, the line is bent away from where it was set: the box covers the path and
        // the ink.
        if lines.is_empty() || along.is_some() {
            text_box = frame.unwrap_or(text_box);
        }
        for i in ink.into_iter().chain(frame) {
            text_box = [
                text_box[0].min(i[0]),
                text_box[1].min(i[1]),
                text_box[2].max(i[2]),
                text_box[3].max(i[3]),
            ];
        }
        // The warp bends the text box and all in it.
        let mut groups: Vec<Group> = by_span.into_iter().flatten().collect();
        let [l, t, r, b] = text_box;
        let on_canvas = [l + ox, t + oy, r + ox, b + oy];
        if let Some(patch) = warp.and_then(|warp| Patch::new(&warp, on_canvas)) {
            for path in groups.iter_mut().flat_map(|group| &mut group.paths) {
                *path = patch.apply(path).embolden(WARPED_GROWTH);
            }
        }
        // Then the transform, about the origin.
        if transformed {
            let [xx, xy, yx, yy] = self.transform;
            for path in groups.iter_mut().flat_map(|group| &mut group.paths) {
                *path = path.map(|(x, y)| {
                    let (x, y) = (x - ox, y - oy);
                    (xx * x + yx * y + ox, xy * x + yy * y + oy)
                });
            }
        }
        // Painted span after span in their colors.
        let image = paint(&groups, aa.bilevel())?;
        Ok(Set {
            image,
            text_box,
            overflow: setting.overflow || cut,
            unhyphenated: setting.unhyphenated,
            ink: ink.unwrap_or(text_box),
            faux_in_variable_font: self.spans.iter().any(|s| s.style.faux_in_variable_font()),
        })
    }
}

/// A text's lines as a layer holding it sets them (see [`Document::layout`]).
///
/// [`Document::layout`]: crate::Document::layout
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Layout {
    /// The lines shown, in the order of the text; in vertical type, the columns.
    pub lines: Vec<LayoutLine>,
    /// Whether text is hidden for not fitting in its frame (see
    /// [`Warning::Overflow`](crate::Warning::Overflow)).
    pub overflow: bool,
}

/// A line of a [`Layout`], placed in pixels from the layer's position, before the text's warp and
/// transform. On a path, it is placed as from a point, before it is bent.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct LayoutLine {
    /// Its characters, with the spaces it ends on, without the return that ends it or the hyphen
    /// it was broken with.
    pub text: String,
    /// Whether it was broken inside a word, with a hyphen.
    pub hyphenated: bool,
    /// Where its text starts and ends, by its characters' advances, without the spaces it ends
    /// on: from left to right, or down the column.
    pub start: f64,
    /// See [`LayoutLine::start`].
    pub end: f64,
    /// How far its baseline is below the layer's position; in vertical type, how far the column's
    /// center is right of it.
    pub baseline: f64,
}

/// What the fonts lack for a text's characters (see [`Text::font_gaps`]).
#[derive(Clone, Debug, Default)]
pub(crate) struct FontGaps {
    /// The characters their font has no glyph for, drawn as its missing-glyph box.
    pub(crate) missing: Vec<(usize, char)>,
    /// The Latin letters and digits their font gives no width.
    pub(crate) zero_width: Vec<(usize, char)>,
    /// In a column, the upright characters their font gives no vertical advance though it has
    /// vertical metrics.
    pub(crate) zero_height: Vec<(usize, char)>,
}

/// Whether `c` is a Latin letter or a digit.
fn latin_letter_or_digit(c: char) -> bool {
    let latin =
        matches!(c, '\u{c0}'..='\u{24f}' | '\u{1e00}'..='\u{1eff}' | '\u{2c60}'..='\u{2c7f}');
    c.is_ascii_alphanumeric() || (latin && c.is_alphabetic())
}

/// Whether the font maps `c` to a glyph with no horizontal advance.
fn zero_width(instance: &crate::Instance, c: char) -> bool {
    use skrifa::MetadataProvider;
    let Ok(face) = instance.font().face() else {
        return false;
    };
    face.charmap().map(c).is_some_and(|id| {
        let location = skrifa::instance::LocationRef::new(instance.coords());
        face.glyph_metrics(skrifa::instance::Size::unscaled(), location)
            .advance_width(id)
            .is_some_and(|advance| advance == 0.0)
    })
}

/// Text set and drawn.
#[derive(Clone, Debug)]
pub(crate) struct Set {
    /// The pixels on the canvas.
    pub(crate) image: Image,
    /// The text box in text space: across every line with its spaces, from the first line's
    /// highest em box top to the last line's lowest bounding box bottom, grown to hold the ink,
    /// before a warp bends it.
    pub(crate) text_box: [f64; 4],
    /// The glyphs' ink in text space, before a warp bends it; the text box without ink.
    pub(crate) ink: [f64; 4],
    /// Whether lines were hidden for not fitting in the box.
    pub(crate) overflow: bool,
    /// The languages of words that would have been hyphenated but have no hyphenation patterns.
    pub(crate) unhyphenated: Vec<crate::Language>,
    /// Whether a span has faux bold or italic in a variable font.
    pub(crate) faux_in_variable_font: bool,
}

/// A span's underline and strikethrough on `line`, as rectangles in text space from `x0` to `x1`
/// along it, as thick as the font's underline:
///
/// * the underline centered halfway between the font's underline position and its bounding box's
///   bottom (none when the position is below that bottom), at the span's size and baseline
///   shift: a superscript or subscript keeps the line's underline, as Photoshop draws it;
/// * the strikethrough at half the x-height, through the glyphs as drawn: a superscript's
///   through the superscript.
fn decorations(style: &CharacterStyle, line: &Line, x0: f64, x1: f64) -> Vec<Path> {
    let m = style.font.metrics();
    let mut lines = Vec::new();
    let line = |size: f64, y: f64| {
        let y = y + line.baseline;
        let half = f64::from(m.underline_thickness) * size / 2.0;
        Path::rectangle(x0, y - half, x1, y + half)
    };
    if style.underline {
        if let Some(center) = m.underline_center() {
            let size = f64::from(style.size);
            lines.push(line(
                size,
                f64::from(center) * size - f64::from(style.baseline_shift),
            ));
        }
    }
    if style.strikethrough {
        let (size, shift) = style.placed_size(false);
        let (size, shift) = (f64::from(size), f64::from(shift));
        let height = f64::from(m.strikethrough_center()) * size * f64::from(style.vertical_scale);
        lines.push(line(size, -height - shift));
    }
    lines
}

/// The underline and strikethrough of span `i` of `spans` down `line`, a column, as rectangles in
/// text space as long as the span:
///
/// * the underline centered on the right edge of the em box, moved right by the baseline shift, a
///   superscript's own left out. Underlined spans that follow each other with the same baseline
///   shift have one line: at the edge of the widest one, as thick as theirs on average over their
///   characters;
/// * the strikethrough down the column's center, moved right by the span's shift; where all of the
///   span's characters are turned, at half their x-height, as on a horizontal line.
///
/// The em box and the lines' thickness are widened by the horizontal scale.
fn column_decorations(spans: &[Span], i: usize, line: &Line) -> Vec<Path> {
    let (Some(span), Some(Some((start, end)))) = (spans.get(i), line.reach.get(i).copied()) else {
        return Vec::new();
    };
    let style = &span.style;
    let mut lines = Vec::new();
    let mut add = |center: f64, thick: f64| {
        let x = center - line.baseline;
        lines.push(Path::rectangle(
            x - thick / 2.0,
            start,
            x + thick / 2.0,
            end,
        ));
    };
    // How thick the lines of type `size` pixels tall are.
    let thick = |style: &CharacterStyle, size: f64| {
        let thickness = f64::from(style.font.metrics().underline_thickness);
        thickness * size * f64::from(style.horizontal_scale)
    };
    if style.underline {
        let joined = |&j: &usize| {
            let other = &spans[j].style;
            other.underline && other.baseline_shift == style.baseline_shift
        };
        // The spans on the line, in order: those before this one and those after it.
        let on_line = |j: &usize| line.reach.get(*j).is_some_and(Option::is_some);
        let before = (0..i).rev().filter(on_line).take_while(joined);
        let after = (i..spans.len()).filter(on_line).take_while(joined);
        let (mut half, mut total, mut count) = (0.0_f64, 0.0, 0.0);
        for j in before.chain(after) {
            let (other, characters) = (&spans[j].style, spans[j].text.chars().count() as f64);
            let size = f64::from(other.size);
            half = half.max(size * f64::from(other.horizontal_scale) / 2.0);
            total += thick(other, size) * characters;
            count += characters;
        }
        if count > 0.0 {
            add(half + f64::from(style.baseline_shift), total / count);
        }
    }
    if style.strikethrough {
        let (size, shift) = style.placed_size(true);
        let (size, shift) = (f64::from(size), f64::from(shift));
        let turned = (line.glyphs.iter())
            .filter(|g| g.span == i)
            .all(|g| g.turned);
        let above = if turned {
            let height = f64::from(style.font.metrics().strikethrough_center());
            let baseline = f64::from(crate::layout::vertical::rotated_baseline(&style.font));
            (height - baseline) * size * f64::from(style.horizontal_scale)
        } else {
            0.0
        };
        add(shift + above, thick(style, size));
    }
    lines
}

/// Where the em boxes of `spans` start and end across `line`, a column, right of its center: each
/// widened by its horizontal scale and moved right by its shift. `None` without characters.
fn column_sides(spans: &[Span], line: &Line) -> Option<(f64, f64)> {
    (spans.iter().zip(&line.reach))
        .filter(|(_, reach)| reach.is_some())
        .map(|(span, _)| {
            let style = &span.style;
            let half = f64::from(style.size) * f64::from(style.horizontal_scale) / 2.0;
            let shift = f64::from(style.placed_size(true).1);
            (shift - half, shift + half)
        })
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

/// Drawing: type's pixels, on the fonts in `tests/fonts` (OFL).
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::layout::shape;
    use crate::{CharacterAlignment, Font, Instance, Language, Mojikumi};

    fn font(name: &str) -> Font {
        let path = format!("{}/tests/fonts/{name}", env!("CARGO_MANIFEST_DIR"));
        Font::from_file(path).unwrap()
    }

    /// `text` in `instance` at `size` pixels, drawn from `origin`.
    fn drawn(instance: impl Into<Instance>, text: &str, size: f32, origin: (f64, f64)) -> Image {
        let t = Text::new(text, CharacterStyle::new(instance, size));
        t.set(origin, &Dictionaries::default()).unwrap().image
    }

    /// `text` in Noto Sans at `size` pixels, drawn from `origin` with anti-aliasing `aa`.
    fn drawn_as(aa: AntiAlias, text: &str, size: f32, origin: (f64, f64)) -> Image {
        let t = Text {
            anti_alias: aa,
            ..Text::new(
                text,
                CharacterStyle::new(&font("NotoSans-Regular.ttf"), size),
            )
        };
        t.set(origin, &Dictionaries::default()).unwrap().image
    }

    /// The alpha of the pixel whose top left corner is at (`x`, `y`): 0 outside the image.
    fn alpha(image: &Image, x: i32, y: i32) -> u8 {
        let (col, row) = (x - image.left, y - image.top);
        if col < 0 || row < 0 || col >= image.width as i32 || row >= image.height as i32 {
            return 0;
        }
        image.pixels[(row as usize * image.width as usize + col as usize) * 4 + 3]
    }

    /// The ink, in pixels' worth.
    fn ink(image: &Image) -> f64 {
        image
            .pixels
            .chunks(4)
            .map(|p| f64::from(p[3]) / 255.0)
            .sum()
    }

    /// The largest alpha in the image's top row.
    fn top_row(image: &Image) -> u8 {
        (0..image.width as i32)
            .map(|x| alpha(image, image.left + x, image.top))
            .max()
            .unwrap_or(0)
    }

    #[test]
    fn the_image_is_the_box_of_the_ink_its_edges_partly_covered() {
        // Noto Sans's H, 100 px from the baseline at y 100: its top, the cap height, at y 28.6.
        // The image's top row is the pixel from 28 to 29, 0.4 covered.
        let image = drawn(&font("NotoSans-Regular.ttf"), "H", 100.0, (10.0, 100.0));
        assert_eq!((image.top, image.top + image.height as i32), (28, 100));
        assert_eq!(
            image.pixels.len(),
            (image.width * image.height * 4) as usize
        );
        assert!(top_row(&image).abs_diff(102) <= 3, "{}", top_row(&image));
        // Inside a stem, full; outside the box, nothing.
        assert_eq!(alpha(&image, image.left + 2, 60), 255);
        assert_eq!(alpha(&image, image.left - 1, 60), 0);
    }

    #[test]
    fn cff_and_cff2_outlines_are_drawn_at_their_cap_height() {
        // Source Sans (CFF): cap height 656, so the top edge at y 34.4, its row 0.6 covered.
        let image = drawn(&font("CffSans-Subset.otf"), "H", 100.0, (10.0, 100.0));
        assert_eq!((image.top, top_row(&image).abs_diff(153) <= 3), (34, true));
        // Source Serif (CFF2): cap height 670, a whole pixel: the top row is full.
        let image = drawn(&font("Cff2Serif-Variable.otf"), "H", 100.0, (10.0, 100.0));
        assert_eq!((image.top, top_row(&image)), (33, 255));
    }

    #[test]
    fn glyphs_are_placed_at_their_exact_position() {
        // Half a pixel to the right: the image starts a pixel later, with the same ink.
        let f = font("NotoSans-Regular.ttf");
        let a = drawn(&f, "l", 100.0, (10.0, 100.0));
        let b = drawn(&f, "l", 100.0, (10.5, 100.0));
        assert_eq!(b.left, a.left + 1);
        assert_ne!(a.pixels, b.pixels);
        assert!(
            (ink(&a) - ink(&b)).abs() < 0.5,
            "{} vs {}",
            ink(&a),
            ink(&b)
        );
        // Twice the size, four times the ink.
        let big = drawn(&f, "l", 200.0, (10.0, 200.0));
        let ratio = ink(&big) / ink(&a);
        assert!((ratio - 4.0).abs() < 0.01, "{ratio}");
    }

    #[test]
    fn a_line_is_drawn_glyph_after_glyph() {
        // "ll" is as wide as one l and an advance, with twice the ink.
        let f = font("NotoSans-Regular.ttf");
        let one = drawn(&f, "l", 100.0, (0.0, 100.0));
        let two = drawn(&f, "ll", 100.0, (0.0, 100.0));
        let glyphs = shape(
            &f.default_instance(),
            "l",
            &[] as &[(&str, u32)],
            Language::EnglishUsa,
        );
        let advance = glyphs.unwrap()[0].advance * 100.0;
        assert!((two.width as f32 - one.width as f32 - advance).abs() <= 1.0);
        assert!((ink(&two) - 2.0 * ink(&one)).abs() < 0.5);
        // Arabic and Japanese are drawn too.
        for (name, text) in [
            ("NotoSansArabic-Medium.ttf", "سلام"),
            ("NotoSansJP-Regular.ttf", "日本"),
        ] {
            assert!(
                ink(&drawn(&font(name), text, 50.0, (0.0, 50.0))) > 100.0,
                "{name}"
            );
        }
    }

    #[test]
    fn a_variable_font_is_drawn_at_its_location() {
        // Noto Sans's l at weight 900 has seven times the ink of its l at 100.
        let f = font("NotoSans-Variable.ttf");
        let l = |wght: f32| {
            ink(&drawn(
                f.instance(&[("wght", wght)]),
                "l",
                100.0,
                (0.0, 100.0),
            ))
        };
        assert!(l(900.0) > 7.0 * l(100.0), "{} vs {}", l(900.0), l(100.0));
    }

    #[test]
    fn text_without_ink_is_an_empty_image() {
        let image = drawn(&font("NotoSans-Regular.ttf"), "  ", 100.0, (5.0, 5.0));
        assert_eq!(image, Image::default());
    }

    #[test]
    fn text_too_large_or_too_far_is_refused() {
        // 20000 px type: an H over 64 megapixels.
        let t = Text::new(
            "H",
            CharacterStyle::new(&font("NotoSans-Regular.ttf"), 20000.0),
        );
        let e = t
            .set((0.0, 0.0), &Dictionaries::default())
            .unwrap_err()
            .to_string();
        assert!(e.contains("64-megapixel"), "{e}");
        let t = Text::new(
            "H",
            CharacterStyle::new(&font("NotoSans-Regular.ttf"), 12.0),
        );
        let e = t
            .set((3e9, 0.0), &Dictionaries::default())
            .unwrap_err()
            .to_string();
        assert!(e.contains("too far"), "{e}");
    }

    #[test]
    fn text_along_a_straight_path_is_point_type_moved() {
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 30.0);
        let dictionaries = Dictionaries::default();
        let point = Text::new("Hamburg", style.clone());
        let point = point.set((10.0, 50.0), &dictionaries).unwrap().ink;
        // A straight path, the text 40 px along it.
        let line = crate::Path::polyline(&[(0.0, 0.0), (300.0, 0.0)], false).unwrap();
        let mut along = Text::new("Hamburg", style).on_path(line);
        if let Frame::Path { start, .. } = &mut along.frame {
            *start = 40.0;
        }
        let along = along.set((10.0, 50.0), &dictionaries).unwrap().ink;
        assert!((along[0] - point[0] - 40.0).abs() < 0.5 && (along[1] - point[1]).abs() < 0.5);
        assert!((along[2] - point[2] - 40.0).abs() < 0.5 && (along[3] - point[3]).abs() < 0.5);
    }

    #[test]
    fn text_runs_the_other_way_flipped() {
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 30.0);
        let line = crate::Path::polyline(&[(0.0, 0.0), (300.0, 0.0)], false).unwrap();
        let mut t = Text::new("Hamburg", style).on_path(line.clone());
        t.frame = Frame::Path {
            path: line,
            start: 0.0,
            end: None,
            flip: true,
        };
        // From the end back, upside down: the capital below the path, the descender of "g" above.
        let ink = t.set((0.0, 0.0), &Dictionaries::default()).unwrap().ink;
        assert!(ink[2] < 300.0 && ink[2] > 290.0, "{ink:?}");
        assert!(ink[1] < -5.0 && ink[3] > 20.0, "{ink:?}");
    }

    #[test]
    fn only_the_first_line_goes_on_a_path() {
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 30.0);
        let line = crate::Path::polyline(&[(0.0, 0.0), (300.0, 0.0)], false).unwrap();
        let dictionaries = Dictionaries::default();
        let two = Text::new("Hamburg\rKiel", style.clone()).on_path(line.clone());
        let set = two.set((0.0, 0.0), &dictionaries).unwrap();
        let alone = Text::new("Hamburg", style).on_path(line);
        let alone = alone.set((0.0, 0.0), &dictionaries).unwrap();
        assert!(set.overflow && !alone.overflow);
        assert_eq!(set.ink, alone.ink);
    }

    #[test]
    fn text_a_little_too_long_for_its_path_is_squeezed() {
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 30.0);
        let dictionaries = Dictionaries::default();
        let text = Text::new("Hamburg Kiel", style);
        let point = set_lines(
            &text.spans,
            &[],
            Orientation::Horizontal,
            &Frame::Point,
            &dictionaries,
        );
        let width = point.unwrap().lines[0].width as f32;
        let on = |share: f32| {
            let line = crate::Path::polyline(&[(0.0, 0.0), (width * share, 0.0)], false).unwrap();
            text.clone()
                .on_path(line)
                .set((0.0, 0.0), &dictionaries)
                .unwrap()
        };
        // At 99 % of its length it is all drawn, short of the path's end by about its return.
        let squeezed = on(0.99);
        assert!(!squeezed.overflow, "{:?}", squeezed.ink);
        assert!(
            squeezed.ink[2] < f64::from(width * 0.99) - 5.0,
            "{:?}",
            squeezed.ink
        );
        // At 95 % it is cut.
        assert!(on(0.95).overflow);
    }

    #[test]
    fn markers_off_an_open_path_or_a_warp_are_refused() {
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 20.0);
        let units = Units {
            unit: crate::Unit::Pixels,
            ppi: 72.0,
        };
        let line = crate::Path::polyline(&[(0.0, 0.0), (300.0, 0.0)], false).unwrap();
        let circle = crate::Path::ellipse(100.0, 100.0).unwrap();
        let on = |path: &crate::Path, start: f32, end: Option<f32>| {
            let mut t = Text::new("Kiel", style.clone()).on_path(path.clone());
            t.frame = Frame::Path {
                path: path.clone(),
                start,
                end,
                flip: false,
            };
            t.in_pixels(units)
        };
        assert!(on(&line, 10.0, Some(200.0)).is_ok());
        assert!(on(&line, -10.0, None).is_err());
        assert!(on(&line, 100.0, Some(50.0)).is_err());
        assert!(on(&line, f32::NAN, None).is_err());
        // Round a closed path, anywhere.
        assert!(on(&circle, -10.0, Some(5.0)).is_ok());
        let mut warped = Text::new("Kiel", style.clone()).on_path(line);
        warped.warp = Some(crate::Warp::new(crate::WarpStyle::Arc, 50.0));
        assert!(warped.in_pixels(units).is_err());
    }

    #[test]
    fn strong_is_the_exact_shape_grown() {
        // An H's outline is about 380 px long at 100 px: 0.145 px more on every side adds
        // about 55 pixels' worth of ink.
        let smooth = drawn_as(AntiAlias::Smooth, "H", 100.0, (10.0, 100.0));
        let strong = drawn_as(AntiAlias::Strong, "H", 100.0, (10.0, 100.0));
        let added = ink(&strong) - ink(&smooth);
        assert!(added > 45.0 && added < 65.0, "{added}");
    }

    #[test]
    fn crisp_puts_origins_on_quarter_pixels_across_and_whole_pixels_down() {
        let at = |x: f64, y: f64| drawn_as(AntiAlias::Crisp, "l", 40.0, (x, y));
        // Within an eighth of a pixel across and half a pixel down, the same pixels.
        assert_eq!(at(10.0, 50.0), at(10.1, 50.4));
        // A quarter pixel across moves the ink, but not the box's rows.
        let (a, b) = (at(10.0, 50.0), at(10.25, 50.0));
        assert_ne!(a.pixels, b.pixels);
        assert_eq!((a.top, a.height), (b.top, b.height));
        // Smooth draws wherever layout puts the glyph.
        let smooth = |x| drawn_as(AntiAlias::Smooth, "l", 40.0, (x, 50.0));
        assert_ne!(smooth(10.0).pixels, smooth(10.1).pixels);
    }

    #[test]
    fn sharp_hints_heights_and_darkens_small_type() {
        // Noto Sans's H at 24 px: its cap height, 17.1 px above a whole-pixel baseline as
        // designed, lands on a pixel row once hinted, so its top row is full.
        let smooth = drawn_as(AntiAlias::Smooth, "H", 24.0, (10.0, 100.0));
        let sharp = drawn_as(AntiAlias::Sharp, "H", 24.0, (10.0, 100.0));
        let top_row = |image: &Image| {
            (0..image.width as i32)
                .map(|x| alpha(image, image.left + x, image.top))
                .max()
        };
        assert!(top_row(&smooth) < Some(128), "{:?}", top_row(&smooth));
        assert_eq!(top_row(&sharp), Some(255));
        // Small type gets more contrast: more ink, as many pixels.
        let smooth = drawn_as(AntiAlias::Crisp, "Hamburg", 12.0, (10.0, 20.0));
        let sharp = drawn_as(AntiAlias::Sharp, "Hamburg", 12.0, (10.0, 20.0));
        assert!(
            ink(&sharp) > 1.05 * ink(&smooth),
            "{} {}",
            ink(&sharp),
            ink(&smooth)
        );
        // From 26 px up, none.
        assert_eq!(AntiAlias::Sharp.contrast(26.0), 1.0);
        assert!((AntiAlias::Sharp.contrast(12.0) - 0.56).abs() < 0.01);
        assert_eq!(AntiAlias::Smooth.contrast(12.0), 1.0);
    }

    #[test]
    fn none_turns_pixels_on_or_off_at_whole_pixel_origins() {
        let image = drawn_as(AntiAlias::None, "Hamburg", 12.0, (10.3, 20.4));
        assert!(image.pixels.chunks(4).all(|p| p[3] == 0 || p[3] == 255));
        // A glyph within half a pixel of a whole one is drawn there.
        assert_eq!(
            drawn_as(AntiAlias::None, "l", 12.0, (10.3, 20.4)),
            drawn_as(AntiAlias::None, "l", 12.0, (10.0, 20.0))
        );
        // Even at 5 px, every glyph keeps its strokes: no column of the l is lost.
        let tiny = drawn_as(AntiAlias::None, "l", 5.0, (10.0, 20.0));
        let rows = (0..tiny.height as i32)
            .filter(|&y| {
                (0..tiny.width as i32).any(|x| alpha(&tiny, tiny.left + x, tiny.top + y) > 0)
            })
            .count();
        assert_eq!(rows, tiny.height as usize);
        assert!(tiny.height >= 4, "{}", tiny.height);
    }

    #[test]
    fn faux_bold_at_none_is_struck_by_whole_pixels() {
        let style = |faux_bold| CharacterStyle {
            faux_bold,
            ..CharacterStyle::new(&font("NotoSans-Regular.ttf"), 20.0)
        };
        let draw = |faux_bold| {
            let t = Text {
                anti_alias: AntiAlias::None,
                ..Text::new("l", style(faux_bold))
            };
            t.set((10.0, 30.0), &Dictionaries::default()).unwrap().image
        };
        // 0.0135 em on each side at 20 px, 0.54 px in all, rounds to one pixel each way, struck
        // right and down: the same top left, a pixel wider and taller.
        let (plain, bold) = (draw(false), draw(true));
        assert_eq!((bold.left, bold.top), (plain.left, plain.top));
        assert_eq!(
            (bold.width, bold.height),
            (plain.width + 1, plain.height + 1)
        );
    }

    /// `text` in `font` at 32 px, set in vertical type with kerning 0 (full cells).
    fn column(name: &str, text: &str, standard_vertical_roman: bool) -> Vec<Line> {
        let style = CharacterStyle {
            standard_vertical_roman,
            kerning: crate::Kerning::Manual(0),
            ..CharacterStyle::new(&font(name), 32.0)
        };
        point_lines(&[Span::new(text, style)], &[], Orientation::Vertical)
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn columns_run_right_to_left_one_leading_apart() {
        // Each return starts a column 120 % of the size left of the one before.
        let lines = column("NotoSansJP-Regular.ttf", "あ\rい", true);
        assert!(lines[0].baseline == 0.0 && near(lines[1].baseline, 38.4));
        let (a, b) = (lines[0].glyphs[0], lines[1].glyphs[0]);
        assert!(near(a.x - b.x, 38.4) && a.y == b.y, "{a:?} {b:?}");
    }

    /// Noto Sans JP's `あ`, `い` and `う` at 20, 40 and 20 px, one line (column) each, in a
    /// paragraph with `leading_type`.
    fn three_sizes(orientation: Orientation, leading_type: crate::LeadingType) -> Vec<Line> {
        let f = font("NotoSansJP-Regular.ttf");
        let spans = [
            Span::new("あ\u{3}", CharacterStyle::new(&f, 20.0)),
            Span::new("い\u{3}", CharacterStyle::new(&f, 40.0)),
            Span::new("う", CharacterStyle::new(&f, 20.0)),
        ];
        let ps = crate::ParagraphStyle {
            leading_type,
            ..Default::default()
        };
        point_lines(&spans, &[ps], orientation)
    }

    #[test]
    fn top_to_top_leading_runs_from_em_box_top_to_em_box_top() {
        use crate::LeadingType::*;
        // Bottom to bottom, each baseline is its own line's leading below the one above.
        let lines = three_sizes(Orientation::Horizontal, BottomToBottom);
        assert!(near(lines[1].baseline - lines[0].baseline, 48.0));
        assert!(near(lines[2].baseline - lines[1].baseline, 24.0));
        // Top to top, each em box's top (0.88 em above the baseline) is the line above's leading
        // below that line's.
        let lines = three_sizes(Orientation::Horizontal, TopToTop);
        assert!(near(
            lines[1].baseline - lines[0].baseline,
            -17.6 + 24.0 + 35.2
        ));
        assert!(near(
            lines[2].baseline - lines[1].baseline,
            -35.2 + 48.0 + 17.6
        ));
    }

    #[test]
    fn columns_are_a_leading_apart_from_right_edge_to_right_edge() {
        use crate::LeadingType::*;
        // Each column's right edge, half its em right of its center, is the column before's
        // leading left of that column's, whatever the leading type.
        for leading_type in [BottomToBottom, TopToTop] {
            let lines = three_sizes(Orientation::Vertical, leading_type);
            assert!(near(
                lines[1].baseline - lines[0].baseline,
                -10.0 + 24.0 + 20.0
            ));
            assert!(near(
                lines[2].baseline - lines[1].baseline,
                -20.0 + 48.0 + 10.0
            ));
        }
    }

    #[test]
    fn upright_glyphs_are_centered_and_advance_by_their_vertical_metrics() {
        // Noto Sans JP's kana are one em wide and one em tall: centered on the column, a cell
        // apart, their baseline 0.88 em below their cell's top.
        let lines = column("NotoSansJP-Regular.ttf", "あいう", true);
        let g = &lines[0].glyphs;
        assert!(g.iter().all(|g| !g.turned && near(g.x, -16.0)), "{g:?}");
        assert!(
            near(g[1].y - g[0].y, 32.0) && near(g[0].y, 0.88 * 32.0),
            "{g:?}"
        );
        assert!(near(lines[0].width, 96.0));
        // Half the em either side of the center.
        assert_eq!((lines[0].top, lines[0].bottom), (-16.0, 16.0));
        // Metrics kerning takes the font's proportional vertical metrics (`vpal`): tighter.
        let style = CharacterStyle::new(&font("NotoSansJP-Regular.ttf"), 32.0);
        let lines = point_lines(&[Span::new("あいう", style)], &[], Orientation::Vertical);
        assert!(lines[0].width < 90.0, "{}", lines[0].width);
    }

    #[test]
    fn latin_stands_upright_or_turns_and_right_to_left_text_turns() {
        let turned = |name, text, roman| {
            let lines = column(name, text, roman);
            lines[0].glyphs.iter().map(|g| g.turned).collect::<Vec<_>>()
        };
        assert_eq!(turned("NotoSansJP-Regular.ttf", "あA1", true), [false; 3]);
        assert_eq!(
            turned("NotoSansJP-Regular.ttf", "あA1", false),
            [false, true, true]
        );
        // Arabic turns, Standard Vertical Roman or not, with the space between its words: the
        // horizontal line turned, its last word at the top.
        let lines = column("NotoSansArabic-Medium.ttf", "سلام مرحبا", true);
        assert!(lines[0].glyphs.iter().all(|g| g.turned));
        let ids = |text: &str| {
            let lines = column("NotoSansArabic-Medium.ttf", text, true);
            lines[0].glyphs.iter().map(|g| g.id).collect::<Vec<_>>()
        };
        let (line, marhaba) = (ids("سلام مرحبا"), ids("مرحبا"));
        assert_eq!(line[..marhaba.len()], marhaba[..]);
    }

    #[test]
    fn a_font_without_vertical_metrics_takes_an_em_per_character() {
        // Noto Sans: each letter one em down, its baseline at the em box's top.
        let lines = column("NotoSans-Regular.ttf", "AV", true);
        let g = &lines[0].glyphs;
        let em_top = f64::from(font("NotoSans-Regular.ttf").metrics().em_box_top) * 32.0;
        assert!(near(g[0].y, em_top) && near(g[1].y - g[0].y, 32.0), "{g:?}");
        // Turned, each keeps its horizontal advance.
        let lines = column("NotoSans-Regular.ttf", "AV", false);
        assert!(lines[0].width < 2.0 * 0.65 * 32.0, "{}", lines[0].width);
    }

    #[test]
    fn a_column_is_drawn_down_from_its_origin() {
        let style = CharacterStyle {
            kerning: crate::Kerning::Manual(0),
            ..CharacterStyle::new(&font("NotoSansJP-Regular.ttf"), 32.0)
        };
        let t = Text {
            orientation: Orientation::Vertical,
            ..Text::new("あい", style)
        };
        let set = t.set((100.0, 50.0), &Dictionaries::default()).unwrap();
        // The text box: half an em either side of the column, down its two cells.
        let [l, top, r, b] = set.text_box;
        assert!(near(l, -16.0) && top == 0.0 && near(r, 16.0) && near(b, 64.0));
        // The ink is inside it, around the origin.
        let image = set.image;
        assert!(image.left > 84 && image.left + (image.width as i32) < 116);
        assert!(image.top >= 50 && image.top + (image.height as i32) <= 50 + 64);
    }

    #[test]
    fn marks_without_a_vertical_form_follow_the_rules_for_fonts_without_them() {
        // Noto Sans JP's `vert` gives brackets their vertical forms but has none for the em
        // dash or the full-width less-than sign. Without one, an East Asian font's full-width
        // marks turn (＜) and its proportional ones stay upright (its em dash, 0.894 em wide).
        let turned = |text| {
            let lines = column("NotoSansJP-Regular.ttf", text, true);
            lines[0].glyphs.iter().map(|g| g.turned).collect::<Vec<_>>()
        };
        assert_eq!(turned("「あ」"), [false; 3]);
        assert_eq!(turned("あ—＜"), [false, false, true]);
    }

    /// The length of `text` in `font` at 20 px with kerning 0 (the fonts' full widths), its
    /// paragraph under mojikumi set `set`.
    fn spaced(name: &str, text: &str, set: Mojikumi, orientation: Orientation) -> f64 {
        let style = CharacterStyle {
            kerning: crate::Kerning::Manual(0),
            ..CharacterStyle::new(&font(name), 20.0)
        };
        let paragraph = ParagraphStyle {
            mojikumi: set,
            ..ParagraphStyle::default()
        };
        point_lines(&[Span::new(text, style)], &[paragraph], orientation)[0].width
    }

    #[test]
    fn mojikumi_sets_space_japanese_punctuation() {
        use Mojikumi::*;
        let width =
            |text, set| spaced("NotoSansJP-Regular.ttf", text, set, Orientation::Horizontal);
        // Five full-width characters, an em each.
        assert!(near(width("本「本」本", None), 100.0));
        assert!(near(width("本「本」本", YakumonoZenkaku), 100.0));
        // Brackets half an em.
        assert!(near(width("本「本」本", YakumonoHankaku), 80.0));
        // A closing mark before an opening one loses its blank half, a full stop before a middle
        // dot keeps it.
        assert!(near(width("本」「本", YakumonoZenkaku), 70.0));
        assert!(near(width("本。・本", YakumonoZenkaku), 80.0));
        assert!(near(width("本、・本", YakumonoZenkaku), 70.0));
        // An opening mark starting the line is halved in the Gyomatsu sets, and a closing mark
        // ending it in Gyomatsu Yakumono Hankaku.
        assert!(near(width("「本」", GyomatsuYakumonoZenkaku), 50.0));
        assert!(near(width("「本」", GyomatsuYakumonoHankaku), 40.0));
        assert!(near(width("「本」", YakumonoZenkaku), 60.0));
        // Columns too.
        let column = |text, set| spaced("NotoSansJP-Regular.ttf", text, set, Orientation::Vertical);
        assert!(near(column("本「本」本", YakumonoHankaku), 80.0));
        assert!(near(column("「本」", GyomatsuYakumonoHankaku), 40.0));
    }

    #[test]
    fn mojikumi_puts_a_quarter_em_between_japanese_and_western_characters() {
        use Mojikumi::*;
        let width =
            |text, set, orientation| spaced("NotoSansJP-Regular.ttf", text, set, orientation);
        let a = width("a", None, Orientation::Horizontal);
        assert!(near(
            width("本a本", None, Orientation::Horizontal),
            40.0 + a
        ));
        assert!(near(
            width("本a本", YakumonoZenkaku, Orientation::Horizontal),
            50.0 + a
        ));
        // None next to a space, and none in a column.
        let space = width(" ", None, Orientation::Horizontal);
        assert!(near(
            width("本 a 本", YakumonoZenkaku, Orientation::Horizontal),
            40.0 + a + 2.0 * space
        ));
        let upright_a = width("a", None, Orientation::Vertical);
        assert!(near(
            width("本a本", YakumonoZenkaku, Orientation::Vertical),
            40.0 + upright_a
        ));
    }

    #[test]
    fn mojikumi_leaves_other_fonts_alone() {
        // Noto Sans KR's code pages list Korean: its brackets keep their full width.
        let width = spaced(
            "NotoSansKR-Regular.ttf",
            "本「本」本",
            Mojikumi::YakumonoHankaku,
            Orientation::Horizontal,
        );
        assert!(near(width, 100.0));
    }

    #[test]
    fn tsume_removes_a_share_of_the_side_bearings() {
        let width = |tsume| {
            let style = CharacterStyle {
                tsume,
                kerning: crate::Kerning::Manual(0),
                ..CharacterStyle::new(&font("NotoSansJP-Regular.ttf"), 20.0)
            };
            point_lines(&[Span::new("あ", style)], &[], Orientation::Horizontal)[0].width
        };
        // あ's ink spans 109 to 905 of its 1000 units.
        assert!(near(width(0.0), 20.0));
        assert!(near(width(1.0), 796.0 / 1000.0 * 20.0));
        assert!(near(width(0.5), 20.0 - 204.0 / 2000.0 * 20.0));
    }

    #[test]
    fn character_alignment_moves_a_smaller_run_across_its_line() {
        let shift = |alignment, orientation| {
            let large = CharacterStyle::new(&font("NotoSansJP-Regular.ttf"), 40.0);
            let small = CharacterStyle {
                size: 20.0,
                alignment,
                ..large.clone()
            };
            let lines = point_lines(
                &[Span::new("本", large), Span::new("本", small)],
                &[],
                orientation,
            );
            let (big, little) = (lines[0].glyphs[0], lines[0].glyphs[1]);
            match orientation {
                // How far the small one's baseline is above the line's.
                Orientation::Horizontal => -little.y,
                // How far the small one's center is right of the large one's.
                Orientation::Vertical => (little.x + 10.0) - (big.x + 20.0),
            }
        };
        use CharacterAlignment::*;
        let (h, v) = (Orientation::Horizontal, Orientation::Vertical);
        // Noto Sans JP's em box is 0.88 em above the baseline and 0.12 below.
        assert!(near(shift(Default, h), 0.0));
        assert!(near(shift(RomanBaseline, h), 0.0));
        assert!(near(shift(EmBoxTop, h), 0.88 * 20.0));
        assert!(near(shift(EmBoxCenter, h), 0.38 * 20.0));
        assert!(near(shift(EmBoxBottom, h), -0.12 * 20.0));
        // In a column, centered by default; top is right.
        assert!(near(shift(Default, v), 0.0));
        assert!(near(shift(EmBoxTop, v), 10.0));
        assert!(near(shift(EmBoxBottom, v), -10.0));
        assert!(near(shift(RomanBaseline, v), -0.38 * 20.0));
        // The ICF box, from the font's BASE table, inside the em box.
        let (top, bottom) = (shift(IcfTop, h), shift(IcfBottom, h));
        assert!(top < 0.88 * 20.0 && top > 0.38 * 20.0, "{top}");
        assert!(bottom > -0.12 * 20.0 && bottom < 0.38 * 20.0, "{bottom}");
    }

    #[test]
    fn tate_chu_yoko_sets_a_block_across_the_column() {
        let upright = CharacterStyle {
            kerning: crate::Kerning::Manual(0),
            ..CharacterStyle::new(&font("NotoSansJP-Regular.ttf"), 20.0)
        };
        let block = CharacterStyle {
            tate_chu_yoko: true,
            ..upright.clone()
        };
        let spans = [
            Span::new("本", upright.clone()),
            Span::new("aa", block),
            Span::new("本", upright),
        ];
        let line = &point_lines(&spans, &[], Orientation::Vertical)[0];
        // The block takes one em down the column.
        assert!(near(line.width, 60.0));
        let a = 0.563 * 20.0;
        let (first, second) = (line.glyphs[1], line.glyphs[2]);
        assert!(!first.turned && !second.turned);
        // Side by side, centered on the column, on a baseline the em box's top (0.88 em) below
        // the block's top.
        assert!(
            near(first.x, -a) && near(second.x, 0.0),
            "{first:?} {second:?}"
        );
        assert!(near(first.y, 20.0 + 0.88 * 20.0) && near(second.y, first.y));
        assert!(near(line.glyphs[3].y - line.glyphs[0].y, 40.0));
        // It grows down the column with its characters' vertical scale.
        let mut tall = spans.clone();
        tall[1].style.vertical_scale = 1.5;
        let line = &point_lines(&tall, &[], Orientation::Vertical)[0];
        assert!(near(line.width, 70.0));
        assert!(near(line.glyphs[1].y, 20.0 + 1.5 * 0.88 * 20.0));
        // Tracking stays across the block: its last character's doesn't reach down the column.
        let mut tracked = spans.clone();
        tracked[1].style.tracking = 200;
        let line = &point_lines(&tracked, &[], Orientation::Vertical)[0];
        assert!(near(line.glyphs[2].x - line.glyphs[1].x, a + 4.0));
        assert!(near(line.width, 60.0));
    }

    #[test]
    fn tate_chu_yoko_takes_left_to_right_text_only() {
        let style = CharacterStyle {
            tate_chu_yoko: true,
            ..CharacterStyle::new(&font("NotoSansArabic-Medium.ttf"), 20.0)
        };
        let units = Units {
            unit: crate::Unit::Pixels,
            ppi: 72.0,
        };
        let error = Text::new("12سلام", style).in_pixels(units).unwrap_err();
        assert!(error.to_string().contains("Tate-Chu-Yoko"), "{error}");
    }

    #[test]
    fn bidi_sets_each_direction_in_its_order() {
        use crate::Direction;
        let latin = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 20.0);
        let arabic = CharacterStyle::new(&font("NotoSansArabic-Medium.ttf"), 20.0);
        // Two Arabic words in one run, in spans of their own.
        let red = CharacterStyle {
            color: [255, 0, 0],
            ..arabic.clone()
        };
        let spans = [
            Span::new("ab ", latin.clone()),
            Span::new("سلام ", arabic),
            Span::new("مرحبا", red),
            Span::new(" cd", latin),
        ];
        let starts = |direction| {
            let paragraph = ParagraphStyle {
                direction,
                ..ParagraphStyle::default()
            };
            let lines = point_lines(&spans, &[paragraph], Orientation::Horizontal);
            lines[0]
                .reach
                .iter()
                .map(|r| r.unwrap().0)
                .collect::<Vec<f64>>()
        };
        // Left to right: the Latin words at either end, the Arabic phrase read right to left
        // between them.
        let s = starts(Direction::LeftToRight);
        assert!(s[0] < s[2] && s[2] < s[1] && s[1] < s[3], "{s:?}");
        // Right to left: the last Latin word on the left, the first on the right.
        let s = starts(Direction::RightToLeft);
        assert!(s[3] < s[2] && s[2] < s[1] && s[1] < s[0], "{s:?}");
    }

    #[test]
    fn digits_in_right_to_left_text_read_left_to_right() {
        let runs = crate::layout::visual_runs;
        // "abc", then the Hebrew and its trailing space right to left.
        assert_eq!(runs("abc אבג", false), [(0..4, false), (4..10, true)]);
        // In a right-to-left paragraph the Latin word sits left of the Hebrew, its digits left to
        // right.
        assert_eq!(runs("אבג 123", true), [(7..10, false), (0..7, true)]);
        assert_eq!(runs("abc", false), [(0..3, false)]);
    }

    #[test]
    fn japanese_options_turn_on_their_features() {
        let style = CharacterStyle {
            proportional_metrics: true,
            kana: true,
            japanese_forms: crate::JapaneseForms::Traditional,
            kerning: crate::Kerning::Manual(0),
            ..CharacterStyle::new(&font("NotoSansJP-Regular.ttf"), 20.0)
        };
        let features = style.features();
        for tag in ["palt", "hkna", "trad"] {
            assert!(features.contains(&(tag, 1)), "{tag}");
        }
        // Proportional metrics narrow kana as metrics kerning does, with kerning 0 kept.
        let width = |proportional_metrics| {
            let style = CharacterStyle {
                proportional_metrics,
                ..style.clone()
            };
            point_lines(&[Span::new("あい", style)], &[], Orientation::Horizontal)[0].width
        };
        assert!(near(width(false), 40.0));
        assert!(width(true) < 39.0, "{}", width(true));
    }

    #[test]
    fn a_manual_kern_sets_its_pair_without_proportional_widths() {
        let metrics = CharacterStyle::new(&font("NotoSansJP-Regular.ttf"), 20.0);
        let kerned = |k| CharacterStyle {
            kerning: crate::Kerning::Manual(k),
            ..metrics.clone()
        };
        let width = |spans: &[Span], orientation| point_lines(spans, &[], orientation)[0].width;
        for orientation in [Orientation::Horizontal, Orientation::Vertical] {
            let plain = width(&[Span::new("本！本", metrics.clone())], orientation);
            // −100 after the first 本: the ！ takes its full em, less the kern.
            let spans = [
                Span::new("本", kerned(-100)),
                Span::new("！本", metrics.clone()),
            ];
            assert!(near(width(&spans, orientation), 58.0), "{orientation:?}");
            assert!(plain < 58.0, "{orientation:?} {plain}");
            // 0 leaves the ！ its proportional width.
            let spans = [
                Span::new("本", kerned(0)),
                Span::new("！本", metrics.clone()),
            ];
            assert!(near(width(&spans, orientation), plain), "{orientation:?}");
        }
    }

    #[test]
    fn optical_kerning_leaves_out_proportional_widths_across_lines() {
        let style = |proportional_metrics| CharacterStyle {
            kerning: crate::Kerning::Optical,
            proportional_metrics,
            ..CharacterStyle::new(&font("NotoSansJP-Regular.ttf"), 20.0)
        };
        assert!(!style(true).features().contains(&("palt", 1)));
    }

    /// `spans` set from a point, each paragraph in its style from `paragraphs`.
    fn point_lines(
        spans: &[Span],
        paragraphs: &[crate::ParagraphStyle],
        orientation: Orientation,
    ) -> Vec<Line> {
        set_lines(
            spans,
            paragraphs,
            orientation,
            &Frame::Point,
            &Dictionaries::default(),
        )
        .unwrap()
        .lines
    }

    /// `text` in `style`, every paragraph in `paragraph`, set in a box.
    fn boxed(
        text: &str,
        style: &CharacterStyle,
        paragraph: crate::ParagraphStyle,
        orientation: Orientation,
        (width, height): (f32, f32),
    ) -> (Vec<Line>, bool) {
        let spans = [Span::new(text, style.clone())];
        let frame = Frame::Box {
            width,
            height,
            first_baseline: Default::default(),
        };
        let dictionaries = Dictionaries::default();
        let setting = set_lines(&spans, &[paragraph], orientation, &frame, &dictionaries).unwrap();
        (setting.lines, setting.overflow)
    }

    /// `text` in Noto Sans at 20 px, its lines 24 px apart, every paragraph aligned `alignment` and
    /// broken by `composer` without hyphens, set in the polygon through `corners`: each line's
    /// baseline, where its first glyph starts and how many glyphs it has, and whether text is
    /// hidden.
    fn shaped(
        text: &str,
        alignment: crate::Alignment,
        composer: crate::Composer,
        corners: &[(f32, f32)],
    ) -> (Vec<(f64, f64, usize)>, bool) {
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 20.0);
        let ps = crate::ParagraphStyle {
            alignment,
            composer,
            hyphenation: crate::Hyphenation {
                enabled: false,
                ..Default::default()
            },
            ..Default::default()
        };
        let t = Text::new(text, style)
            .paragraph(ps)
            .in_shape(Shape::polygon(corners).unwrap());
        let dictionaries = Dictionaries::default();
        let setting = set_lines(
            &t.spans,
            &t.paragraphs,
            t.orientation,
            &t.frame,
            &dictionaries,
        )
        .unwrap();
        let lines = (setting.lines.iter())
            .map(|l| (l.baseline, l.left, l.glyphs.len()))
            .collect();
        (lines, setting.overflow)
    }

    const COMPOSERS: [crate::Composer; 2] =
        [crate::Composer::EveryLine, crate::Composer::SingleLine];

    /// The height of `d` in Noto Sans at 20 px: the first baseline.
    fn first_baseline() -> f64 {
        f64::from(font("NotoSans-Regular.ttf").metrics().d_height) * 20.0
    }

    #[test]
    fn a_line_goes_on_from_one_arm_of_a_u_to_the_next() {
        // Two arms 100 px wide, 100 px apart, one line high, then a base 300 px wide.
        let u = [
            (0.0, 0.0),
            (100.0, 0.0),
            (100.0, 20.0),
            (200.0, 20.0),
            (200.0, 0.0),
            (300.0, 0.0),
            (300.0, 60.0),
            (0.0, 60.0),
        ];
        let first = first_baseline();
        for composer in COMPOSERS {
            let text = "Hamburg Antwerp Bremen Kiel";
            let (lines, overflow) = shaped(text, crate::Alignment::Left, composer, &u);
            let expected = [(first, 0.0, 8), (first, 200.0, 8), (first + 24.0, 0.0, 11)];
            for (line, expected) in lines.iter().zip(expected) {
                assert!(
                    near(line.0, expected.0) && near(line.1, expected.1),
                    "{lines:?}"
                );
                assert_eq!(line.2, expected.2, "{lines:?}");
            }
            assert_eq!((lines.len(), overflow), (3, false));
            // A paragraph starts on a baseline of its own, the other arm left empty.
            let (lines, _) = shaped("Hamburg\rKiel", crate::Alignment::Left, composer, &u);
            assert!(
                near(lines[1].0, first + 24.0) && near(lines[1].1, 0.0),
                "{lines:?}"
            );
        }
    }

    #[test]
    fn a_line_is_aligned_in_the_shape_where_it_is() {
        // A wedge whose right side comes in by a pixel each pixel down.
        let wedge = [(0.0, 0.0), (200.0, 0.0), (100.0, 100.0), (0.0, 100.0)];
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 20.0);
        let width = natural("Kiel", &style);
        let first = first_baseline();
        for composer in COMPOSERS {
            // The space that ends a paragraph takes no room.
            let text = "Kiel \rKiel";
            let (lines, _) = shaped(text, crate::Alignment::Right, composer, &wedge);
            for (line, baseline) in lines.iter().zip([first, first + 24.0]) {
                assert!(near(line.0, baseline), "{lines:?}");
                assert!(
                    (line.1 - (200.0 - baseline - width)).abs() < 0.01,
                    "{lines:?}"
                );
            }
        }
    }

    #[test]
    fn a_slot_no_word_fits_stays_empty() {
        // A triangle, its tip up: the first lines are narrower than the word.
        let tip_up = [(100.0, 0.0), (200.0, 200.0), (0.0, 200.0)];
        // Tip down: the last ones are.
        let tip_down = [(0.0, 0.0), (200.0, 0.0), (100.0, 200.0)];
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 20.0);
        let width = natural("Hamburg", &style);
        let first = first_baseline();
        for composer in COMPOSERS {
            let (lines, overflow) = shaped("Hamburg", crate::Alignment::Left, composer, &tip_up);
            assert!(lines.len() == 1 && !overflow, "{lines:?}");
            // The first baseline at which the triangle is as wide as the word nine tenths of the
            // height of `d` above it.
            let down = ((width + first * 0.9 - first) / 24.0).ceil();
            assert!(near(lines[0].0, first + 24.0 * down), "{lines:?} {width}");
            // A word that fits none of the slots left is cut in them.
            let text = "Hamburg Hamburg Hamburg Hamburg Hamburg Hamburg Hamburg Hamburg";
            let (lines, overflow) = shaped(text, crate::Alignment::Left, composer, &tip_down);
            assert!(overflow && lines.iter().any(|l| l.2 % 8 != 0), "{lines:?}");
        }
    }

    #[test]
    fn a_baseline_of_a_shape_goes_by_the_characters_on_it() {
        let font = font("NotoSans-Regular.ttf");
        let (small, large) = (
            CharacterStyle::new(&font, 20.0),
            CharacterStyle::new(&font, 40.0),
        );
        // Two columns 100 px wide, 20 px apart, joined at the bottom.
        let u = [
            (0.0, 0.0),
            (100.0, 0.0),
            (100.0, 190.0),
            (120.0, 190.0),
            (120.0, 0.0),
            (220.0, 0.0),
            (220.0, 200.0),
            (0.0, 200.0),
        ];
        let baselines = |spans: &[(&str, &CharacterStyle)], composer| -> Vec<f64> {
            let spans: Vec<Span> = (spans.iter())
                .map(|&(text, style)| Span::new(text, style.clone()))
                .collect();
            let ps = crate::ParagraphStyle {
                composer,
                ..Default::default()
            };
            let frame = Frame::Shape {
                shape: Shape::polygon(&u).unwrap(),
                first_baseline: Default::default(),
            };
            let dictionaries = Dictionaries::default();
            let setting = set_lines(
                &spans,
                &[ps],
                Orientation::Horizontal,
                &frame,
                &dictionaries,
            );
            setting.unwrap().lines.iter().map(|l| l.baseline).collect()
        };
        let first = first_baseline();
        let spans = [
            ("Hamburg Bremen ", &small),
            ("Kiel ", &large),
            ("Hamburg Bremen", &small),
        ];
        for composer in COMPOSERS {
            // Small type, then a large word in one column, which the other goes by, then small.
            let found = baselines(&spans, composer);
            let (second, third) = (first + 48.0, first + 72.0);
            for (a, b) in found.iter().zip([first, first, second, second, third]) {
                assert!(near(*a, b), "{found:?}");
            }
            assert_eq!(found.len(), 5);
        }
    }

    #[test]
    fn indents_in_a_shape_are_from_its_outer_edges() {
        let u = [
            (0.0, 0.0),
            (100.0, 0.0),
            (100.0, 50.0),
            (200.0, 50.0),
            (200.0, 0.0),
            (300.0, 0.0),
            (300.0, 60.0),
            (0.0, 60.0),
        ];
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 20.0);
        let (hamburg, antwerp) = (natural("Hamburg", &style), natural("Antwerp", &style));
        for composer in COMPOSERS {
            let lefts = |alignment| {
                let ps = crate::ParagraphStyle {
                    alignment,
                    composer,
                    start_indent: 7.0,
                    end_indent: 5.0,
                    ..Default::default()
                };
                let spans = [Span::new("Hamburg Antwerp", style.clone())];
                let frame = Frame::Shape {
                    shape: Shape::polygon(&u).unwrap(),
                    first_baseline: Default::default(),
                };
                let dictionaries = Dictionaries::default();
                let setting = set_lines(
                    &spans,
                    &[ps],
                    Orientation::Horizontal,
                    &frame,
                    &dictionaries,
                );
                let lines = setting.unwrap().lines;
                (lines[0].left, lines[1].left)
            };
            let left = lefts(crate::Alignment::Left);
            assert!(near(left.0, 7.0) && near(left.1, 200.0), "{left:?}");
            let right = lefts(crate::Alignment::Right);
            assert!(
                near(right.0, 100.0 - hamburg) && near(right.1, 295.0 - antwerp),
                "{right:?}"
            );
        }
    }

    #[test]
    fn a_word_wider_than_the_shape_is_cut_in_its_first_slot() {
        let narrow = [(0.0, 0.0), (50.0, 0.0), (50.0, 200.0), (0.0, 200.0)];
        for composer in COMPOSERS {
            let (lines, overflow) = shaped("Hamburg", crate::Alignment::Left, composer, &narrow);
            assert!(near(lines[0].0, first_baseline()) && !overflow, "{lines:?}");
            assert_eq!(lines.iter().map(|l| l.2).sum::<usize>(), 7);
        }
    }

    /// The columns of `text` in Noto Sans JP at 20 px in `frame`, each its center, start and
    /// how many glyphs it has.
    fn columns(text: &str, composer: crate::Composer, frame: &Frame) -> Vec<(f64, f64, usize)> {
        let style = CharacterStyle::new(&font("NotoSansJP-Regular.ttf"), 20.0);
        let ps = crate::ParagraphStyle {
            composer,
            ..Default::default()
        };
        let spans = [Span::new(text, style)];
        let dictionaries = Dictionaries::default();
        let setting = set_lines(&spans, &[ps], Orientation::Vertical, frame, &dictionaries);
        let lines = setting.unwrap().lines;
        (lines.iter())
            .map(|l| (l.baseline, l.left, l.glyphs.len()))
            .collect()
    }

    #[test]
    fn columns_in_a_rectangle_are_those_of_a_box() {
        let text = "港は静かだった。古い桟橋に船がゆっくりと揺れていた。";
        let rectangle = [(0.0, 0.0), (120.0, 0.0), (120.0, 150.0), (0.0, 150.0)];
        let shape = Frame::Shape {
            shape: Shape::polygon(&rectangle).unwrap(),
            first_baseline: Default::default(),
        };
        let boxed = Frame::Box {
            width: 120.0,
            height: 150.0,
            first_baseline: Default::default(),
        };
        for composer in COMPOSERS {
            let (a, b) = (
                columns(text, composer, &shape),
                columns(text, composer, &boxed),
            );
            assert!(a.len() > 1 && a.len() == b.len(), "{a:?} {b:?}");
            for (a, b) in a.iter().zip(&b) {
                assert!(
                    near(a.0, b.0) && near(a.1, b.1) && a.2 == b.2,
                    "{a:?} {b:?}"
                );
            }
        }
    }

    #[test]
    fn a_column_goes_on_past_a_notch_in_the_shape() {
        // A notch in the left edge, from 70 to 110 down, 60 deep.
        let notched = [
            (0.0, 0.0),
            (120.0, 0.0),
            (120.0, 180.0),
            (0.0, 180.0),
            (0.0, 110.0),
            (60.0, 110.0),
            (60.0, 70.0),
            (0.0, 70.0),
        ];
        let frame = Frame::Shape {
            shape: Shape::polygon(&notched).unwrap(),
            first_baseline: Default::default(),
        };
        let text = "港は静かだった。古い桟橋に船がゆっくりと揺れていた。カモメが空を舞っていた。";
        for composer in COMPOSERS {
            let found = columns(text, composer, &frame);
            // The columns right of the notch are whole; those left of it go on below it.
            let first = found[0];
            assert!(near(first.1, 0.0), "{found:?}");
            let left = (found.iter()).find(|c| -c.0 < 60.0 - 10.0).unwrap();
            let after = (found.iter()).find(|c| c.0 == left.0 && c.1 > 0.0).unwrap();
            assert!(near(left.1, 0.0) && after.1 >= 110.0, "{found:?}");
        }
    }

    /// `text` in Noto Sans at 32 px, in a box 400 by 200 px aligned `alignment`, with Roman
    /// hanging punctuation or not: its first line.
    fn hung(text: &str, alignment: crate::Alignment, roman_hanging: bool) -> Line {
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 32.0);
        let ps = crate::ParagraphStyle {
            alignment,
            roman_hanging,
            ..Default::default()
        };
        let (lines, _) = boxed(text, &style, ps, Orientation::Horizontal, (400.0, 200.0));
        lines[0].clone()
    }

    #[test]
    fn roman_hanging_punctuation_hangs_full_stops_whole_and_colons_half() {
        use crate::Alignment::*;
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 32.0);
        let stop = natural(".", &style);
        // At the start of a left-aligned line, a full stop hangs whole, a colon half.
        assert!(near(hung(".Hang", Left, true).glyphs[0].x, -stop));
        let colon = natural(":", &style);
        assert!(near(hung(":Hang", Left, true).glyphs[0].x, -colon / 2.0));
        // At the end of a right-aligned line, the full stop starts at the box's edge.
        let line = hung("Hang.", Right, true);
        assert!(near(line.glyphs[4].x, 400.0), "{:?}", line.glyphs[4]);
        // Without it, or with a mark that doesn't hang, the line keeps to the box.
        assert!(near(hung(".Hang", Left, false).glyphs[0].x, 0.0));
        assert!(near(hung("?Hang", Left, true).glyphs[0].x, 0.0));
        // Centered, the line moves by half what hangs at its end less what hangs at its start.
        let (plain, hanging) = (hung(":Hang.", Center, false), hung(":Hang.", Center, true));
        let moved = hanging.glyphs[0].x - plain.glyphs[0].x;
        assert!(near(moved, (stop - colon / 2.0) / 2.0), "{moved}");
    }

    #[test]
    fn a_justified_line_fills_its_box_and_what_its_marks_hang() {
        // "Hang test, " is the first line, spread until its comma starts at the box's edge.
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 32.0);
        let width = natural("Hang test", &style) as f32 + 6.0;
        let ps = crate::ParagraphStyle {
            alignment: crate::Alignment::JustifyLeft,
            roman_hanging: true,
            ..Default::default()
        };
        let text = "Hang test, more";
        let (lines, _) = boxed(text, &style, ps, Orientation::Horizontal, (width, 200.0));
        let comma = lines[0].glyphs[9];
        assert!(near(comma.x, f64::from(width)), "{comma:?} {width}");
    }

    #[test]
    fn two_marks_hang_at_a_lines_start_after_a_quotation_mark_and_one_at_its_end() {
        use crate::Alignment::*;
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 32.0);
        let start = |text| hung(text, Left, true).glyphs[0].x;
        assert!(near(
            start("\u{201C}\u{2018}Hang"),
            -natural("\u{201C}\u{2018}", &style)
        ));
        assert!(near(start("\u{201D}.Hang"), -natural("\u{201D}.", &style)));
        assert!(near(start(".\u{201D}Hang"), -natural(".", &style)));
        // At its end only the last one, which starts at the box's edge.
        let line = hung("Hang\u{2019}\u{201D}", Right, true);
        assert!(near(line.glyphs[5].x, 400.0), "{:?}", line.glyphs[5]);
    }

    #[test]
    fn a_mark_hangs_with_the_tracking_after_it_at_a_lines_start() {
        let style = CharacterStyle {
            tracking: 100,
            ..CharacterStyle::new(&font("NotoSans-Regular.ttf"), 32.0)
        };
        let ps = crate::ParagraphStyle {
            roman_hanging: true,
            ..Default::default()
        };
        let (lines, _) = boxed(".Hang", &style, ps, Orientation::Horizontal, (400.0, 200.0));
        // The letter after it starts at the box's edge.
        assert!(near(lines[0].glyphs[1].x, 0.0), "{:?}", lines[0].glyphs[1]);
    }

    #[test]
    fn marks_hang_past_the_ends_of_a_column() {
        let style = CharacterStyle {
            standard_vertical_roman: false,
            ..CharacterStyle::new(&font("NotoSans-Regular.ttf"), 32.0)
        };
        let ps = crate::ParagraphStyle {
            roman_hanging: true,
            ..Default::default()
        };
        let (lines, _) = boxed(".Hang", &style, ps, Orientation::Vertical, (200.0, 400.0));
        assert!(near(lines[0].glyphs[1].y, 0.0), "{:?}", lines[0].glyphs[1]);
    }

    #[test]
    fn point_type_and_right_to_left_paragraphs_hang_no_punctuation() {
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 32.0);
        for (direction, frame) in [
            (crate::Direction::LeftToRight, Frame::Point),
            (
                crate::Direction::RightToLeft,
                Frame::Box {
                    width: 400.0,
                    height: 200.0,
                    first_baseline: Default::default(),
                },
            ),
        ] {
            let lines = |roman_hanging| {
                let ps = crate::ParagraphStyle {
                    direction,
                    roman_hanging,
                    ..Default::default()
                };
                let spans = [Span::new(".Hang.", style.clone())];
                set_lines(
                    &spans,
                    &[ps],
                    Orientation::Horizontal,
                    &frame,
                    &Dictionaries::default(),
                )
                .unwrap()
                .lines
            };
            assert_eq!(lines(false), lines(true), "{direction:?}");
        }
    }

    /// The width of `text` in `style` on one line.
    fn natural(text: &str, style: &CharacterStyle) -> f64 {
        natural_in(text, &crate::ParagraphStyle::default(), style)
    }

    /// The width of `text` on one line in paragraph style `ps`.
    fn natural_in(text: &str, ps: &crate::ParagraphStyle, style: &CharacterStyle) -> f64 {
        let spans = [Span::new(text, style.clone())];
        point_lines(&spans, std::slice::from_ref(ps), Orientation::Horizontal)[0].width
    }

    #[test]
    fn lines_wrap_at_spaces_that_stay_past_the_box() {
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 20.0);
        let width = natural("aaa bbb", &style);
        let right = crate::ParagraphStyle {
            alignment: crate::Alignment::Right,
            ..Default::default()
        };
        let room = (width as f32 + 1.0, 200.0);
        let (lines, overflow) = boxed("aaa bbb ccc", &style, right, Orientation::Horizontal, room);
        assert!(!overflow);
        let glyphs: Vec<usize> = lines.iter().map(|l| l.glyphs.len()).collect();
        assert_eq!(glyphs, [8, 3]);
        // The space after "bbb" stays on its line, past the box: "bbb" ends at the right edge.
        assert!(
            near(lines[0].left + width, f64::from(room.0)),
            "{}",
            lines[0].left
        );
        assert!(near(
            lines[1].left + natural("ccc", &style),
            f64::from(room.0)
        ));
    }

    #[test]
    fn a_word_too_long_for_its_line_breaks_between_characters() {
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 20.0);
        let room = (natural("abc", &style) as f32 + 0.5, 200.0);
        // Without hyphenation (with it, a word that has break points breaks there first).
        let default = crate::ParagraphStyle {
            hyphenation: crate::Hyphenation {
                enabled: false,
                ..Default::default()
            },
            ..Default::default()
        };
        let (lines, _) = boxed(
            "abcdefgh",
            &style,
            default.clone(),
            Orientation::Horizontal,
            room,
        );
        let glyphs: Vec<usize> = lines.iter().map(|l| l.glyphs.len()).collect();
        assert_eq!(glyphs, [3, 3, 2]);
        // A character wider than the line hides it and the text after it.
        let (lines, overflow) = boxed(
            "aa\rWide",
            &style,
            default,
            Orientation::Horizontal,
            (natural("a", &style) as f32 + 0.5, 200.0),
        );
        let glyphs: Vec<usize> = lines.iter().map(|l| l.glyphs.len()).collect();
        assert_eq!((glyphs, overflow), (vec![1, 1], true));
    }

    #[test]
    fn a_line_doesnt_break_after_a_hyphen() {
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 20.0);
        let room = (natural("well-known", &style) as f32 + 1.0, 200.0);
        let default = crate::ParagraphStyle::default();
        let (lines, _) = boxed(
            "a well-known",
            &style,
            default,
            Orientation::Horizontal,
            room,
        );
        let glyphs: Vec<usize> = lines.iter().map(|l| l.glyphs.len()).collect();
        assert_eq!(glyphs, [2, 10]);
    }

    #[test]
    fn chinese_and_japanese_break_between_any_two_characters() {
        let style = CharacterStyle {
            kerning: crate::Kerning::Manual(0),
            ..CharacterStyle::new(&font("NotoSansJP-Regular.ttf"), 20.0)
        };
        let default = crate::ParagraphStyle::default();
        let (lines, _) = boxed(
            "日本語の文章",
            &style,
            default,
            Orientation::Horizontal,
            (70.0, 200.0),
        );
        let glyphs: Vec<usize> = lines.iter().map(|l| l.glyphs.len()).collect();
        assert_eq!(glyphs, [3, 3]);
        // And between one and a Latin letter, either way: "これはABAB" breaks after これは.
        let latin = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 20.0);
        let spans = [Span::new("これは", style.clone()), Span::new("ABAB", latin)];
        let room = Frame::Box {
            width: 70.0,
            height: 200.0,
            first_baseline: Default::default(),
        };
        let dictionaries = Dictionaries::default();
        let setting = set_lines(&spans, &[], Orientation::Horizontal, &room, &dictionaries);
        let lines = setting.unwrap().lines;
        let glyphs: Vec<usize> = lines.iter().map(|l| l.glyphs.len()).collect();
        assert_eq!(glyphs, [3, 4]);
    }

    #[test]
    fn the_first_baseline_is_the_top_of_d_below_the_box_top() {
        let noto = font("NotoSans-Regular.ttf");
        let style = CharacterStyle::new(&noto, 40.0);
        let default = crate::ParagraphStyle::default();
        let (lines, _) = boxed(
            "Hd\rx",
            &style,
            default,
            Orientation::Horizontal,
            (300.0, 300.0),
        );
        let d = f64::from(noto.default_instance().metrics().d_height) * 40.0;
        assert!(near(lines[0].baseline, d), "{}", lines[0].baseline);
        // The next one a leading lower, as in point type.
        assert!(near(lines[1].baseline, d + 48.0));
    }

    /// "Hd" then a raised, smaller "x" and "y" in Noto Sans at 40 px, in a 300 px box whose first
    /// baseline goes as `mode` and `offset` say, in `orientation`: its lines.
    fn first_line(
        mode: crate::FirstBaselineMode,
        offset: f32,
        orientation: Orientation,
    ) -> Vec<Line> {
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 40.0);
        let raised = CharacterStyle {
            baseline_shift: 30.0,
            ..CharacterStyle::new(&font("NotoSans-Regular.ttf"), 20.0)
        };
        let spans = [Span::new("Hd", style), Span::new("x\ry", raised)];
        let frame = Frame::Box {
            width: 300.0,
            height: 300.0,
            first_baseline: crate::FirstBaseline { mode, offset },
        };
        let default = [crate::ParagraphStyle::default()];
        set_lines(
            &spans,
            &default,
            orientation,
            &frame,
            &Dictionaries::default(),
        )
        .unwrap()
        .lines
    }

    #[test]
    fn a_first_baseline_goes_by_the_first_lines_largest_measure() {
        use crate::FirstBaselineMode::*;
        let m = font("NotoSans-Regular.ttf").metrics();
        // The 40 px characters' measure, the raised 20 px x's shift left out; the next line, y
        // alone, its own leading lower.
        for (mode, measure) in [
            (Ascent, f64::from(m.d_height) * 40.0),
            (CapHeight, f64::from(m.cap_height) * 40.0),
            (Leading, 48.0),
            (XHeight, f64::from(m.x_height) * 40.0),
        ] {
            let lines = first_line(mode, 0.0, Orientation::Horizontal);
            assert!(
                near(lines[0].baseline, measure),
                "{mode:?} {}",
                lines[0].baseline
            );
            assert!(near(lines[1].baseline, measure + 24.0), "{mode:?}");
        }
    }

    #[test]
    fn a_first_baseline_offset_sets_it_whatever_the_mode() {
        use crate::FirstBaselineMode::*;
        // Even above the ascent.
        for mode in [Ascent, CapHeight, Leading, XHeight] {
            let lines = first_line(mode, 12.0, Orientation::Horizontal);
            assert!(near(lines[0].baseline, 12.0), "{mode:?}");
        }
    }

    #[test]
    fn a_first_column_is_centered_half_a_cap_height_or_half_an_em_inside() {
        use crate::FirstBaselineMode::*;
        let cap = f64::from(font("NotoSans-Regular.ttf").metrics().cap_height) * 40.0;
        // Its center the offset less half the largest cap height inside the right edge, or
        // under Leading less half the largest size.
        let center = |mode| 300.0 + first_line(mode, 60.0, Orientation::Vertical)[0].baseline;
        assert!(near(center(CapHeight), 60.0 - cap / 2.0));
        assert!(near(center(Leading), 60.0 - 20.0));
    }

    #[test]
    fn an_empty_line_in_a_box_keeps_its_place() {
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 20.0);
        let default = crate::ParagraphStyle::default();
        let (lines, _) = boxed(
            "a\r\rb",
            &style,
            default,
            Orientation::Horizontal,
            (300.0, 300.0),
        );
        assert_eq!(lines.len(), 3);
        assert!(lines[1].glyphs.is_empty() && near(lines[2].baseline - lines[0].baseline, 48.0));
    }

    #[test]
    fn lines_below_the_box_are_hidden() {
        let noto = font("NotoSans-Regular.ttf");
        let style = CharacterStyle::new(&noto, 20.0);
        let d = f64::from(noto.default_instance().metrics().d_height) * 20.0;
        // Baselines at d, d + 24 and d + 48: a box down to the second keeps two.
        let room = (300.0, (d + 24.0) as f32);
        let default = crate::ParagraphStyle::default();
        let (lines, overflow) = boxed("a\rb\rc", &style, default, Orientation::Horizontal, room);
        assert_eq!((lines.len(), overflow), (2, true));
        let t = Text::new("a\rb\rc", style).in_box(room.0, room.1);
        let set = t.set((0.0, 0.0), &Dictionaries::default()).unwrap();
        assert!(set.overflow);
        // The text box holds the box.
        assert!(set.text_box[3] >= f64::from(room.1) && set.text_box[0] <= 0.0);
    }

    #[test]
    fn columns_wrap_at_the_box_bottom_from_its_right_edge() {
        let jp = font("NotoSansJP-Regular.ttf");
        let style = CharacterStyle {
            kerning: crate::Kerning::Manual(0),
            ..CharacterStyle::new(&jp, 20.0)
        };
        let default = crate::ParagraphStyle::default();
        let (lines, _) = boxed(
            "あいうえお",
            &style,
            default,
            Orientation::Vertical,
            (100.0, 50.0),
        );
        let glyphs: Vec<usize> = lines.iter().map(|l| l.glyphs.len()).collect();
        assert_eq!(glyphs, [2, 2, 1]);
        // The first column's center: the top of d less half the cap height in from the right.
        let m = jp.default_instance().metrics();
        let inset = (f64::from(m.d_height) - f64::from(m.cap_height) / 2.0) * 20.0;
        assert!(
            near(-lines[0].baseline, 100.0 - inset),
            "{}",
            lines[0].baseline
        );
        assert!(near(lines[1].baseline - lines[0].baseline, 24.0));
    }

    #[test]
    fn a_box_is_more_than_0_pixels_each_way() {
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 20.0);
        let units = Units {
            unit: crate::Unit::Pixels,
            ppi: 72.0,
        };
        for (w, h) in [(0.0, 10.0), (10.0, -1.0), (f32::NAN, 10.0)] {
            let t = Text::new("a", style.clone()).in_box(w, h);
            assert!(t.in_pixels(units).is_err(), "{w} {h}");
        }
    }

    /// `text` in Noto Sans at 20 px, in `language`, set in a box as wide as `fits` plus half a
    /// pixel, every paragraph in `paragraph`: each line's glyphs, and whether it ends with a
    /// hyphen.
    fn hyphenated(
        text: &str,
        fits: &str,
        paragraph: crate::ParagraphStyle,
        language: crate::Language,
    ) -> (Vec<(usize, bool)>, crate::layout::Setting) {
        let noto = font("NotoSans-Regular.ttf");
        let style = CharacterStyle {
            language,
            ..CharacterStyle::new(&noto, 20.0)
        };
        let hyphen = shape(
            &noto.default_instance(),
            "-",
            &[] as &[(&str, u32)],
            language,
        )
        .unwrap()[0]
            .id;
        let frame = Frame::Box {
            width: natural(fits, &style) as f32 + 0.5,
            height: 500.0,
            first_baseline: Default::default(),
        };
        let spans = [Span::new(text, style)];
        let dictionaries = Dictionaries::default();
        let setting = set_lines(
            &spans,
            &[paragraph],
            Orientation::Horizontal,
            &frame,
            &dictionaries,
        )
        .unwrap();
        let lines = setting
            .lines
            .iter()
            .map(|l| {
                (
                    l.glyphs.len(),
                    l.glyphs.last().is_some_and(|g| g.id == hyphen),
                )
            })
            .collect();
        (lines, setting)
    }

    #[test]
    fn a_word_that_doesnt_fit_is_hyphenated_at_its_last_point_that_fits() {
        let default = crate::ParagraphStyle::default();
        let english = crate::Language::EnglishUsa;
        // hy-phen-ation: "hyphen-" fits.
        let (lines, _) = hyphenated("hyphenation is", "hyphen-", default.clone(), english);
        assert_eq!(lines[0], (7, true));
        // Off, the word breaks between characters.
        let off = crate::ParagraphStyle {
            hyphenation: crate::Hyphenation {
                enabled: false,
                ..Default::default()
            },
            ..default
        };
        let (lines, _) = hyphenated("hyphenation is", "hyphen-", off, english);
        assert_eq!(lines[0], (6, false));
    }

    #[test]
    fn a_line_ending_within_the_zone_isnt_hyphenated() {
        let english = crate::Language::EnglishUsa;
        let zone = |zone| crate::ParagraphStyle {
            hyphenation: crate::Hyphenation {
                zone,
                ..Default::default()
            },
            composer: crate::Composer::SingleLine,
            ..Default::default()
        };
        // "aa " leaves some 70 px at the end of the line: within a zone of 100 px, the word goes
        // to the next line (where it is hyphenated, alone on it).
        let (lines, _) = hyphenated("aa hyphenation is", "aa hyphen-", zone(36.0), english);
        assert_eq!(lines[0], (10, true));
        let (lines, _) = hyphenated("aa hyphenation is", "aa hyphen-", zone(100.0), english);
        assert_eq!(lines[0], (3, false));
    }

    #[test]
    fn at_most_the_limit_of_lines_end_with_a_hyphen_in_a_row() {
        let english = crate::Language::EnglishUsa;
        let limit = |limit| crate::ParagraphStyle {
            hyphenation: crate::Hyphenation {
                limit,
                ..Default::default()
            },
            ..Default::default()
        };
        // hy-phen-ation, in a box as wide as "phen-": two hyphens in a row, or one.
        let (lines, _) = hyphenated("hyphenation is", "phen-", limit(8), english);
        assert_eq!((lines[0].1, lines[1].1), (true, true));
        let (lines, _) = hyphenated("hyphenation is", "phen-", limit(1), english);
        assert_eq!((lines[0].1, lines[1].1), (true, false));
    }

    #[test]
    fn a_word_followed_by_punctuation_is_hyphenated() {
        let default = crate::ParagraphStyle::default();
        let english = crate::Language::EnglishUsa;
        // The comma is what doesn't fit: the word before it breaks.
        let (lines, _) = hyphenated("a hyphenation, is", "a hyphenation", default, english);
        assert_eq!(lines[0], (9, true));
    }

    #[test]
    fn a_language_without_patterns_isnt_hyphenated() {
        let default = crate::ParagraphStyle::default();
        let french = crate::Language::French;
        let (lines, setting) = hyphenated("hyphenation is", "hyphen-", default, french);
        assert_eq!(lines[0], (6, false));
        assert_eq!(setting.unhyphenated, [french]);
    }

    /// "aaa bbb ccc ddd eee" in Noto Sans at 20 px, aligned `alignment`, in a box as wide as
    /// "aaa bbb ccc" plus `extra` pixels, set by the single-line composer: the x of each line's
    /// glyphs.
    fn justified(alignment: crate::Alignment, extra: f32) -> Vec<Vec<f64>> {
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 20.0);
        let paragraph = crate::ParagraphStyle {
            alignment,
            composer: crate::Composer::SingleLine,
            ..Default::default()
        };
        let room = (natural("aaa bbb ccc", &style) as f32 + extra, 200.0);
        let (lines, _) = boxed(
            "aaa bbb ccc ddd eee",
            &style,
            paragraph,
            Orientation::Horizontal,
            room,
        );
        lines
            .iter()
            .map(|l| l.glyphs.iter().map(|g| g.x).collect())
            .collect()
    }

    /// How many glyphs each line of `spans` has, in Noto Sans at 20 px, the flagged ones in No
    /// Break, broken by `composer` in a box as wide as `fits`.
    fn unbroken(spans: &[(&str, bool)], fits: &str, composer: crate::Composer) -> Vec<usize> {
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 20.0);
        let frame = Frame::Box {
            width: natural(fits, &style) as f32 + 0.5,
            height: 500.0,
            first_baseline: Default::default(),
        };
        let spans: Vec<Span> = spans
            .iter()
            .map(|&(text, no_break)| {
                let style = CharacterStyle {
                    no_break,
                    ..style.clone()
                };
                Span::new(text, style)
            })
            .collect();
        let paragraph = crate::ParagraphStyle {
            composer,
            ..Default::default()
        };
        let dictionaries = Dictionaries::default();
        let horizontal = Orientation::Horizontal;
        let setting = set_lines(&spans, &[paragraph], horizontal, &frame, &dictionaries).unwrap();
        setting.lines.iter().map(|l| l.glyphs.len()).collect()
    }

    #[test]
    fn a_line_doesnt_end_between_characters_in_no_break() {
        for composer in [crate::Composer::SingleLine, crate::Composer::EveryLine] {
            let lines = |spans: &[(&str, bool)], fits: &str| unbroken(spans, fits, composer);
            // The line ends before the run instead of inside it.
            let run = |set| lines(&[("aaaa ", false), ("bbb ccc", set)], "aaaa bbb");
            assert_eq!(run(false), [9, 3], "{composer:?}");
            assert_eq!(run(true), [5, 7], "{composer:?}");
            // Two runs side by side are kept together; a character without it parts them.
            let two = [("aaaa ", false), ("bbb ", true), ("ccc", true)];
            assert_eq!(lines(&two, "aaaa bbb"), [5, 7], "{composer:?}");
            let parted = [("aaaa ", false), ("bbb", true), (" ", false), ("ccc", true)];
            assert_eq!(lines(&parted, "aaaa bbb"), [9, 3], "{composer:?}");
            // A word in it isn't hyphenated: too long for a line, it is hidden, and the text
            // after it with it.
            let word = |set| lines(&[("aaaa ", false), ("hyphenation", set)], "hyphen-");
            assert_eq!(word(false), [5, 7, 5], "{composer:?}");
            assert_eq!(word(true), [5], "{composer:?}");
            // Only its characters are kept together: a hyphen may part the rest of the word.
            let half = [("hyphen", true), ("ation is", false)];
            assert_eq!(lines(&half, "hyphen-"), [7, 8], "{composer:?}");
            // Nor is it cut from what a line can't end after.
            let tied = [("aaaa bbb", false), (" ccc", true), (" d", false)];
            assert_eq!(lines(&tied, "aaaa b"), [5], "{composer:?}");
        }
    }

    #[test]
    fn a_box_that_hides_lines_is_composed_for_the_lines_it_shows() {
        // In a box as wide as "aaa bbb ccc", 200 pixels tall or one line tall.
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 20.0);
        let text = "aaa bbb ccc dddddd eeeeee f";
        let width = natural("aaa bbb ccc", &style) as f32 + 0.5;
        let default = crate::ParagraphStyle::default;
        let tall = boxed(
            text,
            &style,
            default(),
            Orientation::Horizontal,
            (width, 200.0),
        );
        let short = boxed(
            text,
            &style,
            default(),
            Orientation::Horizontal,
            (width, 30.0),
        );
        let glyphs = |lines: &[Line]| lines.iter().map(|l| l.glyphs.len()).collect::<Vec<_>>();
        // Shown whole, the first line leaves "ccc" to the next one, to spare the lines after it;
        // shown alone, it takes "ccc" too.
        assert_eq!(glyphs(&tall.0), [8, 11, 8]);
        assert_eq!((glyphs(&short.0), short.1), (vec![12], true));
    }

    #[test]
    fn a_ragged_line_past_its_squeeze_narrows_its_paragraph() {
        // "nnnn nnnn nnnn" at 40 pixels: 9 gaps inside its words, 4 % of a 10.4-pixel space
        // each, may squeeze 3.74 pixels, within 2 % of the line (6.35 pixels).
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 40.0);
        let natural = natural("nnnn nnnn nnnn", &style) as f32;
        let set = |over: f32| {
            let ps = crate::ParagraphStyle::default();
            let size = (natural - over, 400.0);
            boxed(
                "nnnn nnnn nnnn nn",
                &style,
                ps,
                Orientation::Horizontal,
                size,
            )
            .0
        };
        let scales = |lines: &[Line]| {
            let scales = lines
                .iter()
                .flat_map(|l| l.glyphs.iter().map(|g| g.x_scale));
            scales
                .map(|x| (x * 1000.0).round() / 1000.0)
                .collect::<Vec<_>>()
        };
        // 3.5 pixels over: squeezed, its word spaces shrunk.
        let squeezed = set(3.5);
        assert_eq!(squeezed.len(), 2);
        assert!(scales(&squeezed).iter().all(|&x| x == 1.0));
        // 3.75 pixels over: the whole paragraph at 98 %, the last line too.
        let narrowed = set(3.75);
        assert_eq!(narrowed.len(), 2);
        assert!(scales(&narrowed).iter().all(|&x| x == 0.98));
        // 6.5 pixels over, past 2 %: the line breaks before its last word.
        assert!(set(6.5)[0].glyphs.len() < squeezed[0].glyphs.len());
        // A paragraph of one line is squeezed up to 2 %, never narrowed.
        let ps = crate::ParagraphStyle::default();
        let size = (natural - 6.0, 400.0);
        let (alone, _) = boxed("nnnn nnnn nnnn", &style, ps, Orientation::Horizontal, size);
        assert_eq!(alone.len(), 1);
        assert!(scales(&alone).iter().all(|&x| x == 1.0));
        assert!((alone[0].width - f64::from(natural - 6.0)).abs() < 0.01);
    }

    #[test]
    fn a_han_line_runs_past_its_edge_by_2_percent_its_characters_closing_up_or_narrowed() {
        // Twelve characters of 40 pixels: 11 gaps of 4 % of a 0.224-em space may squeeze 3.94
        // pixels; the line may run 9.6 pixels past.
        let style = CharacterStyle::new(&font("NotoSansJP-Regular.ttf"), 40.0);
        let line = "山川田口日月木水火土金石";
        let natural = natural(line, &style) as f32;
        let set = |over: f32| {
            let ps = crate::ParagraphStyle::default();
            let size = (natural - over, 400.0);
            let text = format!("{line}竹米");
            boxed(&text, &style, ps, Orientation::Horizontal, size).0
        };
        let first = |lines: &[Line]| {
            let scale = (lines[0].glyphs[0].x_scale * 1000.0).round() / 1000.0;
            (lines[0].glyphs.len(), scale)
        };
        assert_eq!(first(&set(3.5)), (12, 1.0));
        assert_eq!(first(&set(9.0)), (12, 0.98));
        assert_eq!(set(10.0)[0].glyphs.len(), 11);
    }

    #[test]
    fn a_column_past_its_edge_closes_up_and_narrows_its_glyphs_across() {
        // The same twelve characters down a column: the same cutoff, 3.94 pixels.
        let style = CharacterStyle::new(&font("NotoSansJP-Regular.ttf"), 40.0);
        let line = "山川田口日月木水火土金石";
        let spans = [Span::new(line, style.clone())];
        let natural = point_lines(&spans, &[], Orientation::Vertical)[0].width as f32;
        let set = |over: f32| {
            let ps = crate::ParagraphStyle::default();
            let size = (400.0, natural - over);
            let text = format!("{line}竹米");
            boxed(&text, &style, ps, Orientation::Vertical, size).0
        };
        let first = |lines: &[Line]| {
            let glyphs = &lines[0].glyphs;
            let scale = (glyphs[0].x_scale * 1000.0).round() / 1000.0;
            let length = glyphs[11].y - glyphs[0].y;
            (glyphs.len(), scale, length)
        };
        let ((n, scale, squeezed), (_, _, full)) = (first(&set(3.5)), first(&set(-1.0)));
        assert_eq!((n, scale), (12, 1.0));
        assert!((full - squeezed - 3.5).abs() < 0.01);
        // Past the cutoff, the glyphs are narrowed across the column, still closed up along it.
        let (n, scale, narrowed) = first(&set(9.0));
        assert_eq!((n, scale), (12, 0.98));
        assert!((full - narrowed - 9.0).abs() < 0.01);
        assert_eq!(set(10.0)[0].glyphs.len(), 11);
    }

    #[test]
    fn a_broken_han_paragraph_is_widened_when_its_lines_fit_so_for_less() {
        let scale = |text: &str, file: &str, width: f32| {
            let style = CharacterStyle::new(&font(file), 40.0);
            let ps = crate::ParagraphStyle::default();
            let (lines, _) = boxed(text, &style, ps, Orientation::Horizontal, (width, 400.0));
            (lines[0].glyphs[0].x_scale * 1000.0).round() / 1000.0
        };
        // Twelve characters in a box 3 % narrower: the last goes down, and the lines fit at
        // 101 %, which leaves less slack.
        let han = "山川田口日月木水火土金石竹米";
        assert_eq!(scale(han, "NotoSansJP-Regular.ttf", 465.6), 1.01);
        // 2 pixels short of the box, the first line wouldn't fit at 101 %.
        assert_eq!(scale(han, "NotoSansJP-Regular.ttf", 482.0), 1.0);
        // Latin text isn't widened.
        assert_eq!(scale("aaa bbb ccc ddd", "NotoSans-Regular.ttf", 120.0), 1.0);
    }

    #[test]
    fn a_paragraphs_last_line_runs_past_as_any_other() {
        // "nnnnn nnnnn nnnnn" after a line that can't take a word more: 12 gaps inside its words
        // may squeeze 4.99 pixels.
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 40.0);
        let last = "nnnnn nnnnn nnnnn";
        let natural = natural(last, &style) as f32;
        let set = |over: f32, alignment| {
            let ps = crate::ParagraphStyle {
                alignment,
                ..Default::default()
            };
            let text = format!("nnnn nnnn nnnn {last}");
            let (lines, _) = boxed(
                &text,
                &style,
                ps,
                Orientation::Horizontal,
                (natural - over, 400.0),
            );
            let scale = (lines[1].glyphs[0].x_scale * 1000.0).round() / 1000.0;
            (lines.len(), scale)
        };
        use crate::Alignment::{JustifyLeft, Left};
        // Squeezed, then the paragraph at 98 %, then the last word on a line of its own.
        assert_eq!(set(4.5, Left), (2, 1.0));
        assert_eq!(set(6.0, Left), (2, 0.98));
        assert_eq!(set(8.5, Left), (3, 1.0));
        // A justified paragraph's last line is only squeezed.
        assert_eq!(set(6.0, JustifyLeft), (2, 1.0));
    }

    #[test]
    fn a_line_as_wide_as_its_box_fits_it() {
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 40.0);
        let width = natural("nnn nnnn", &style) as f32;
        for composer in [crate::Composer::SingleLine, crate::Composer::EveryLine] {
            let ps = crate::ParagraphStyle {
                composer,
                ..Default::default()
            };
            let (lines, _) = boxed(
                "nnn nnnn nnnnn",
                &style,
                ps,
                Orientation::Horizontal,
                (width, 400.0),
            );
            assert_eq!(lines.len(), 2, "{composer:?}");
        }
    }

    #[test]
    fn a_right_to_left_paragraph_measures_its_indents_from_the_right() {
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 40.0);
        let width = natural("nnn", &style);
        let left_edge = |alignment, first: bool| {
            let ps = crate::ParagraphStyle {
                alignment,
                direction: crate::Direction::RightToLeft,
                start_indent: 30.0,
                end_indent: 20.0,
                first_line_indent: 10.0,
                ..Default::default()
            };
            let (lines, _) = boxed(
                "nnn\u{2028}nnn",
                &style,
                ps,
                Orientation::Horizontal,
                (400.0, 400.0),
            );
            lines[usize::from(!first)].glyphs[0].x
        };
        use crate::Alignment::{Left, Right};
        // The start and first-line indents from the right edge, the end indent from the left.
        assert!((left_edge(Right, true) - (400.0 - 40.0 - width)).abs() < 1e-6);
        assert!((left_edge(Right, false) - (400.0 - 30.0 - width)).abs() < 1e-6);
        assert!((left_edge(Left, true) - 20.0).abs() < 1e-6);
    }

    #[test]
    fn right_to_left_point_type_mirrors_its_indents() {
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 40.0);
        let width = natural("nnn", &style);
        let left_edge = |alignment, first: bool| {
            let ps = crate::ParagraphStyle {
                alignment,
                direction: crate::Direction::RightToLeft,
                start_indent: 30.0,
                end_indent: 20.0,
                first_line_indent: 10.0,
                ..Default::default()
            };
            let spans = [Span::new("nnn\u{2028}nnn", style.clone())];
            point_lines(&spans, &[ps], Orientation::Horizontal)[usize::from(!first)].glyphs[0].x
        };
        use crate::Alignment::{Center, Left, Right};
        // Right-aligned lines moved left by the start indent, left-aligned ones right by the end
        // indent, the first line left by its indent whatever the alignment.
        assert!((left_edge(Right, true) - (-width - 40.0)).abs() < 1e-6);
        assert!((left_edge(Right, false) - (-width - 30.0)).abs() < 1e-6);
        assert!((left_edge(Left, true) - 10.0).abs() < 1e-6);
        assert!((left_edge(Left, false) - 20.0).abs() < 1e-6);
        assert!((left_edge(Center, true) - (-width / 2.0 - 10.0)).abs() < 1e-6);
    }

    #[test]
    fn a_ragged_japanese_paragraph_is_broken_at_full_size_and_at_98_percent() {
        let style = CharacterStyle {
            language: crate::Language::Japanese,
            ..CharacterStyle::new(&font("NotoSansJP-Regular.ttf"), 40.0)
        };
        let line = "山川田口日月木水火土。";
        let width = natural(line, &style);
        // 7 pixels past, the line fits at 98 %, which costs less than breaking before the period;
        // 9 pixels past, it fits at neither scale.
        for (over, count) in [(7.0, 11), (9.0, 10)] {
            let (lines, _) = boxed(
                &format!("{line}金石竹米"),
                &style,
                crate::ParagraphStyle::default(),
                Orientation::Horizontal,
                ((width - over) as f32, 400.0),
            );
            assert_eq!(lines[0].glyphs.len(), count, "{over}");
        }
    }

    #[test]
    fn a_kinsoku_set_keeps_its_characters_off_a_lines_start_and_end() {
        use crate::Kinsoku::{Hard, None, Soft};
        let style = CharacterStyle {
            language: crate::Language::Japanese,
            ..CharacterStyle::new(&font("NotoSansJP-Regular.ttf"), 32.0)
        };
        // The first line of `text` in a box 2 pixels wider than `head`, under `kinsoku`.
        let first = |head: &str, text: &str, kinsoku| {
            let ps = crate::ParagraphStyle {
                kinsoku,
                ..Default::default()
            };
            let w = natural(head, &style) as f32 + 2.0;
            let (lines, _) = boxed(text, &style, ps, Orientation::Horizontal, (w, 400.0));
            lines[0].glyphs.len()
        };
        let ten = "山川田口日月木水火土";
        // A full stop may start a line only without a set; a small kana, under Soft too.
        for (c, soft) in [('。', 9), ('っ', 10)] {
            let text = format!("{ten}{c}金石");
            assert_eq!(first(ten, &text, None), 10, "{c}");
            assert_eq!(first(ten, &text, Hard), 9, "{c}");
            assert_eq!(first(ten, &text, Soft), soft, "{c}");
        }
        // An opening bracket may not end a line; two ellipses may not be split, though a line
        // may break before and between them.
        let nine = "山川田口日月木水火";
        let bracket = format!("{nine}「土」金石");
        assert_eq!(first(&format!("{nine}「"), &bracket, Hard), 9);
        let ellipses = format!("{nine}……金石");
        assert_eq!(first(&format!("{nine}…"), &ellipses, None), 10);
        assert_eq!(first(&format!("{nine}…"), &ellipses, Hard), 9);
    }

    #[test]
    fn burasagari_hangs_a_full_stop_past_the_end_of_its_line() {
        use crate::Burasagari::{Force, None, Regular};
        let style = CharacterStyle {
            language: crate::Language::Japanese,
            ..CharacterStyle::new(&font("NotoSansJP-Regular.ttf"), 32.0)
        };
        let ten = "山川田口日月木水火土";
        let width = natural(ten, &style);
        let lines = |burasagari, alignment| {
            let ps = crate::ParagraphStyle {
                kinsoku: crate::Kinsoku::Hard,
                burasagari,
                alignment,
                ..Default::default()
            };
            let text = format!("{ten}。金石");
            let w = (width + 8.0) as f32;
            boxed(&text, &style, ps, Orientation::Horizontal, (w, 400.0)).0
        };
        use crate::Alignment::{JustifyLeft, Left};
        // Without burasagari the full stop can't start a line, so the last kanji goes with it.
        assert_eq!(lines(None, Left)[0].glyphs.len(), 9);
        // Hanging, it starts at the box's edge, 8 pixels past where it follows the kanji unspread,
        // the kanji spread to reach it; Regular leaves a justified line as it is.
        let unspread = &lines(Regular, JustifyLeft)[0];
        assert_eq!(unspread.glyphs.len(), 11);
        for (burasagari, alignment) in [(Regular, Left), (Force, Left), (Force, JustifyLeft)] {
            let first = &lines(burasagari, alignment)[0];
            assert_eq!(first.glyphs.len(), 11, "{burasagari:?}");
            let past = first.glyphs[10].x - unspread.glyphs[10].x;
            assert!(
                (past - 8.0).abs() < 0.01,
                "{burasagari:?} {alignment:?}: {past}"
            );
        }
    }

    #[test]
    fn a_mojikumi_set_widens_a_justified_lines_marks_before_its_other_gaps() {
        let style = CharacterStyle {
            language: crate::Language::Japanese,
            ..CharacterStyle::new(&font("NotoSansJP-Regular.ttf"), 32.0)
        };
        let ps = crate::ParagraphStyle {
            mojikumi: crate::Mojikumi::YakumonoHankaku,
            alignment: crate::Alignment::JustifyLeft,
            ..Default::default()
        };
        let line = "山川田口」日月木水火土";
        let width = natural_in(line, &ps, &style);
        let gaps = |over: f64| {
            let w = (width + over) as f32;
            let text = format!("{line}金石");
            let lines = boxed(
                &text,
                &style,
                ps.clone(),
                Orientation::Horizontal,
                (w, 400.0),
            )
            .0;
            let x: Vec<f64> = lines[0].glyphs.iter().map(|g| g.x).collect();
            x.windows(2).map(|p| p[1] - p[0]).collect::<Vec<f64>>()
        };
        // The closing bracket's blank half widens first, set from its em box; then the gaps
        // between kanji, not those beside the bracket.
        let near = |a: &[f64], b: &[f64]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01);
        let some = [32.0, 32.0, 32.0, 32.0, 28.0, 32.0, 32.0, 32.0, 32.0, 32.0];
        assert!(near(&gaps(12.0), &some), "{:?}", gaps(12.0));
        let full = [33.0, 33.0, 33.0, 32.0, 32.0, 33.0, 33.0, 33.0, 33.0, 33.0];
        assert!(near(&gaps(24.0), &full), "{:?}", gaps(24.0));
    }

    #[test]
    fn a_line_that_pushes_in_a_full_stop_narrows_its_full_width_marks() {
        use crate::KinsokuOrder::{PushInFirst, PushOutFirst};
        let style = CharacterStyle {
            language: crate::Language::Japanese,
            ..CharacterStyle::new(&font("NotoSansJP-Regular.ttf"), 32.0)
        };
        let ps = |kinsoku_order| crate::ParagraphStyle {
            mojikumi: crate::Mojikumi::YakumonoZenkaku,
            kinsoku: crate::Kinsoku::Hard,
            kinsoku_order,
            composer: crate::Composer::SingleLine,
            ..Default::default()
        };
        let line = "山川田口」日月木水火";
        let w = (natural_in(line, &ps(PushInFirst), &style) + 16.0) as f32;
        let text = format!("{line}。金石米花");
        let lines = |order| {
            boxed(
                &text,
                &style,
                ps(order),
                Orientation::Horizontal,
                (w, 400.0),
            )
            .0
        };
        // The full stop takes the bracket's blank half; pushing out first, it takes the last
        // kanji to the next line with it.
        let pushed = &lines(PushInFirst)[0];
        assert_eq!(pushed.glyphs.len(), 11);
        assert!((pushed.glyphs[5].x - pushed.glyphs[4].x - 16.0).abs() < 0.01);
        assert_eq!(lines(PushOutFirst)[0].glyphs.len(), 9);
    }

    #[test]
    fn a_gyomatsu_set_measures_a_closing_mark_at_a_lines_end_as_it_draws_it() {
        let style = CharacterStyle {
            language: crate::Language::Japanese,
            ..CharacterStyle::new(&font("NotoSansJP-Regular.ttf"), 32.0)
        };
        let ten = "山川田口日月木水火土";
        // Half an em past the ten kanji: room for the full stop halved at the line's end.
        let w = (natural(ten, &style) + 16.0) as f32;
        for composer in [crate::Composer::SingleLine, crate::Composer::EveryLine] {
            let ps = crate::ParagraphStyle {
                mojikumi: crate::Mojikumi::GyomatsuYakumonoHankaku,
                composer,
                ..Default::default()
            };
            let text = format!("{ten}。金石");
            let (lines, _) = boxed(&text, &style, ps, Orientation::Horizontal, (w, 400.0));
            assert_eq!(lines[0].glyphs.len(), 11, "{composer:?}");
        }
    }

    #[test]
    fn a_justified_line_without_word_spaces_runs_past_by_its_cutoff() {
        let style = CharacterStyle::new(&font("NotoSansJP-Regular.ttf"), 32.0);
        let line = "山川田口日月木水火土金石竹米";
        let width = natural(line, &style);
        let ps = crate::ParagraphStyle {
            alignment: crate::Alignment::JustifyLeft,
            ..Default::default()
        };
        // Its cutoff: 4 % of the font's space for each of its 13 gaps, about 3.7 pixels.
        for (over, count) in [(2.0, 14), (6.0, 13)] {
            let (lines, _) = boxed(
                &format!("{line}花草"),
                &style,
                ps.clone(),
                Orientation::Horizontal,
                ((width - over) as f32, 400.0),
            );
            assert_eq!(lines[0].glyphs.len(), count, "{over}");
        }
    }

    #[test]
    fn a_justified_line_fills_the_box_its_word_spaces_taking_the_slack() {
        use crate::Alignment::*;
        let ragged = justified(Left, 10.0);
        let filled = justified(JustifyLeft, 10.0);
        assert_eq!(ragged.len(), 2);
        // "aaa bbb ccc ": its first word stays, the next ones move by half the slack each.
        let (r, f) = (&ragged[0], &filled[0]);
        assert!(near(f[0], r[0]) && near(f[4], r[4] + 5.0) && near(f[10], r[10] + 10.0));
        // The last line as the alignment says: left, centered, or justified.
        assert_eq!(filled[1], ragged[1]);
        let centered = justified(JustifyCenter, 10.0);
        assert!(centered[1][0] > ragged[1][0] + 1.0);
        let all = justified(JustifyAll, 10.0);
        assert!(all[1][4] > ragged[1][4] + 1.0);
    }

    #[test]
    fn a_justified_line_may_shrink_to_fit() {
        use crate::Alignment::*;
        // A pixel short of "aaa bbb ccc": ragged, "ccc" goes to the next line; justified, the
        // two word spaces give half a pixel each.
        assert_eq!(justified(Left, -1.0)[0].len(), 8);
        let natural = justified(Left, 10.0);
        let shrunk = justified(JustifyLeft, -1.0);
        assert_eq!(shrunk[0].len(), 12);
        assert!(near(shrunk[0][10], natural[0][10] - 1.0), "{:?}", shrunk[0]);
    }

    #[test]
    fn point_type_cant_be_justified() {
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 20.0);
        let units = Units {
            unit: crate::Unit::Pixels,
            ppi: 72.0,
        };
        let justified = crate::ParagraphStyle {
            alignment: crate::Alignment::JustifyLeft,
            ..Default::default()
        };
        let t = Text::new("a b", style).paragraph(justified);
        assert!(t.in_pixels(units).is_err());
        assert!(t.in_box(100.0, 100.0).in_pixels(units).is_ok());
    }

    #[test]
    fn a_line_ended_by_a_soft_return_is_justified() {
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 20.0);
        let room = (natural("aaa bbb", &style) as f32 + 20.0, 200.0);
        let lines = |alignment| {
            let paragraph = crate::ParagraphStyle {
                alignment,
                ..Default::default()
            };
            let (lines, _) = boxed(
                "aaa bbb\u{3}ccc ddd",
                &style,
                paragraph,
                Orientation::Horizontal,
                room,
            );
            lines
        };
        let (ragged, justified) = (
            lines(crate::Alignment::Left),
            lines(crate::Alignment::JustifyLeft),
        );
        // "bbb" moves right by the slack; the paragraph's last line stays.
        assert!(near(justified[0].glyphs[4].x, ragged[0].glyphs[4].x + 20.0));
        assert_eq!(justified[1].glyphs, ragged[1].glyphs);
    }

    /// Arabic `text`, right to left in `alignment`, in a box `extra` pixels wider than `first`
    /// on one line, its font's tatweel glyph, and the tatweel's length, in pixels.
    fn arabic(
        text: &str,
        first: &str,
        alignment: crate::Alignment,
        extra: f64,
    ) -> (Vec<Line>, u32, f64) {
        let font = Instance::from(&font("NotoSansArabic-Medium.ttf"));
        let style = CharacterStyle::new(&font, 20.0);
        let paragraph = crate::ParagraphStyle {
            alignment,
            direction: crate::Direction::RightToLeft,
            ..Default::default()
        };
        let spans = [Span::new(first, style.clone())];
        let natural = point_lines(
            &spans,
            std::slice::from_ref(&paragraph),
            Orientation::Horizontal,
        )[0]
        .width;
        let room = ((natural + extra) as f32, 200.0);
        let (lines, _) = boxed(text, &style, paragraph, Orientation::Horizontal, room);
        let (tatweel, advance) = font.tatweel().unwrap();
        (lines, tatweel, f64::from(advance) * 20.0)
    }

    /// How many tatweels `line` draws.
    fn tatweels(line: &Line, tatweel: u32) -> usize {
        line.glyphs.iter().filter(|g| g.id == tatweel).count()
    }

    #[test]
    fn a_justified_arabic_line_lengthens_its_words_before_its_word_spaces() {
        use crate::Alignment::*;
        // Two words, a kashida each, 60 pixels of room to spare: each kashida two tatweels
        // long, the word space the rest.
        let (lines, tatweel, length) = arabic("علم جميل\u{3}قلم", "علم جميل", JustifyRight, 60.0);
        assert_eq!(tatweels(&lines[0], tatweel), 4);
        assert!(near(lines[0].kashidas, 4.0 * length));
        // Ragged, and on the paragraph's last line, none.
        let (ragged, _, _) = arabic("علم جميل\u{3}قلم", "علم جميل", Right, 60.0);
        assert_eq!(tatweels(&ragged[0], tatweel), 0);
        assert_eq!(tatweels(&lines[1], tatweel), 0);
        // 3 pixels to spare past the tatweels it holds back: the kashidas take them, each
        // drawn with a second tatweel that overlaps the first.
        let extra = 2.0 * length + 3.0;
        let (lines, _, _) = arabic("علم جميل\u{3}قلم", "علم جميل", JustifyRight, extra);
        assert!(near(lines[0].kashidas, 2.0 * length + 3.0));
        assert_eq!(tatweels(&lines[0], tatweel), 4);
    }

    #[test]
    fn a_justified_arabic_line_holds_a_tatweel_back_per_word() {
        // Three words with a kashida each and two word spaces, which may shrink by 2 pixels in
        // all: the line holds a tatweel back per word, less those 2 pixels.
        let text = "علم جميل قلم\u{3}قلم";
        let (_, _, length) = arabic(text, "علم", crate::Alignment::Right, 0.0);
        let first = |extra| {
            let (lines, _, _) = arabic(text, "علم جميل قلم", crate::Alignment::JustifyRight, extra);
            lines.len()
        };
        assert_eq!(first(3.0 * length - 1.0), 2);
        assert_eq!(first(2.0 * length), 3);
    }

    #[test]
    fn a_word_alone_on_a_justified_line_keeps_its_letters_joined() {
        use crate::Alignment::JustifyRight;
        // A kashida and no letter that joins nothing after it: the kashida two tatweels long,
        // the line short of its room.
        let (lines, tatweel, length) = arabic("علم\u{3}قلم", "علم", JustifyRight, 60.0);
        assert_eq!(tatweels(&lines[0], tatweel), 2);
        let (ragged, _, _) = arabic("علم\u{3}قلم", "علم", crate::Alignment::Right, 60.0);
        assert!(near(lines[0].width, ragged[0].width + 2.0 * length));
        // Its alefs open gaps after them, which fill the room.
        let (lines, _, _) = arabic("الكتابة\u{3}قلم", "الكتابة", JustifyRight, 60.0);
        let (ragged, _, _) = arabic("الكتابة\u{3}قلم", "الكتابة", crate::Alignment::Right, 60.0);
        assert!(
            near(lines[0].width, ragged[0].width + 60.0),
            "{}",
            lines[0].width
        );
    }

    /// The kashidas of "علم جميل" in a justified line wider than it by `tatweels`, under
    /// `kashida_width`: how many it has, and their length, in tatweels.
    fn kashidas(kashida_width: crate::KashidaWidth, tatweels: f64) -> (usize, f64) {
        let instance = Instance::from(&font("NotoSansArabic-Medium.ttf"));
        let style = CharacterStyle::new(&instance, 20.0);
        let ps = crate::ParagraphStyle {
            alignment: crate::Alignment::JustifyRight,
            direction: crate::Direction::RightToLeft,
            kashida_width,
            ..Default::default()
        };
        let length = f64::from(instance.tatweel().unwrap().1) * 20.0;
        let width = natural("علم جميل", &style) + tatweels * length;
        let room = (width as f32, 200.0);
        let (lines, _) = boxed(
            "علم جميل\u{3}قلم",
            &style,
            ps,
            Orientation::Horizontal,
            room,
        );
        assert_eq!(lines.len(), 2, "{kashida_width:?}");
        (lines[0].kashida_count, lines[0].kashidas / length)
    }

    #[test]
    fn kashidas_get_as_long_as_their_width_lets_them() {
        use crate::KashidaWidth::*;
        for (width, room, count, length) in [
            (None, 9.0, 0, 0.0),
            (Short, 9.0, 2, 2.0),
            (Medium, 9.0, 2, 4.0),
            (Long, 9.0, 2, 6.0),
            (Stylistic, 9.0, 2, 6.0),
            // Less room: shorter kashidas, or fewer.
            (Short, 1.5, 1, 1.0),
            (Medium, 2.5, 2, 2.5),
            (Long, 4.0, 2, 4.0),
            (Stylistic, 4.0, 1, 3.0),
        ] {
            let (n, long) = kashidas(width, room);
            assert_eq!(n, count, "{width:?} {room}");
            assert!((long - length).abs() < 0.01, "{width:?} {room} {long}");
        }
    }

    /// `text` in Noto Sans Arabic with `digits` in `language`, in a left-to-right line: its
    /// characters from left to right, by their glyphs.
    fn read_across(text: &str, digits: crate::Digits, language: Language) -> String {
        let f = font("NotoSansArabic-Medium.ttf");
        let style = CharacterStyle {
            digits,
            language,
            ..CharacterStyle::new(&f, 20.0)
        };
        let lines = point_lines(&[Span::new(text, style)], &[], Orientation::Horizontal);
        let glyph = |c: char| {
            let style = CharacterStyle::new(&f, 20.0);
            point_lines(
                &[Span::new(c.to_string(), style)],
                &[],
                Orientation::Horizontal,
            )[0]
            .glyphs[0]
                .id
        };
        let known: Vec<(u32, char)> = "0123456789٠١٢٣٤٥٦٧٨٩۴۵۶%٪./٫-+"
            .chars()
            .map(|c| (glyph(c), c))
            .collect();
        let mut glyphs = lines[0].glyphs.clone();
        glyphs.sort_by(|a, b| a.x.total_cmp(&b.x));
        let char_of = |id| {
            known
                .iter()
                .find(|(k, _)| *k == id)
                .map_or(' ', |(_, c)| *c)
        };
        glyphs.iter().map(|g| char_of(g.id)).collect()
    }

    #[test]
    fn digits_are_drawn_by_language_or_as_set() {
        use crate::Digits::*;
        let read = |digits, language| read_across("1456", digits, language);
        assert_eq!(read(Default, Language::EnglishUsa), "1456");
        assert_eq!(read(Default, Language::Arabic), "١٤٥٦");
        assert_eq!(read(Default, Language::Farsi), "١۴۵۶");
        assert_eq!(read(Hindi, Language::EnglishUsa), "١٤٥٦");
        assert_eq!(read(Farsi, Language::Arabic), "١۴۵۶");
        assert_eq!(read(LeftToRightArabic, Language::Arabic), "1456");
        assert_eq!(read(RightToLeftArabic, Language::Arabic), "1456");
    }

    #[test]
    fn arabic_digits_change_the_signs_beside_them_and_their_order() {
        use crate::Digits::*;
        let read = |text, digits| read_across(text, digits, Language::Arabic);
        assert_eq!(read("50%", Default), "٪٥٠");
        assert_eq!(read("50%", RightToLeftArabic), "%50");
        assert_eq!(read("50%", LeftToRightArabic), "50%");
        assert_eq!(read("3.5", Default), "٣٫٥");
        // A slash parts two numbers.
        assert_eq!(read("12/05", Default), "٠٥/١٢");
        assert_eq!(read("12/05", LeftToRightArabic), "12/05");
    }

    #[test]
    fn diacritics_move_right_and_away_from_the_baseline() {
        // A hah with a fatha above it, then with a kasra below it.
        let glyphs = |text: &str, diacritics| {
            let style = CharacterStyle {
                diacritics,
                ..CharacterStyle::new(&font("NotoSansArabic-Medium.ttf"), 100.0)
            };
            let lines = point_lines(&[Span::new(text, style)], &[], Orientation::Horizontal);
            lines[0].glyphs.clone()
        };
        for (text, down) in [("ح\u{64E}", -20.0), ("ح\u{650}", 20.0)] {
            let (plain, moved) = (glyphs(text, (0, 0)), glyphs(text, (50, 200)));
            let by: Vec<(f64, f64)> = (plain.iter().zip(&moved))
                .map(|(a, b)| (b.x - a.x, b.y - a.y))
                .collect();
            assert_eq!(
                by.iter().filter(|&&by| by == (0.0, 0.0)).count(),
                1,
                "{by:?}"
            );
            let mark = by.iter().find(|&&by| by != (0.0, 0.0)).unwrap();
            assert!(
                (mark.0 - 5.0).abs() < 1e-3 && (mark.1 - down).abs() < 1e-3,
                "{by:?}"
            );
        }
    }

    #[test]
    fn a_warp_bends_the_text_box_with_its_underline() {
        let underlined = CharacterStyle {
            underline: true,
            ..CharacterStyle::new(&font("NotoSans-Regular.ttf"), 40.0)
        };
        let set = |bend: Option<f32>| {
            let mut t = Text::new("HHHHHHHHH", underlined.clone());
            t.warp = bend.map(|b| Warp::new(crate::WarpStyle::Arch, b));
            t.set((0.0, 100.0), &Dictionaries::default()).unwrap()
        };
        let (plain, up, down) = (set(None), set(Some(50.0)), set(Some(-50.0)));
        // The boxes written to the file are the unbent text's.
        assert_eq!((plain.text_box, plain.ink), (up.text_box, up.ink));
        // Both edges rise by (√2 - 1) / 2 of the width in the middle: so does the top of the ink,
        // while the ends of the underline stay.
        let rise = (plain.text_box[2] - plain.text_box[0]) * 0.2071;
        let moved = f64::from(plain.image.top - up.image.top);
        assert!((moved - rise).abs() < 4.0, "{moved} {rise}");
        let bottom = |s: &Set| s.image.top + s.image.height as i32;
        assert!((bottom(&up) - bottom(&plain)).abs() <= 2);
        assert!(f64::from(bottom(&down) - bottom(&plain)) > rise - 4.0);
    }

    #[test]
    fn a_warp_of_zero_draws_the_text_as_it_is() {
        let mut t = Text::new(
            "Hamburg",
            CharacterStyle::new(&font("NotoSans-Regular.ttf"), 40.0),
        );
        let draw = |t: &Text| t.set((10.3, 60.4), &Dictionaries::default()).unwrap().image;
        let plain = draw(&t);
        t.warp = Some(Warp::new(crate::WarpStyle::Flag, 0.0));
        assert_eq!(draw(&t), plain);
    }

    #[test]
    fn faux_bold_and_bends_past_100_percent_cant_be_warped() {
        let units = Units {
            unit: crate::Unit::Pixels,
            ppi: 72.0,
        };
        let warped = |faux_bold, bend| {
            let style = CharacterStyle {
                faux_bold,
                ..CharacterStyle::new(&font("NotoSans-Regular.ttf"), 40.0)
            };
            let mut t = Text::new("H", style);
            t.warp = Some(Warp::new(crate::WarpStyle::Arc, bend));
            t.in_pixels(units)
        };
        assert!(warped(false, 100.0).is_ok());
        assert!(warped(false, 101.0).is_err());
        assert!(warped(true, 50.0).is_err());
    }

    #[test]
    fn the_text_box_of_a_box_holds_the_first_em_box_and_the_trailing_spaces() {
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 40.0);
        let space = natural(" ", &style);
        let mut t = Text::new("one two three four", style.clone()).in_box(250.0, 200.0);
        t.paragraphs = vec![ParagraphStyle {
            alignment: crate::Alignment::JustifyLeft,
            ..Default::default()
        }];
        let set = t.set((0.0, 0.0), &Dictionaries::default()).unwrap();
        // The first baseline is the top of `d` below the box's top, the em box's above it.
        let m = style.font.metrics();
        let top = f64::from(m.d_height - m.em_box_top) * 40.0;
        assert!(
            top < 0.0 && near(set.text_box[1], top),
            "{:?}",
            set.text_box
        );
        assert!(
            (set.text_box[2] - (250.0 + space)).abs() < 0.02,
            "{:?}",
            set.text_box
        );
        assert!(near(set.text_box[3], 200.0));
    }

    #[test]
    fn a_japanese_lines_text_box_starts_at_its_ideographic_em_box() {
        // Noto Sans JP's is 0.88 em above the baseline, the bounding box's bottom lower.
        let t = Text::new(
            "あ",
            CharacterStyle::new(&font("NotoSansJP-Regular.ttf"), 100.0),
        );
        let set = t.set((0.0, 0.0), &Dictionaries::default()).unwrap();
        assert!(near(set.text_box[1], -88.0), "{:?}", set.text_box);
    }

    /// For each line of `text`, tabs and line breaks as typed, in Noto Sans at 20 px with paragraph
    /// style `ps`, where its parts between tabs start and end along it, as their glyphs' advances
    /// do, in reading order; in a box `width` pixels wide, or at a point.
    fn parts(text: &str, ps: &ParagraphStyle, width: Option<f32>) -> Vec<Vec<(f64, f64)>> {
        let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 20.0);
        let frame = match width {
            Some(width) => Frame::Box {
                width,
                height: 500.0,
                first_baseline: crate::FirstBaseline::default(),
            },
            None => Frame::Point,
        };
        // A span for each part: its glyphs are told by it.
        let mut spans = Vec::new();
        for part in text.split_inclusive('\t') {
            spans.push(Span::new(part, style.clone()));
        }
        let ps = ParagraphStyle {
            hyphenation: crate::Hyphenation {
                enabled: false,
                ..Default::default()
            },
            ..ps.clone()
        };
        let setting = set_lines(
            &spans,
            &[ps],
            Orientation::Horizontal,
            &frame,
            &Dictionaries::default(),
        );
        (setting.unwrap().lines.iter())
            .map(|line| {
                (0..spans.len())
                    .filter_map(|i| {
                        let glyphs = line.glyphs.iter().filter(|g| g.span == i);
                        glyphs
                            .map(|g| g.along)
                            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
                    })
                    .collect()
            })
            .collect()
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.02
    }

    #[test]
    fn a_tab_ends_at_the_next_stop_and_draws_nothing() {
        let left = ParagraphStyle::default();
        let lines = parts("a\tbbbb\t\tc", &left, None);
        assert!(close(lines[0][1].0, 36.0), "{lines:?}");
        assert!(close(lines[0][2].0, 144.0), "{lines:?}");
        assert_eq!(lines[0].len(), 3);
        // A box's stops are measured from its side, not from its indents.
        let indented = ParagraphStyle {
            start_indent: 10.0,
            first_line_indent: 5.0,
            ..left
        };
        let lines = parts("a\tb", &indented, Some(300.0));
        assert!(close(lines[0][0].0, 15.0) && close(lines[0][1].0, 36.0));
        // Text that ends on a stop goes on to the next one.
        let on_stop = ParagraphStyle {
            first_line_indent: 36.0,
            ..ParagraphStyle::default()
        };
        assert!(close(parts("\tb", &on_stop, Some(300.0))[0][0].0, 72.0));
    }

    #[test]
    fn only_what_follows_the_last_tab_is_aligned() {
        let aligned = |alignment| ParagraphStyle {
            alignment,
            ..Default::default()
        };
        let room = Some(300.0);
        for composer in [crate::Composer::SingleLine, crate::Composer::EveryLine] {
            let set = |alignment, text: &str| {
                let ps = ParagraphStyle {
                    composer,
                    ..aligned(alignment)
                };
                parts(text, &ps, room)
            };
            let lines = set(Alignment::Right, "a\tb\tc d");
            assert!(close(lines[0][0].0, 0.0) && close(lines[0][1].0, 36.0));
            assert!(close(lines[0][2].1, 300.0), "{lines:?}");
            let lines = set(Alignment::Center, "a\tb\tc d");
            assert!(close(lines[0][2].0 + lines[0][2].1, 72.0 + 300.0));
            // Justified, it fills the room left; what comes before it keeps its spaces.
            let natural = set(Alignment::Left, "a b\tc d");
            let lines = set(Alignment::JustifyAll, "a b\tc d");
            assert!(close(lines[0][0].1, natural[0][0].1), "{lines:?}");
            assert!(close(lines[0][1].0, 36.0) && close(lines[0][1].1, 300.0));
            // Ending with a tab, a line stays at its start.
            for alignment in [Alignment::Center, Alignment::JustifyAll] {
                let lines = set(alignment, "a b\t");
                assert!(close(lines[0][0].0, 0.0) && close(lines[0][0].1, natural[0][0].1));
            }
        }
        // At a point, the line is aligned whole.
        let lines = parts("a\tb", &aligned(Alignment::Right), None);
        assert!(close(lines[0][1].1, 0.0));
        let width = lines[0][1].1 - lines[0][1].0;
        assert!(close(lines[0][0].0, -36.0 - width));
    }

    #[test]
    fn a_line_ends_at_a_tab_whose_text_doesnt_fit_past_its_stop() {
        for composer in [crate::Composer::SingleLine, crate::Composer::EveryLine] {
            let ps = ParagraphStyle {
                composer,
                ..Default::default()
            };
            // "bbb" would fit after a space, but not from the stop at 36.
            let lines = parts("aa\t\t\tbbb c", &ps, Some(66.0));
            assert_eq!(lines.len(), 2, "{lines:?}");
            assert!(close(lines[0][0].0, 0.0) && close(lines[1][0].0, 0.0));
        }
    }

    #[test]
    fn right_to_left_paragraphs_have_their_stops_from_the_right() {
        let ps = ParagraphStyle {
            direction: crate::Direction::RightToLeft,
            alignment: Alignment::Left,
            ..Default::default()
        };
        let lines = parts("a\tb\tc", &ps, Some(300.0));
        assert!(close(lines[0][0].1, 300.0) && close(lines[0][1].1, 300.0 - 36.0));
        assert!(close(lines[0][2].0, 0.0), "{lines:?}");
    }

    #[test]
    fn a_line_with_a_tab_starts_where_its_path_does() {
        let path = crate::Path::polyline(&[(0.0, 0.0), (400.0, 0.0)], false).unwrap();
        let ink = |text: &str, alignment| {
            let style = CharacterStyle::new(&font("NotoSans-Regular.ttf"), 20.0);
            let text = Text::new(text, style)
                .on_path(path.clone())
                .paragraph(ParagraphStyle {
                    alignment,
                    ..Default::default()
                });
            text.set((0.0, 0.0), &Dictionaries::default()).unwrap().ink
        };
        let left = ink("a\tb", Alignment::Left);
        assert_eq!(ink("a\tb", Alignment::Center), left);
        assert_ne!(ink("a b", Alignment::Center), ink("a b", Alignment::Left));
    }

    #[test]
    fn a_columns_lines_follow_the_horizontal_scale() {
        let style = CharacterStyle {
            underline: true,
            strikethrough: true,
            standard_vertical_roman: false,
            horizontal_scale: 2.0,
            ..CharacterStyle::new(&font("NotoSans-Regular.ttf"), 40.0)
        };
        // Where each of the lines of the spans goes across the column.
        let across = |spans: &[Span]| -> Vec<Vec<(f64, f64)>> {
            let line = &point_lines(spans, &[], Orientation::Vertical)[0];
            (0..spans.len())
                .map(|i| {
                    (column_decorations(spans, i, line).iter())
                        .map(|p| p.bounds().unwrap())
                        .map(|[left, _, right, _]| (left, right))
                        .collect()
                })
                .collect()
        };
        let same = |a: (f64, f64), b: (f64, f64)| near(a.0, b.0) && near(a.1, b.1);
        // 0.05 em thick, twice as wide: the underline on the em box's edge, the strikethrough at
        // half the x-height of the turned letters, whose baseline is 0.357 em left of the center.
        let lines = &across(&[Span::new("HO", style.clone())])[0];
        assert!(same(lines[0], (38.0, 42.0)), "{lines:?}");
        let center = (0.536 / 2.0 - 0.357) * 80.0;
        assert!(same(lines[1], (center - 2.0, center + 2.0)), "{lines:?}");
        // Upright, the strikethrough is at the center.
        let upright = CharacterStyle {
            standard_vertical_roman: true,
            ..style.clone()
        };
        assert!(same(across(&[Span::new("HO", upright)])[0][1], (-2.0, 2.0)));
        // One underline for spans that follow each other, as thick as theirs on average...
        let narrow = CharacterStyle {
            horizontal_scale: 1.0,
            ..style.clone()
        };
        let spans = [
            Span::new("HO", narrow.clone()),
            Span::new("HO", style.clone()),
        ];
        for lines in across(&spans) {
            assert!(same(lines[0], (38.5, 41.5)), "{lines:?}");
        }
        // ...unless one is shifted, or not underlined.
        let shifted = CharacterStyle {
            baseline_shift: 10.0,
            ..style.clone()
        };
        let lines = across(&[Span::new("HO", narrow.clone()), Span::new("HO", shifted)]);
        assert!(same(lines[0][0], (19.0, 21.0)) && same(lines[1][0], (48.0, 52.0)));
        let plain = CharacterStyle {
            underline: false,
            strikethrough: false,
            ..style.clone()
        };
        let lines = across(&[Span::new("HO", narrow), Span::new("HO", plain)]);
        assert!(same(lines[0][0], (19.0, 21.0)) && lines[1].is_empty());
        // The text box holds the widened em boxes.
        let text = Text {
            orientation: Orientation::Vertical,
            ..Text::new("HO", style)
        };
        let set = text.set((0.0, 0.0), &Dictionaries::default()).unwrap();
        assert!(near(set.text_box[0], -40.0) && near(set.text_box[2], 40.0));
    }

    #[test]
    fn a_columns_superscripts_are_shifted_by_the_horizontal_scale() {
        let left = |position, horizontal_scale| {
            let style = CharacterStyle {
                position,
                horizontal_scale,
                standard_vertical_roman: false,
                ..CharacterStyle::new(&font("NotoSans-Regular.ttf"), 30.0)
            };
            point_lines(&[Span::new("2", style)], &[], Orientation::Vertical)[0].glyphs[0].x
        };
        for position in [crate::Position::Superscript, crate::Position::Subscript] {
            assert!(near(left(position, 2.0), 2.0 * left(position, 1.0)));
        }
    }

    #[test]
    fn faux_bold_doesnt_lengthen_upright_characters_in_a_column() {
        let width = |faux_bold, standard_vertical_roman| {
            let style = CharacterStyle {
                faux_bold,
                standard_vertical_roman,
                ..CharacterStyle::new(&font("NotoSans-Regular.ttf"), 40.0)
            };
            point_lines(&[Span::new("HO", style)], &[], Orientation::Vertical)[0].width
        };
        assert!(near(width(true, true), width(false, true)));
        assert!(near(
            width(true, false),
            width(false, false) + 2.0 * 0.027 * 40.0
        ));
    }

    #[test]
    fn a_strikethrough_leaves_no_hole_where_it_crosses_a_glyph() {
        // The outlines of a TrueType and of a CFF font, which run opposite ways round.
        for name in ["NotoSans-Regular.ttf", "CffSans-Subset.otf"] {
            for orientation in [Orientation::Horizontal, Orientation::Vertical] {
                let image = |strikethrough| {
                    let style = CharacterStyle {
                        strikethrough,
                        ..CharacterStyle::new(&font(name), 60.0)
                    };
                    let text = Text {
                        orientation,
                        ..Text::new("nH", style)
                    };
                    text.set((0.0, 0.0), &Dictionaries::default())
                        .unwrap()
                        .image
                };
                let (plain, struck) = (image(false), image(true));
                for y in plain.top..plain.top + plain.height as i32 {
                    for x in plain.left..plain.left + plain.width as i32 {
                        assert!(
                            alpha(&struck, x, y) >= alpha(&plain, x, y),
                            "{name} {x} {y}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn an_underline_runs_through_a_tab() {
        let style = CharacterStyle {
            underline: true,
            ..CharacterStyle::new(&font("NotoSans-Regular.ttf"), 20.0)
        };
        let text = Text::new("a\tb", style);
        let image = text
            .set((0.0, 0.0), &Dictionaries::default())
            .unwrap()
            .image;
        let covered = |x| (0..10).any(|y| alpha(&image, x, y) > 60);
        assert!((1..36).all(covered));
    }
}
