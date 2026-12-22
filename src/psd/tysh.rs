//! A type layer's `TySh` block: the transform from text space (pixels, the origin on the first
//! baseline) to the canvas, a descriptor with the text, its boxes and the EngineData that holds
//! its style, then its warp. Photoshop shows the layer's pixels until the text is edited,
//! then sets it again from the EngineData: the two describe the same type. EngineData names a
//! variable font's instance by its PostScript name only; `Txt2` holds its location too.

use super::descriptor::{Descriptor, Value as D};
use super::engine_data::{self as ed, Value as E, dict, real, reals};
use super::fonts::FontList;
use super::props::{character, engine_dict, paragraph};
use super::runs::{manual_kerns, paragraph_runs, written_text};
use super::write::Out;
use crate::layout::{
    POSITION_SHIFT, POSITION_SIZE, SMALL_CAPS_SIZE, paragraph_style, vertical, written,
};
use crate::text::{Set, Text};
use crate::{
    AntiAlias, CharacterStyle, Frame, Orientation, ParagraphStyle, Result, Warp, WarpStyle,
};

/// The `TySh` block: version 1, the transform (the text's, then a move to where it is placed),
/// the text descriptor, the warp descriptor, and the text box the warp bends (zeros without a
/// warp).
pub(super) fn tysh(t: &Text, origin: (f64, f64), index: i32, set: &Set) -> Result<Vec<u8>> {
    let vertical = t.orientation == Orientation::Vertical;
    let (text_box, ink) = (set.text_box, set.ink);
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
        .with(
            "Ornt",
            D::Enumerated("Ornt", if vertical { "Vrtc" } else { "Hrzn" }),
        )
        .with("AntA", D::Enumerated("Annt", anti_alias(t.anti_alias).0))
        .with("bounds", rect("bounds", text_box))
        .with("boundingBox", rect("boundingBox", ink))
        .with("TextIndex", D::Integer(index))
        .with("EngineData", D::RawData(ed::write(&engine_data(t)?)));
    let warp = warp_descriptor(t.warp.as_ref());
    let mut out = Out::default();
    out.u16(1);
    let (x, y) = origin;
    let [xx, xy, yx, yy] = t.transform;
    for v in [xx, xy, yx, yy, x, y] {
        out.f64(v);
    }
    out.u16(50);
    text.write_versioned(&mut out, false);
    out.u16(1);
    warp.write_versioned(&mut out, true);
    for v in if t.warp.is_some() { text_box } else { [0.0; 4] } {
        out.f32(v as f32);
    }
    Ok(out.into_inner())
}

/// The warp's descriptor: its style, percentages and orientation; `None` for no warp.
fn warp_descriptor(warp: Option<&Warp>) -> Descriptor {
    let style = warp.map_or("warpNone", |w| match w.style {
        WarpStyle::Arc => "warpArc",
        WarpStyle::ArcLower => "warpArcLower",
        WarpStyle::ArcUpper => "warpArcUpper",
        WarpStyle::Arch => "warpArch",
        WarpStyle::Bulge => "warpBulge",
        WarpStyle::ShellLower => "warpShellLower",
        WarpStyle::ShellUpper => "warpShellUpper",
        WarpStyle::Flag => "warpFlag",
        WarpStyle::Wave => "warpWave",
        WarpStyle::Fish => "warpFish",
        WarpStyle::Rise => "warpRise",
        WarpStyle::Fisheye => "warpFisheye",
        WarpStyle::Inflate => "warpInflate",
        WarpStyle::Squeeze => "warpSqueeze",
        WarpStyle::Twist => "warpTwist",
    });
    let percent = |of: fn(&Warp) -> f32| D::Double(warp.map_or(0.0, |w| f64::from(of(w))));
    let orientation = match warp.map(|w| w.orientation) {
        Some(Orientation::Vertical) => "Vrtc",
        _ => "Hrzn",
    };
    Descriptor::new("warp")
        .with("warpStyle", D::Enumerated("warpStyle", style))
        .with("warpValue", percent(|w| w.bend))
        .with("warpPerspective", percent(|w| w.horizontal_distortion))
        .with("warpPerspectiveOther", percent(|w| w.vertical_distortion))
        .with("warpRotate", D::Enumerated("Ornt", orientation))
}

/// An anti-aliasing setting as a PSD stores it: its value in `TySh`'s `AntA` and its number in
/// EngineData's `AntiAlias`.
fn anti_alias(a: AntiAlias) -> (&'static str, i64) {
    match a {
        AntiAlias::None => ("Anno", 0),
        AntiAlias::Crisp => ("AnCr", 1),
        AntiAlias::Strong => ("AnSt", 2),
        AntiAlias::Smooth => ("AnSm", 3),
        AntiAlias::Sharp => ("antiAliasSharp", 4),
    }
}

/// The layer's EngineData: its text, the paragraph and style runs over it, its anti-aliasing,
/// the frame (shape type 0 with its point, or 1 with its box), and the resources (fonts and
/// default sheets).
fn engine_data(t: &Text) -> Result<E> {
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
        .map(|(run, n)| {
            let (span, kerned) = (run.span, run.kerned);
            let mut style = t.spans[span].style.clone();
            if run.swapped {
                std::mem::swap(&mut style.horizontal_scale, &mut style.vertical_scale);
            }
            let style = engine_dict(character(
                font_of[span],
                &style,
                kerned,
                t.orientation == Orientation::Vertical,
            ));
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
    // Vertical type: writing direction 2, and procession 1, without which Photoshop sets the
    // type horizontally.
    let vertical = t.orientation == Orientation::Vertical;
    let direction = E::Int(if vertical { 2 } else { 0 });
    // A path's is a box over its points, control points included, as Photoshop writes it.
    let bounds = match &t.frame {
        Frame::Path { path, .. } => {
            let (left, top) = path.corner();
            let edges = (path.curves().iter().flatten()).fold(
                [
                    f32::INFINITY,
                    f32::INFINITY,
                    f32::NEG_INFINITY,
                    f32::NEG_INFINITY,
                ],
                |[l, t, r, b], &(x, y)| [l.min(x), t.min(y), r.max(x), b.max(y)],
            );
            let [l, t, r, b] = edges;
            Some([l - left, t - top, r - left, b - top].map(f64::from))
        }
        frame => frame
            .size()
            .map(|(width, height)| [0.0, 0.0, width, height]),
    };
    let (shape, place) = match bounds {
        None => (0, ("PointBase", reals(&[0.0, 0.0]))),
        Some(bounds) => (1, ("BoxBounds", reals(&bounds))),
    };
    let frame = dict([
        ("ShapeType", E::Int(shape)),
        ("Procession", E::Int(i64::from(vertical))),
        (
            "Lines",
            dict([
                ("WritingDirection", direction.clone()),
                ("Children", E::Array(vec![])),
            ]),
        ),
        (
            "Cookie",
            dict([(
                "Photoshop",
                dict([
                    ("ShapeType", E::Int(shape)),
                    place,
                    (
                        "Base",
                        dict([
                            ("ShapeType", E::Int(shape)),
                            ("TransformPoint0", reals(&[1.0, 0.0])),
                            ("TransformPoint1", reals(&[0.0, 1.0])),
                            ("TransformPoint2", reals(&[0.0, 0.0])),
                        ]),
                    ),
                ]),
            )]),
        ),
    ]);
    let normal = CharacterStyle {
        color: [0, 0, 0],
        ..CharacterStyle::new(&t.spans[0].style.font, 12.0)
    };
    let resources = dict([
        ("FontSet", E::Array(font_set)),
        (
            "StyleSheetSet",
            E::Array(vec![dict([
                ("Name", E::String("Normal RGB".into())),
                (
                    "StyleSheetData",
                    engine_dict(character(default_font, &normal, None, false)),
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
                ("AntiAlias", E::Int(anti_alias(t.anti_alias).1)),
                ("UseFractionalGlyphWidths", E::Bool(true)),
                (
                    "Rendered",
                    dict([
                        ("Version", E::Int(1)),
                        (
                            "Shapes",
                            dict([
                                ("WritingDirection", direction),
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

/// An EngineData style run: its span, the manual kerning of the pair its first character ends (see
/// [`manual_kerns`]), and whether its scales are written swapped.
#[derive(Clone, Copy, Debug, PartialEq)]
struct EngineRun {
    span: usize,
    kerned: Option<i64>,
    swapped: bool,
}

/// The EngineData style runs of the written text, each with its length in UTF-16 units.
///
/// EngineData gives an upright character in a column its scales swapped: the horizontal one runs
/// down the column. `Txt2` gives them as they are set.
///
/// EngineData keeps a manual kern on the pair's second character, and a run's kern applies to
/// its first character only. So a character ending a pair with a kern other than 0 starts a run,
/// as does a character whose pair is kerned differently from the previous character's.
fn engine_style_runs(t: &Text) -> Vec<(EngineRun, usize)> {
    let kerns = manual_kerns(t);
    let mut chars: Vec<(usize, char)> = written(&t.spans).iter().map(|w| (w.span, w.c)).collect();
    // The final `\r` belongs to the last span with text.
    chars.push((chars.last().map_or(0, |&(span, _)| span), '\r'));
    let mut runs: Vec<(EngineRun, usize)> = Vec::new();
    let mut previous = None;
    for (j, (span, c)) in chars.into_iter().enumerate() {
        let kerned = j
            .checked_sub(1)
            .and_then(|i| kerns.get(i).copied().flatten());
        let swapped = t.spans.get(span).is_some_and(|s| {
            let style = &s.style;
            let rotate = !style.standard_vertical_roman;
            let upright = t.orientation == Orientation::Vertical
                && (style.tate_chu_yoko || vertical::upright(c, &style.font, rotate, previous));
            previous = Some(upright);
            upright && style.horizontal_scale != style.vertical_scale
        });
        let run = EngineRun {
            span,
            kerned,
            swapped,
        };
        match runs.last_mut() {
            Some(last) if last.0 == run && kerned.is_none_or(|k| k == 0) => {
                last.1 += c.len_utf16();
            }
            _ => runs.push((run, c.len_utf16())),
        }
    }
    runs
}
