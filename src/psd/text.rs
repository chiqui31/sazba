//! Point type: a line of text set from a point, written as an editable type layer.
//!
//! A type layer is a raster layer of the rendered type plus a `TySh` block: the transform from
//! text space (pixels, the origin on the first baseline) to the canvas, a descriptor with the
//! text, its boxes and the EngineData that holds its style, then an empty warp. Photoshop shows
//! the pixels until the text is edited, then sets it again from the EngineData: the two describe
//! the same type.
//!
//! Photoshop reads the type from its EngineData, which holds its text, styles and frame, but not
//! a variable font's location: type in a variable font is written at the font's default location
//! only.

use skrifa::raw::TableProvider;

use super::descriptor::{Descriptor, Value as D};
use super::engine_data::{self as ed, Value as E, dict, real, reals};
use super::write::Out;
use crate::curves::Path;
use crate::layout::{
    FAUX_BOLD, FAUX_ITALIC_DEGREES, POSITION_SHIFT, POSITION_SIZE, SMALL_CAPS_SIZE, set_line,
};
use crate::render::{ink, outline, paint};
use crate::{Caps, CharStyle, Error, Image, OutlineKind, Position, Result, Span};

/// The font of EngineData's default style sheet, as Photoshop names it: the sheet is listed in
/// every file, though no run uses it.
const DEFAULT_FONT: &str = "MyriadPro-Regular";

/// A line of type set from a point (Photoshop's Point Type): spans of text, each in its own
/// style, one after the other on one baseline.
#[derive(Clone, Debug, PartialEq)]
pub struct PointType {
    /// The spans, in the order of the text: at least one. Their text is one line, without line
    /// breaks.
    pub spans: Vec<Span>,
    /// Where the line starts on the canvas: the origin of its baseline, in pixels.
    pub origin: (f32, f32),
}

impl PointType {
    /// `text` in `style`, from `origin`.
    pub fn new(text: impl Into<String>, style: CharStyle, origin: (f32, f32)) -> PointType {
        PointType {
            spans: vec![Span::new(text, style)],
            origin,
        }
    }

    /// The type with `text` in `style` added at the end of the line.
    pub fn then(mut self, text: impl Into<String>, style: CharStyle) -> PointType {
        self.spans.push(Span::new(text, style));
        self
    }

    /// The whole text: the spans' text, one after the other.
    pub fn text(&self) -> String {
        self.spans.iter().map(|s| s.text.as_str()).collect()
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

/// Sets `t`, the document's type layer number `index`. Fails when it has no span, its text has
/// a line break, a style is out of Photoshop's ranges (see [`CharStyle`]), the origin isn't
/// finite, or the text can't be shaped or drawn.
pub(super) fn typeset(t: &PointType, index: i32) -> Result<Typeset> {
    if t.spans.is_empty() {
        return Err(Error::Invalid("point type needs at least one span".into()));
    }
    for span in &t.spans {
        if let Some(c) = span.text.chars().find(|c| is_line_break(*c)) {
            return Err(Error::Invalid(format!(
                "point type is one line: the text has a line break ({c:?})"
            )));
        }
        span.style.check()?;
    }
    if !(t.origin.0.is_finite() && t.origin.1.is_finite()) {
        return Err(Error::Invalid(format!(
            "the origin must be finite, not {:?}",
            t.origin
        )));
    }
    let line = set_line(&t.spans)?;

    // The outlines in text space (pixels, the origin at the baseline's start, y down), by span.
    // Faux italic slants them, faux bold grows them by half its widening on every side.
    let mut by_span: Vec<Vec<Path>> = vec![Vec::new(); t.spans.len()];
    for g in &line.glyphs {
        let st = &t.spans[g.span].style;
        let scale = (f64::from(st.horizontal_scale), f64::from(st.vertical_scale));
        let slant = if st.faux_italic {
            FAUX_ITALIC_DEGREES.to_radians().tan()
        } else {
            0.0
        };
        let Some(path) = outline(&st.font, g.id, g.size as f32, (g.x, g.y), scale, slant)? else {
            continue;
        };
        let path = if st.faux_bold {
            path.embolden(f64::from(FAUX_BOLD) / 2.0 * g.size)
        } else {
            path
        };
        by_span[g.span].push(path);
    }
    // The ink is the glyphs': the box Photoshop writes leaves the lines out.
    let ink = ink(&by_span.concat());
    for (i, span) in t.spans.iter().enumerate() {
        if let Some((x0, x1)) = line.reach[i] {
            by_span[i].extend(decorations(&span.style, x0, x1));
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

    // The text box: the line with its spaces, from the highest em box top to the lowest
    // bounding box bottom, grown to hold the ink.
    let mut text_box = [0.0, line.top, line.width, line.bottom];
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

/// Whether `c` breaks a line: line feed, carriage return, the Unicode line and paragraph
/// separators, and the other breaks Unicode lists (vertical tab, form feed, next line).
fn is_line_break(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r' | '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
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
        .with("Txt ", D::Text(t.text()))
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

/// The layer's EngineData: its text, a paragraph run and style runs over it, Smooth
/// anti-aliasing, the point frame, and the resources (fonts and default sheets).
fn engine_data(t: &PointType) -> Result<E> {
    // The text ends with a paragraph's `\r`, as Photoshop's always does; runs count UTF-16 units.
    let text = format!("{}\r", t.text());
    let length = E::Int(text.encode_utf16().count() as i64);

    // The fonts, each listed once, then the default sheet's.
    let mut fonts: Vec<(String, i64, bool, i64)> = Vec::new();
    let mut font_of = Vec::new();
    for span in &t.spans {
        let font = span.style.font.font();
        let entry = (
            font.postscript_name().to_string(),
            script(font)?,
            font.kind() == OutlineKind::TrueType,
            // Synthesized styles: 1 italic, 2 bold, 3 both.
            i64::from(span.style.faux_italic) + 2 * i64::from(span.style.faux_bold),
        );
        let i = match fonts.iter().position(|f| *f == entry) {
            Some(i) => i,
            None => {
                fonts.push(entry);
                fonts.len() - 1
            }
        };
        font_of.push(i as i64);
    }
    let default_font = fonts.len() as i64;
    fonts.push((DEFAULT_FONT.into(), 0, false, 0));
    let font_set = fonts
        .iter()
        .map(|(name, script, truetype, synthetic)| {
            dict([
                ("Name", E::String(name.clone())),
                ("Script", E::Int(*script)),
                ("FontType", E::Int(i64::from(*truetype))),
                ("Synthetic", E::Int(*synthetic)),
            ])
        })
        .collect();

    let (runs, lengths): (Vec<E>, Vec<E>) = style_runs(t)
        .into_iter()
        .map(|(span, n)| {
            let style = character(font_of[span], &t.spans[span].style);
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
            E::Array(vec![dict([
                (
                    "ParagraphSheet",
                    dict([
                        ("DefaultStyleSheet", E::Int(0)),
                        ("Properties", paragraph()),
                    ]),
                ),
                ("Adjustments", adjustments()),
            ])]),
        ),
        ("RunLengthArray", E::Array(vec![length])),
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
                ("StyleSheetData", character(default_font, &normal)),
            ])]),
        ),
        (
            "ParagraphSheetSet",
            E::Array(vec![dict([
                ("Name", E::String("Normal RGB".into())),
                ("DefaultStyleSheet", E::Int(0)),
                ("Properties", paragraph()),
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

/// EngineData's style runs, one per span with text: its span and its length in UTF-16 units. The
/// final `\r` belongs to the last span with text.
fn style_runs(t: &PointType) -> Vec<(usize, usize)> {
    let mut runs: Vec<(usize, usize)> = t
        .spans
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.text.is_empty())
        .map(|(i, s)| (i, s.text.encode_utf16().count()))
        .collect();
    match runs.last_mut() {
        Some(last) => last.1 += 1,
        None => runs.push((0, 1)),
    }
    runs
}

/// A style sheet's character properties, every one written so that no reader depends on its
/// own defaults: `style`'s, with its font `font` (an index into `FontSet`). Kerning is the
/// font's (automatic).
fn character(font: i64, style: &CharStyle) -> E {
    let [r, g, b] = style.color.map(|c| f64::from(c) / 255.0);
    let paint = |values: [f64; 4]| dict([("Type", E::Int(1)), ("Values", reals(&values))]);
    dict([
        ("Font", E::Int(font)),
        ("FontSize", real(f64::from(style.size))),
        ("FauxBold", E::Bool(style.faux_bold)),
        ("FauxItalic", E::Bool(style.faux_italic)),
        ("AutoLeading", E::Bool(true)),
        ("Leading", real(0.0)),
        ("HorizontalScale", real(f64::from(style.horizontal_scale))),
        ("VerticalScale", real(f64::from(style.vertical_scale))),
        ("Tracking", E::Int(i64::from(style.tracking))),
        ("AutoKerning", E::Bool(true)),
        ("Kerning", E::Int(0)),
        ("BaselineShift", real(f64::from(style.baseline_shift))),
        (
            "FontCaps",
            E::Int(match style.caps {
                Caps::Normal => 0,
                Caps::SmallCaps => 1,
                Caps::AllCaps => 2,
            }),
        ),
        (
            "FontBaseline",
            E::Int(match style.position {
                Position::Normal => 0,
                Position::Superscript => 1,
                Position::Subscript => 2,
            }),
        ),
        ("Underline", E::Bool(style.underline)),
        ("Strikethrough", E::Bool(style.strikethrough)),
        ("Ligatures", E::Bool(style.ligatures)),
        ("DLigatures", E::Bool(false)),
        ("BaselineDirection", E::Int(2)),
        ("Tsume", real(0.0)),
        ("StyleRunAlignment", E::Int(2)),
        ("Language", E::Int(0)),
        ("NoBreak", E::Bool(false)),
        ("FillColor", paint([1.0, r, g, b])),
        ("StrokeColor", paint([1.0, 0.0, 0.0, 0.0])),
        // Photopea draws a run's text only when its fill is on.
        ("FillFlag", E::Bool(true)),
        ("StrokeFlag", E::Bool(false)),
        ("FillFirst", E::Bool(true)),
        ("YUnderline", E::Int(1)),
        ("OutlineWidth", real(1.0)),
        ("CharacterDirection", E::Int(0)),
        ("HindiNumbers", E::Bool(false)),
        ("Kashida", E::Int(1)),
        ("DiacriticPos", E::Int(2)),
    ])
}

/// A paragraph's properties: Photoshop's defaults, left-aligned. Every hyphenation and spacing
/// value is written: a reader takes a missing one as 0 (no word spacing to justify with).
fn paragraph() -> E {
    dict([
        ("Justification", E::Int(0)),
        ("FirstLineIndent", real(0.0)),
        ("StartIndent", real(0.0)),
        ("EndIndent", real(0.0)),
        ("SpaceBefore", real(0.0)),
        ("SpaceAfter", real(0.0)),
        ("AutoHyphenate", E::Bool(true)),
        ("HyphenatedWordSize", E::Int(6)),
        ("PreHyphen", E::Int(2)),
        ("PostHyphen", E::Int(2)),
        ("ConsecutiveHyphens", E::Int(8)),
        ("Zone", real(36.0)),
        ("WordSpacing", reals(&[0.8, 1.0, 1.33])),
        ("LetterSpacing", reals(&[0.0, 0.0, 0.0])),
        ("GlyphSpacing", reals(&[1.0, 1.0, 1.0])),
        ("AutoLeading", real(1.2)),
        ("LeadingType", E::Int(0)),
        ("Hanging", E::Bool(false)),
        ("Burasagari", E::Bool(false)),
        ("KinsokuOrder", E::Int(0)),
        ("EveryLineComposer", E::Bool(false)),
    ])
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
