//! Point type: text set from a point, a line per return, written as an editable type layer.
//!
//! A type layer is a raster layer of the rendered type plus a `TySh` block: the transform from
//! text space (pixels, the origin on the first baseline) to the canvas, a descriptor with the
//! text, its boxes and the EngineData that holds its style, then an empty warp. Photoshop shows
//! the pixels until the text is edited, then sets it again from the EngineData: the two describe
//! the same type.
//!
//! The document's `Txt2` block holds every type layer's text, styles and frame again, in the text
//! engine's own form (`txt2.rs`). Type in a variable font is written at the font's default
//! location only.

use skrifa::raw::TableProvider;

use super::descriptor::{Descriptor, Value as D};
use super::engine_data::{self as ed, Value as E, dict, real, reals};
use super::props::{character, engine_dict, paragraph};
use super::write::Out;
use crate::curves::Path;
use crate::layout::{
    FAUX_BOLD, FAUX_ITALIC_DEGREES, POSITION_SHIFT, POSITION_SIZE, SMALL_CAPS_SIZE, set_lines,
};
use crate::layout::{ambiguous_return, paragraph_style, paragraphs, written};
use crate::render::{ink, outline, paint};
use crate::{CharStyle, Error, Image, Kerning, OutlineKind, ParagraphStyle, Result, Span};

/// The font of the default style sheets, as Photoshop names it: they are listed in every file,
/// though no run uses them.
const DEFAULT_FONT: &str = "MyriadPro-Regular";

/// The font Photoshop draws hidden characters in (spaces, tabs, paragraph ends) when it shows
/// them.
const HIDDEN_FONT: &str = "AdobeInvisFont";

/// Type set from a point (Photoshop's Point Type): spans of text, each in its own style, one
/// after the other on a baseline, starting a new line at every return (see [`hard_return`] and
/// [`soft_return`]).
///
/// [`hard_return`]: crate::hard_return
/// [`soft_return`]: crate::soft_return
#[derive(Clone, Debug, PartialEq)]
pub struct PointType {
    /// The spans, in the order of the text: at least one.
    pub spans: Vec<Span>,
    /// The paragraphs' styles, in the order of the text: paragraph `i` takes style `i`, and the
    /// paragraphs past the last style take it. Empty, every paragraph takes the default style.
    /// There can't be more styles than paragraphs.
    pub paragraphs: Vec<ParagraphStyle>,
    /// Where the first line starts on the canvas: the origin of its baseline, in pixels.
    pub origin: (f32, f32),
}

impl PointType {
    /// `text` in `style`, from `origin`.
    pub fn new(text: impl Into<String>, style: CharStyle, origin: (f32, f32)) -> PointType {
        PointType {
            spans: vec![Span::new(text, style)],
            paragraphs: Vec::new(),
            origin,
        }
    }

    /// The type with `text` in `style` added at the end.
    pub fn then(mut self, text: impl Into<String>, style: CharStyle) -> PointType {
        self.spans.push(Span::new(text, style));
        self
    }

    /// The type with its paragraphs in `styles` (see [`PointType::paragraphs`]).
    pub fn with_paragraphs(mut self, styles: Vec<ParagraphStyle>) -> PointType {
        self.paragraphs = styles;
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
    pub fn ambiguous_returns(&self) -> Vec<(usize, char)> {
        self.text()
            .char_indices()
            .filter(|&(_, c)| ambiguous_return(c))
            .collect()
    }
}

/// Point type set and drawn: its pixels on the canvas and its `TySh` block.
#[derive(Clone, Debug)]
pub(super) struct Typeset {
    pub(super) image: Image,
    pub(super) tysh: Vec<u8>,
    /// Whether a span has faux bold or italic in a variable font.
    pub(super) faux_in_variable_font: bool,
}

/// Sets `t`, the document's type layer number `index`. Fails when it has no span or more
/// paragraph styles than paragraphs, a style is out of Photoshop's ranges (see [`CharStyle`] and
/// [`ParagraphStyle`]), the origin isn't finite, or the text can't be shaped or drawn.
pub(super) fn typeset(t: &PointType, index: i32) -> Result<Typeset> {
    if t.spans.is_empty() {
        return Err(Error::Invalid("point type needs at least one span".into()));
    }
    for span in &t.spans {
        span.style.check()?;
    }
    let count = paragraphs(&t.spans);
    if t.paragraphs.len() > count {
        return Err(Error::Invalid(format!(
            "{} paragraph styles for {count} paragraphs",
            t.paragraphs.len()
        )));
    }
    for style in &t.paragraphs {
        style.check()?;
    }
    if !(t.origin.0.is_finite() && t.origin.1.is_finite()) {
        return Err(Error::Invalid(format!(
            "the origin must be finite, not {:?}",
            t.origin
        )));
    }
    let lines = set_lines(&t.spans, &t.paragraphs)?;

    // The outlines in text space (pixels, the origin at the first baseline's start, y down), by
    // span. Faux italic slants them, faux bold grows them by half its widening on every side.
    let mut by_span: Vec<Vec<Path>> = vec![Vec::new(); t.spans.len()];
    for line in &lines {
        for g in &line.glyphs {
            let st = &t.spans[g.span].style;
            let scale = (g.x_scale, f64::from(st.vertical_scale));
            let slant = if st.faux_italic {
                FAUX_ITALIC_DEGREES.to_radians().tan()
            } else {
                0.0
            };
            let at = (g.x, line.baseline + g.y);
            let Some(path) = outline(&st.font, g.id, g.size as f32, at, scale, slant)? else {
                continue;
            };
            let path = if st.faux_bold {
                path.embolden(f64::from(FAUX_BOLD) / 2.0 * g.size)
            } else {
                path
            };
            by_span[g.span].push(path);
        }
    }
    // The ink is the glyphs': the box Photoshop writes leaves the lines out.
    let ink = ink(&by_span.concat());
    for line in &lines {
        for (i, span) in t.spans.iter().enumerate() {
            if let Some((x0, x1)) = line.reach[i] {
                let drawn = decorations(&span.style, x0, x1);
                by_span[i].extend(drawn.iter().map(|p| p.map(|(x, y)| (x, y + line.baseline))));
            }
        }
    }
    // On the canvas, painted span after span in their colors.
    let (ox, oy) = (f64::from(t.origin.0), f64::from(t.origin.1));
    let groups: Vec<([u8; 3], Vec<Path>)> = t
        .spans
        .iter()
        .zip(&by_span)
        .map(|(span, paths)| {
            let moved = paths
                .iter()
                .map(|p| p.map(|(x, y)| (x + ox, y + oy)))
                .collect();
            (span.style.color, moved)
        })
        .collect();
    let image = paint(&groups)?;

    // The text box: across every line with its spaces, from the first line's highest em box top
    // to the last line's lowest bounding box bottom, grown to hold the ink.
    let left = lines.iter().map(|l| l.left).fold(f64::INFINITY, f64::min);
    let right = lines
        .iter()
        .map(|l| l.left + l.width)
        .fold(f64::NEG_INFINITY, f64::max);
    let (top, bottom) = match (lines.first(), lines.last()) {
        (Some(first), Some(last)) => (first.top, last.baseline + last.bottom),
        _ => (0.0, 0.0),
    };
    let mut text_box = [left, top, right, bottom];
    if let Some(i) = ink {
        text_box = [
            text_box[0].min(i[0]),
            text_box[1].min(i[1]),
            text_box[2].max(i[2]),
            text_box[3].max(i[3]),
        ];
    }
    let tysh = tysh(t, index, text_box, ink.unwrap_or(text_box))?;
    Ok(Typeset {
        image,
        tysh,
        faux_in_variable_font: t.spans.iter().any(|s| s.style.faux_in_variable_font()),
    })
}

/// A span's underline and strikethrough, as rectangles in text space from `x0` to `x1` along the
/// line, as thick as the font's underline:
///
/// * the underline centered halfway between the font's underline position and its bounding box's
///   bottom (none when the position is below that bottom), at the span's size and baseline
///   shift: a superscript or subscript keeps the line's underline, as Photoshop draws it;
/// * the strikethrough at half the x-height, through the glyphs as drawn: a superscript's
///   through the superscript.
fn decorations(style: &CharStyle, x0: f64, x1: f64) -> Vec<Path> {
    let m = style.font.metrics();
    let mut lines = Vec::new();
    let line = |size: f64, y: f64| {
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
        let (size, shift) = style.placed_size();
        let (size, shift) = (f64::from(size), f64::from(shift));
        let height = f64::from(m.strikethrough_center()) * size * f64::from(style.vertical_scale);
        lines.push(line(size, -height - shift));
    }
    lines
}

/// The `TySh` block: version 1, the transform (a move to the origin), the text descriptor, the
/// warp descriptor (none), and the warped box (zeros: no warp).
fn tysh(t: &PointType, index: i32, text_box: [f64; 4], ink: [f64; 4]) -> Result<Vec<u8>> {
    let rect = |class: &'static str, [l, top, r, b]: [f64; 4]| {
        D::Descriptor(
            Descriptor::new(class)
                .with("Left", D::UnitFloat(*b"#Pnt", l))
                .with("Top ", D::UnitFloat(*b"#Pnt", top))
                .with("Rght", D::UnitFloat(*b"#Pnt", r))
                .with("Btom", D::UnitFloat(*b"#Pnt", b)),
        )
    };
    let text = Descriptor::new("TxLr")
        .with(
            "Txt ",
            D::Text(written(&t.spans).iter().map(|w| w.c).collect()),
        )
        .with("textGridding", D::Enumerated("textGridding", "None"))
        .with("Ornt", D::Enumerated("Ornt", "Hrzn"))
        .with("AntA", D::Enumerated("Annt", "AnSm"))
        .with("bounds", rect("bounds", text_box))
        .with("boundingBox", rect("boundingBox", ink))
        .with("TextIndex", D::Integer(index))
        .with("EngineData", D::RawData(ed::write(&engine_data(t)?)));
    let warp = Descriptor::new("warp")
        .with("warpStyle", D::Enumerated("warpStyle", "warpNone"))
        .with("warpValue", D::Double(0.0))
        .with("warpPerspective", D::Double(0.0))
        .with("warpPerspectiveOther", D::Double(0.0))
        .with("warpRotate", D::Enumerated("Ornt", "Hrzn"));
    let mut out = Out::default();
    out.u16(1);
    let (x, y) = (f64::from(t.origin.0), f64::from(t.origin.1));
    for v in [1.0, 0.0, 0.0, 1.0, x, y] {
        out.f64(v);
    }
    out.u16(50);
    text.write_versioned(&mut out, false);
    out.u16(1);
    warp.write_versioned(&mut out, true);
    for _ in 0..4 {
        out.f32(0.0);
    }
    Ok(out.into_inner())
}

/// The layer's EngineData: its text, the paragraph and style runs over it, Smooth
/// anti-aliasing, the point frame, and the resources (fonts and default sheets).
fn engine_data(t: &PointType) -> Result<E> {
    // Runs count UTF-16 units.
    let text = written_text(t);

    // The fonts, each listed once, then the default sheet's.
    let mut fonts = FontList::default();
    let font_of = t
        .spans
        .iter()
        .map(|span| fonts.index(&span.style))
        .collect::<Result<Vec<_>>>()?;
    let default_font = fonts.default_font();
    let font_set = fonts
        .entries
        .iter()
        .map(|f| {
            dict([
                ("Name", E::String(f.name.clone())),
                ("Script", E::Int(f.script)),
                ("FontType", E::Int(i64::from(f.truetype))),
                ("Synthetic", E::Int(f.synthetic)),
            ])
        })
        .collect();

    let (runs, lengths): (Vec<E>, Vec<E>) = engine_style_runs(t)
        .into_iter()
        .map(|(span, kerned, n)| {
            let style = engine_dict(character(font_of[span], &t.spans[span].style, kerned));
            let sheet = dict([("StyleSheet", dict([("StyleSheetData", style)]))]);
            (sheet, E::Int(n as i64))
        })
        .unzip();
    let style_run = dict([
        ("RunArray", E::Array(runs)),
        ("RunLengthArray", E::Array(lengths)),
        ("IsJoinable", E::Int(2)),
    ]);
    let adjustments = || {
        dict([
            ("Axis", reals(&[1.0, 0.0, 1.0])),
            ("XY", reals(&[0.0, 0.0])),
        ])
    };
    // A paragraph run per line, as Photoshop writes them.
    let paragraphs = paragraph_runs(&text);
    let properties = |p: usize| engine_dict(paragraph(&paragraph_style(&t.paragraphs, p)));
    let paragraph_run = dict([
        (
            "DefaultRunData",
            dict([
                (
                    "ParagraphSheet",
                    dict([("DefaultStyleSheet", E::Int(0)), ("Properties", dict([]))]),
                ),
                ("Adjustments", adjustments()),
            ]),
        ),
        (
            "RunArray",
            E::Array(
                paragraphs
                    .iter()
                    .map(|&(p, _)| {
                        dict([
                            (
                                "ParagraphSheet",
                                dict([
                                    ("DefaultStyleSheet", E::Int(0)),
                                    ("Properties", properties(p)),
                                ]),
                            ),
                            ("Adjustments", adjustments()),
                        ])
                    })
                    .collect(),
            ),
        ),
        (
            "RunLengthArray",
            E::Array(paragraphs.iter().map(|&(_, n)| E::Int(n as i64)).collect()),
        ),
        ("IsJoinable", E::Int(1)),
    ]);
    let frame = dict([
        ("ShapeType", E::Int(0)),
        ("Procession", E::Int(0)),
        (
            "Lines",
            dict([
                ("WritingDirection", E::Int(0)),
                ("Children", E::Array(vec![])),
            ]),
        ),
        (
            "Cookie",
            dict([(
                "Photoshop",
                dict([
                    ("ShapeType", E::Int(0)),
                    ("PointBase", reals(&[0.0, 0.0])),
                    (
                        "Base",
                        dict([
                            ("ShapeType", E::Int(0)),
                            ("TransformPoint0", reals(&[1.0, 0.0])),
                            ("TransformPoint1", reals(&[0.0, 1.0])),
                            ("TransformPoint2", reals(&[0.0, 0.0])),
                        ]),
                    ),
                ]),
            )]),
        ),
    ]);
    let normal = CharStyle {
        color: [0, 0, 0],
        ..CharStyle::new(&t.spans[0].style.font, 12.0)
    };
    let resources = dict([
        ("FontSet", E::Array(font_set)),
        (
            "StyleSheetSet",
            E::Array(vec![dict([
                ("Name", E::String("Normal RGB".into())),
                (
                    "StyleSheetData",
                    engine_dict(character(default_font, &normal, None)),
                ),
            ])]),
        ),
        (
            "ParagraphSheetSet",
            E::Array(vec![dict([
                ("Name", E::String("Normal RGB".into())),
                ("DefaultStyleSheet", E::Int(0)),
                (
                    "Properties",
                    engine_dict(paragraph(&ParagraphStyle::default())),
                ),
            ])]),
        ),
        ("TheNormalStyleSheet", E::Int(0)),
        ("TheNormalParagraphSheet", E::Int(0)),
        // Photoshop's own values: it takes a missing one as 0, and would draw synthetic small
        // caps, superscripts and subscripts at size 0.
        ("SuperscriptSize", real(f64::from(POSITION_SIZE))),
        ("SuperscriptPosition", real(f64::from(POSITION_SHIFT))),
        ("SubscriptSize", real(f64::from(POSITION_SIZE))),
        ("SubscriptPosition", real(f64::from(POSITION_SHIFT))),
        ("SmallCapSize", real(f64::from(SMALL_CAPS_SIZE))),
    ]);
    Ok(dict([
        (
            "EngineDict",
            dict([
                ("Editor", dict([("Text", E::String(text))])),
                ("ParagraphRun", paragraph_run),
                ("StyleRun", style_run),
                // 3: Smooth.
                ("AntiAlias", E::Int(3)),
                ("UseFractionalGlyphWidths", E::Bool(true)),
                (
                    "Rendered",
                    dict([
                        ("Version", E::Int(1)),
                        (
                            "Shapes",
                            dict([
                                ("WritingDirection", E::Int(0)),
                                ("Children", E::Array(vec![frame])),
                            ]),
                        ),
                    ]),
                ),
            ]),
        ),
        ("ResourceDict", resources.clone()),
        ("DocumentResources", resources),
    ]))
}

/// The text as a PSD writes it: returns as Photoshop's two (`\r` and U+0003), ended by the `\r`
/// Photoshop always ends with.
pub(super) fn written_text(t: &PointType) -> String {
    let mut text: String = written(&t.spans).iter().map(|w| w.c).collect();
    text.push('\r');
    text
}

/// The style runs of the written text, one per span with text: its span and its length in UTF-16
/// units. The final `\r` belongs to the last span with text.
pub(super) fn style_runs(t: &PointType) -> Vec<(usize, usize)> {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for w in written(&t.spans) {
        match runs.last_mut() {
            Some(last) if last.0 == w.span => last.1 += w.c.len_utf16(),
            _ => runs.push((w.span, w.c.len_utf16())),
        }
    }
    match runs.last_mut() {
        Some(last) => last.1 += 1,
        None => runs.push((0, 1)),
    }
    runs
}

/// The paragraph runs of `text`, the written text: each one's paragraph, counted from 0, and its
/// length in UTF-16 units. A run ends after each return, hard or soft, as Photoshop writes them.
pub(super) fn paragraph_runs(text: &str) -> Vec<(usize, usize)> {
    let mut runs = vec![(0, 0)];
    for c in text.chars() {
        let Some(last) = runs.last_mut() else {
            continue;
        };
        last.1 += c.len_utf16();
        let paragraph = last.0 + usize::from(c == '\r');
        if matches!(c, '\r' | '\u{3}') {
            runs.push((paragraph, 0));
        }
    }
    runs.retain(|&(_, n)| n > 0);
    runs
}

/// For each character of the written text but the final `\r`, the manual kerning of the pair it
/// starts, in 1/1000 em: `None` when the pair is kerned automatically, or when there is no pair
/// (the character is a return, or the last before one).
pub(super) fn manual_kerns(t: &PointType) -> Vec<Option<i64>> {
    let w = written(&t.spans);
    let breaks = |c: char| matches!(c, '\r' | '\u{3}');
    w.iter()
        .enumerate()
        .map(|(j, c)| {
            let next = w.get(j + 1)?;
            if breaks(c.c) || breaks(next.c) {
                return None;
            }
            match t.spans.get(c.span)?.style.kerning {
                Kerning::Manual(k) => Some(i64::from(k)),
                Kerning::Metrics | Kerning::Optical => None,
            }
        })
        .collect()
}

/// The EngineData style runs of the written text: each one's span, the manual kerning of the pair
/// its first character ends (see [`manual_kerns`]), and its length in UTF-16 units.
///
/// EngineData keeps a manual kern on the pair's second character, and a run's kern applies to
/// its first character only. So a character ending a pair with a kern other than 0 starts a run,
/// as does a character whose pair is kerned differently from the previous character's.
fn engine_style_runs(t: &PointType) -> Vec<(usize, Option<i64>, usize)> {
    let kerns = manual_kerns(t);
    let mut chars: Vec<(usize, char)> = written(&t.spans).iter().map(|w| (w.span, w.c)).collect();
    // The final `\r` belongs to the last span with text.
    chars.push((chars.last().map_or(0, |&(span, _)| span), '\r'));
    let mut runs: Vec<(usize, Option<i64>, usize)> = Vec::new();
    for (j, (span, c)) in chars.into_iter().enumerate() {
        let kerned = j
            .checked_sub(1)
            .and_then(|i| kerns.get(i).copied().flatten());
        match runs.last_mut() {
            Some(run) if run.0 == span && run.1 == kerned && kerned.is_none_or(|k| k == 0) => {
                run.2 += c.len_utf16();
            }
            _ => runs.push((span, kerned, c.len_utf16())),
        }
    }
    runs
}

/// A font as the font lists of a PSD name it: the PostScript name, the script (1 Japanese, 4
/// Korean, 0 otherwise), TrueType outlines or not, the synthesized styles (1 italic, 2 bold, 3
/// both) and the version string (`Txt2` only). A font in two synthesized styles is listed twice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FontEntry {
    pub(super) name: String,
    pub(super) script: i64,
    pub(super) truetype: bool,
    pub(super) synthetic: i64,
    pub(super) version: Option<String>,
}

/// A font list: each font once, in the order first met.
#[derive(Clone, Debug, Default)]
pub(super) struct FontList {
    pub(super) entries: Vec<FontEntry>,
}

impl FontList {
    /// The index of `style`'s font in the list, added when it isn't there.
    pub(super) fn index(&mut self, style: &CharStyle) -> Result<i64> {
        let font = style.font.font();
        let entry = FontEntry {
            name: font.postscript_name().to_string(),
            script: script(font)?,
            truetype: font.kind() == OutlineKind::TrueType,
            synthetic: i64::from(style.faux_italic) + 2 * i64::from(style.faux_bold),
            version: font.version(),
        };
        Ok(self.add(entry))
    }

    /// The index of the default style sheet's font, added when it isn't there.
    pub(super) fn default_font(&mut self) -> i64 {
        self.named(DEFAULT_FONT)
    }

    /// The index of the font hidden characters are drawn in, added when it isn't there.
    pub(super) fn hidden_font(&mut self) -> i64 {
        self.named(HIDDEN_FONT)
    }

    /// The index of a font Photoshop has, by name, added when it isn't there.
    fn named(&mut self, name: &str) -> i64 {
        self.add(FontEntry {
            name: name.into(),
            script: 0,
            truetype: false,
            synthetic: 0,
            version: None,
        })
    }

    fn add(&mut self, entry: FontEntry) -> i64 {
        let i = match self.entries.iter().position(|f| *f == entry) {
            Some(i) => i,
            None => {
                self.entries.push(entry);
                self.entries.len() - 1
            }
        };
        i as i64
    }
}

/// The font's script as Photoshop records it in `FontSet`: 1 Japanese, 4 Korean, 0 otherwise
/// (Chinese included), from the code pages OS/2 says the font covers.
fn script(font: &crate::Font) -> Result<i64> {
    let face = font.face()?;
    let pages = face
        .os2()
        .ok()
        .and_then(|os2| os2.ul_code_page_range_1())
        .unwrap_or(0);
    let bit = |n: u32| pages >> n & 1 == 1;
    Ok(if bit(19) || bit(21) {
        4
    } else if bit(17) {
        1
    } else {
        0
    })
}
