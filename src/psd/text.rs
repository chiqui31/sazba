//! Point type: a line of text set from a point, written as an editable type layer.
//!
//! A type layer is a raster layer of the rendered type plus a `TySh` block: the transform from
//! text space (pixels, the origin on the first baseline) to the canvas, a descriptor with the
//! text, its boxes and the EngineData that holds its style, then an empty warp. Photoshop shows
//! the pixels until the text is edited, then sets it again from the EngineData: the two describe
//! the same type.
//!
//! The document's `Txt2` block, which modern Photoshop reads before EngineData, isn't written:
//! Photoshop reads the EngineData instead, which holds everything point type in one style needs
//! but a variable font's location.

use skrifa::raw::TableProvider;

use super::descriptor::{Descriptor, Value as D};
use super::engine_data::{self as ed, Value as E, dict, real, reals};
use super::write::Out;
use crate::render::{ink, place};
use crate::{Error, Image, Instance, OutlineKind, Result, render, shape};

/// Photoshop's range of type sizes, in points.
const SIZES: std::ops::RangeInclusive<f32> = 0.01..=1296.0;

/// The font of EngineData's default style sheet, as Photoshop names it: the sheet is listed in
/// every file, though no run uses it.
const DEFAULT_FONT: &str = "MyriadPro-Regular";

/// A line of type set from a point (Photoshop's Point Type), in one font, size and colour.
#[derive(Clone, Debug, PartialEq)]
pub struct PointType {
    /// The text: one line, without line breaks.
    pub text: String,
    /// The font, at its default location (a variable font's other locations need the `Txt2`
    /// block, not written yet).
    pub font: Instance,
    /// The size in points: pixels in the document's 72 pixels per inch. Photoshop's range, 0.01
    /// to 1296.
    pub size: f32,
    /// The colour, RGB.
    pub color: [u8; 3],
    /// Where the line starts on the canvas: the origin of its baseline, in pixels.
    pub origin: (f32, f32),
}

impl PointType {
    /// `text` in black, `size` points from `origin`.
    pub fn new(text: impl Into<String>, font: &Instance, size: f32, origin: (f32, f32)) -> Self {
        PointType {
            text: text.into(),
            font: font.clone(),
            size,
            color: [0, 0, 0],
            origin,
        }
    }
}

/// Point type set and drawn: its pixels on the canvas and its `TySh` block.
#[derive(Clone, Debug)]
pub(super) struct Typeset {
    pub(super) image: Image,
    pub(super) tysh: Vec<u8>,
}

/// Sets `t`, the document's type layer number `index`. Fails when the text has a line break,
/// the size is out of Photoshop's range, the origin isn't finite, the font isn't at its default
/// location, or the text can't be shaped or drawn.
pub(super) fn typeset(t: &PointType, index: i32) -> Result<Typeset> {
    if let Some(c) = t.text.chars().find(|c| is_line_break(*c)) {
        return Err(Error::Invalid(format!(
            "point type is one line: the text has a line break ({:?})",
            c
        )));
    }
    if !SIZES.contains(&t.size) {
        return Err(Error::Invalid(format!(
            "the type size must be 0.01 to 1296 points, not {}",
            t.size
        )));
    }
    if !(t.origin.0.is_finite() && t.origin.1.is_finite()) {
        return Err(Error::Invalid(format!(
            "the origin must be finite, not {:?}",
            t.origin
        )));
    }
    if !t.font.is_default() {
        return Err(Error::Invalid(
            "type in a variable font is only written at the font's default location for now".into(),
        ));
    }
    let glyphs = shape(&t.font, &t.text, &[] as &[(&str, u32)])?;
    let image = render(&t.font, &glyphs, t.size, t.origin)?.filled(t.color);

    // In text space: pixels, the origin at the baseline's start, y down.
    let size = f64::from(t.size);
    let ink = ink(&place(&t.font, &glyphs, t.size, (0.0, 0.0))?);
    let metrics = t.font.metrics();
    let advance: f64 = glyphs.iter().map(|g| f64::from(g.advance)).sum::<f64>() * size;
    // The text box: the line with its spaces, from the em box's top to the bounding box's
    // bottom, grown to hold the ink.
    let mut text_box = [
        0.0,
        -f64::from(metrics.em_box_top) * size,
        advance,
        f64::from(metrics.bbox_bottom) * size,
    ];
    if let Some(i) = ink {
        text_box = [
            text_box[0].min(i[0]),
            text_box[1].min(i[1]),
            text_box[2].max(i[2]),
            text_box[3].max(i[3]),
        ];
    }
    let tysh = tysh(t, index, text_box, ink.unwrap_or(text_box))?;
    Ok(Typeset { image, tysh })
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
        .with("Txt ", D::Text(t.text.clone()))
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

/// The layer's EngineData: its text and one paragraph and style run over it, Smooth
/// anti-aliasing, the point frame, and the resources (fonts and default sheets).
fn engine_data(t: &PointType) -> Result<E> {
    let font = t.font.font();
    // The text ends with a paragraph's `\r`, as Photoshop's always does; runs count UTF-16 units.
    let text = format!("{}\r", t.text);
    let length = E::Int(text.encode_utf16().count() as i64);
    let [r, g, b] = t.color.map(|c| f64::from(c) / 255.0);
    let style = character(0, f64::from(t.size), [1.0, r, g, b]);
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
        ("RunLengthArray", E::Array(vec![length.clone()])),
        ("IsJoinable", E::Int(1)),
    ]);
    let style_run = dict([
        (
            "RunArray",
            E::Array(vec![dict([(
                "StyleSheet",
                dict([("StyleSheetData", style)]),
            )])]),
        ),
        ("RunLengthArray", E::Array(vec![length])),
        ("IsJoinable", E::Int(2)),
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
    let font_entry = |name: &str, script: i64, truetype: bool| {
        dict([
            ("Name", E::String(name.into())),
            ("Script", E::Int(script)),
            ("FontType", E::Int(i64::from(truetype))),
            ("Synthetic", E::Int(0)),
        ])
    };
    let truetype = font.kind() == OutlineKind::TrueType;
    let resources = dict([
        (
            "FontSet",
            E::Array(vec![
                font_entry(font.postscript_name(), script(t.font.font())?, truetype),
                font_entry(DEFAULT_FONT, 0, false),
            ]),
        ),
        (
            "StyleSheetSet",
            E::Array(vec![dict([
                ("Name", E::String("Normal RGB".into())),
                ("StyleSheetData", character(1, 12.0, [1.0, 0.0, 0.0, 0.0])),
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
        ("SuperscriptSize", real(0.583)),
        ("SuperscriptPosition", real(0.333)),
        ("SubscriptSize", real(0.583)),
        ("SubscriptPosition", real(0.333)),
        ("SmallCapSize", real(0.7)),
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

/// A style sheet's character properties: Photoshop's defaults but the font (an index into
/// `FontSet`), the size in pixels and the fill colour (alpha, red, green, blue, 0 to 1). Every
/// property is written, so no reader depends on its own defaults.
fn character(font: i64, size: f64, argb: [f64; 4]) -> E {
    let paint = |values: [f64; 4]| dict([("Type", E::Int(1)), ("Values", reals(&values))]);
    dict([
        ("Font", E::Int(font)),
        ("FontSize", real(size)),
        ("FauxBold", E::Bool(false)),
        ("FauxItalic", E::Bool(false)),
        ("AutoLeading", E::Bool(true)),
        ("Leading", real(0.0)),
        ("HorizontalScale", real(1.0)),
        ("VerticalScale", real(1.0)),
        ("Tracking", E::Int(0)),
        ("AutoKerning", E::Bool(true)),
        ("Kerning", E::Int(0)),
        ("BaselineShift", real(0.0)),
        ("FontCaps", E::Int(0)),
        ("FontBaseline", E::Int(0)),
        ("Underline", E::Bool(false)),
        ("Strikethrough", E::Bool(false)),
        ("Ligatures", E::Bool(true)),
        ("DLigatures", E::Bool(false)),
        ("BaselineDirection", E::Int(2)),
        ("Tsume", real(0.0)),
        ("StyleRunAlignment", E::Int(2)),
        ("Language", E::Int(0)),
        ("NoBreak", E::Bool(false)),
        ("FillColor", paint(argb)),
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
