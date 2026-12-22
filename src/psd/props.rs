//! A type layer's character and paragraph properties, one table for both places a PSD stores
//! them: the layer's EngineData, by name, and the document's `Txt2`, by number. Each property is
//! computed once and written wherever it has a key, so the two can't drift apart.
//!
//! Where the two encode a property differently (underline as a flag or a number, the fill color's
//! wrapper), it has a row for each.

use super::engine_data::{Value as E, dict, real, reals};
use crate::{
    Alignment, Burasagari, Caps, CharacterStyle, Composer, Digits, Direction, KashidaWidth,
    Kerning, Kinsoku, KinsokuOrder, Language, LeadingType, Mojikumi, ParagraphStyle, Position,
};

/// One property: its EngineData name, its `Txt2` key, and its value.
pub(super) struct Prop {
    engine: Option<&'static str>,
    txt2: Option<&'static str>,
    value: E,
}

/// A property stored in both.
fn both(engine: &'static str, txt2: &'static str, value: E) -> Prop {
    Prop {
        engine: Some(engine),
        txt2: Some(txt2),
        value,
    }
}

/// A property stored in EngineData only.
fn engine(name: &'static str, value: E) -> Prop {
    Prop {
        engine: Some(name),
        txt2: None,
        value,
    }
}

/// A property stored in `Txt2` only.
fn txt2(key: &'static str, value: E) -> Prop {
    Prop {
        engine: None,
        txt2: Some(key),
        value,
    }
}

/// The properties that have an EngineData name, as a dictionary.
pub(super) fn engine_dict(props: Vec<Prop>) -> E {
    E::Dict(
        props
            .into_iter()
            .filter_map(|p| Some((p.engine?, p.value)))
            .collect(),
    )
}

/// The properties that have a `Txt2` key, as a dictionary.
pub(super) fn txt2_dict(props: Vec<Prop>) -> E {
    E::Dict(
        props
            .into_iter()
            .filter_map(|p| Some((p.txt2?, p.value)))
            .collect(),
    )
}

/// `v` as a real, at the shortest decimal that reads back as `v` (0.8, not 0.800000011920929).
fn real32(v: f32) -> E {
    real(v.to_string().parse().unwrap_or(0.0))
}

/// Reals, each at its shortest decimal (see [`real32`]).
fn reals32(vs: &[f32]) -> E {
    E::Array(vs.iter().map(|&v| real32(v)).collect())
}

/// A run's character properties: `style`'s, with its font `font` (an index into the font list).
/// Every property is written, so that no reader depends on its own defaults.
///
/// Kerning is written twice. `Txt2` keeps the kerning of each character's pair with the next
/// one, by mode (0 manual, 1 metrics, 2 optical), and the manual amounts in runs of their own.
/// EngineData keeps a manual kern on the pair's second character: `kerned` is the manual kerning
/// of the pair the run's first character ends, `None` when that pair is kerned automatically.
/// EngineData has no optical kerning: it reads as automatic. The character alignment's number
/// depends on whether the type is `vertical`.
pub(super) fn character(
    font: i64,
    style: &CharacterStyle,
    kerned: Option<i64>,
    vertical: bool,
) -> Vec<Prop> {
    let [r, g, b] = style.color.map(|c| f64::from(c) / 255.0);
    let argb = |values: [f64; 4]| reals(&values);
    let paint = |values: [f64; 4]| dict([("Type", E::Int(1)), ("Values", argb(values))]);
    let simple_paint = |values: [f64; 4]| {
        dict([
            ("99", E::Name("SimplePaint")),
            ("0", dict([("0", E::Int(1)), ("1", argb(values))])),
        ])
    };
    let caps = match style.caps {
        Caps::Normal => 0,
        Caps::SmallCaps => 1,
        Caps::AllCaps => 2,
    };
    let position = match style.position {
        Position::Normal => 0,
        Position::Superscript => 1,
        Position::Subscript => 2,
    };
    let kerning = match style.kerning {
        Kerning::Manual(_) => 0,
        Kerning::Metrics => 1,
        Kerning::Optical => 2,
    };
    let stylistic_sets = i64::from(style.stylistic_sets);
    vec![
        both("Font", "0", E::Int(font)),
        both("FontSize", "1", real32(style.size)),
        both("FauxBold", "2", E::Bool(style.faux_bold)),
        both("FauxItalic", "3", E::Bool(style.faux_italic)),
        both("AutoLeading", "4", E::Bool(style.leading.is_none())),
        both("Leading", "5", real32(style.leading.unwrap_or(0.0))),
        both("HorizontalScale", "6", real32(style.horizontal_scale)),
        both("VerticalScale", "7", real32(style.vertical_scale)),
        both("Tracking", "8", E::Int(i64::from(style.tracking))),
        both("BaselineShift", "9", real32(style.baseline_shift)),
        engine("AutoKerning", E::Bool(kerned.is_none())),
        engine("Kerning", E::Int(kerned.unwrap_or(0))),
        txt2("11", E::Int(kerning)),
        both("FontCaps", "12", E::Int(caps)),
        both("FontBaseline", "13", E::Int(position)),
        // A flag in EngineData, a number in `Txt2` (0 off).
        engine("Strikethrough", E::Bool(style.strikethrough)),
        txt2("15", E::Int(i64::from(style.strikethrough))),
        engine("Underline", E::Bool(style.underline)),
        txt2("16", E::Int(i64::from(style.underline))),
        both("Ligatures", "18", E::Bool(style.ligatures)),
        both("DLigatures", "19", E::Bool(style.discretionary_ligatures)),
        // Key 20, contextual ligatures (`clig`), is on with both ligatures and contextual
        // alternates; key 27, contextual alternates (`calt`), with contextual alternates.
        both(
            "ContextualLigatures",
            "20",
            E::Bool(style.ligatures && style.contextual_alternates),
        ),
        txt2("22", E::Bool(style.oldstyle_figures)),
        txt2("23", E::Bool(style.fractions)),
        txt2("24", E::Bool(style.ordinals)),
        both("Swash", "25", E::Bool(style.swash)),
        both("Titling", "26", E::Bool(style.titling_alternates)),
        txt2("27", E::Bool(style.contextual_alternates)),
        both(
            "StylisticAlternates",
            "28",
            E::Bool(style.stylistic_alternates),
        ),
        // The figure style: 2 for proportional oldstyle figures, 0 for the font's own.
        txt2("30", E::Int(if style.oldstyle_figures { 2 } else { 0 })),
        // Proportional metrics (`palt`, `vpal`) and kana (`hkna`, `vkna`).
        txt2("31", E::Bool(style.proportional_metrics)),
        txt2("32", E::Bool(style.kana)),
        // In vertical type, 1 upright (Standard Vertical Roman Alignment), 2 turned, 3 Tate-Chu-
        // Yoko; written for horizontal type too, as Photoshop does, so that the orientation can
        // be switched there.
        both(
            "BaselineDirection",
            "35",
            E::Int(if style.tate_chu_yoko {
                3
            } else if style.standard_vertical_roman {
                1
            } else {
                2
            }),
        ),
        both("Tsume", "36", real32(style.tsume)),
        both(
            "StyleRunAlignment",
            "37",
            E::Int(style.alignment.number(vertical)),
        ),
        // EngineData keeps 0 for Japanese and Korean, as Photoshop writes it.
        engine(
            "Language",
            E::Int(match style.language {
                Language::Japanese | Language::Korean => 0,
                l => l.number(),
            }),
        ),
        txt2("38", E::Int(style.language.number())),
        txt2("39", E::Int(style.japanese_forms.feature().1)),
        both("NoBreak", "52", E::Bool(style.no_break)),
        engine("FillColor", paint([1.0, r, g, b])),
        txt2("53", simple_paint([1.0, r, g, b])),
        engine("StrokeColor", paint([1.0, 0.0, 0.0, 0.0])),
        // A reader may draw a run's text only when its fill is on.
        both("FillFlag", "56", E::Bool(true)),
        engine("StrokeFlag", E::Bool(false)),
        engine("FillFirst", E::Bool(true)),
        engine("YUnderline", E::Int(1)),
        engine("OutlineWidth", real(1.0)),
        engine("CharacterDirection", E::Int(0)),
        engine("HindiNumbers", E::Bool(false)),
        engine("Kashida", E::Int(1)),
        engine("DiacriticPos", E::Int(2)),
        txt2(
            "70",
            E::Int(match style.digits {
                Digits::Default => 0,
                Digits::LeftToRightArabic => 1,
                Digits::Hindi => 2,
                Digits::Farsi => 3,
                Digits::RightToLeftArabic => 4,
            }),
        ),
        // How far Arabic diacritics are moved: across, then away from the baseline (in 1/1000 em,
        // Photoshop's own distance, `/88`, off).
        txt2("72", real(f64::from(style.diacritics.0))),
        // One bit per set, bit 0 for `ss01`.
        txt2("85", E::Int(stylistic_sets)),
        txt2("87", real(f64::from(style.diacritics.1))),
        txt2("88", E::Bool(false)),
    ]
}

/// A paragraph's properties: `style`'s, and Photoshop's defaults for the rest. Every hyphenation
/// and spacing value is written: a reader takes a missing one as 0 (no word spacing to justify
/// with).
pub(super) fn paragraph(style: &ParagraphStyle) -> Vec<Prop> {
    // 0 the paragraph's start, 1 its end, 2 center, then justified with the last line at the
    // start (3), at the end (4), centered (5), or justified (6): in a right-to-left paragraph,
    // the start is right.
    let rtl = style.direction == Direction::RightToLeft;
    let h = &style.hyphenation;
    let justification = match (style.alignment, rtl) {
        (Alignment::Left, false) | (Alignment::Right, true) => 0,
        (Alignment::Right, false) | (Alignment::Left, true) => 1,
        (Alignment::Center, _) => 2,
        (Alignment::JustifyLeft, false) | (Alignment::JustifyRight, true) => 3,
        (Alignment::JustifyRight, false) | (Alignment::JustifyLeft, true) => 4,
        (Alignment::JustifyCenter, _) => 5,
        (Alignment::JustifyAll, _) => 6,
    };
    let order = match style.kinsoku_order {
        KinsokuOrder::PushInFirst => 0,
        KinsokuOrder::PushOutFirst => 1,
        KinsokuOrder::PushOutOnly => 2,
    };
    let burasagari = match style.burasagari {
        Burasagari::None => 0,
        Burasagari::Regular => 1,
        Burasagari::Force => 2,
    };
    let mut props = vec![
        both("Justification", "0", E::Int(justification)),
        both("FirstLineIndent", "1", real32(style.first_line_indent)),
        both("StartIndent", "2", real32(style.start_indent)),
        both("EndIndent", "3", real32(style.end_indent)),
        both("SpaceBefore", "4", real32(style.space_before)),
        both("SpaceAfter", "5", real32(style.space_after)),
        both("AutoLeading", "7", real32(style.auto_leading)),
        both(
            "LeadingType",
            "8",
            E::Int(i64::from(style.leading_type == LeadingType::TopToTop)),
        ),
        both("AutoHyphenate", "9", E::Bool(h.enabled)),
        both(
            "HyphenatedWordSize",
            "10",
            E::Int(i64::from(h.words_longer_than)),
        ),
        both("PreHyphen", "11", E::Int(i64::from(h.after_first))),
        both("PostHyphen", "12", E::Int(i64::from(h.before_last))),
        both("ConsecutiveHyphens", "13", E::Int(i64::from(h.limit))),
        both("Zone", "14", real32(h.zone)),
        txt2("15", E::Bool(h.capitalized)),
        both("WordSpacing", "17", reals32(&style.word_spacing)),
        both("LetterSpacing", "18", reals32(&style.letter_spacing)),
        both("GlyphSpacing", "19", reals32(&style.glyph_scaling)),
        both("Hanging", "21", E::Bool(style.roman_hanging)),
        // A flag in EngineData, a number in `Txt2` (0 none).
        engine("Burasagari", E::Bool(burasagari != 0)),
        txt2("24", E::Int(burasagari)),
        both("KinsokuOrder", "25", E::Int(order)),
    ];
    // The kinsoku set: its place in the document's sets (`Txt2` resources `/4`), as the
    // Paragraph panel writes it; none when missing.
    let kinsoku = match style.kinsoku {
        Kinsoku::None => None,
        Kinsoku::Hard => Some(3),
        Kinsoku::Soft => Some(4),
    };
    props.extend(kinsoku.map(|set| txt2("27", E::Int(set))));
    // The mojikumi set: its place in the document's sets (`Txt2` resources `/3`), none when
    // missing.
    let mojikumi = match style.mojikumi {
        Mojikumi::None => None,
        Mojikumi::YakumonoZenkaku => Some(0),
        Mojikumi::GyomatsuYakumonoZenkaku => Some(1),
        Mojikumi::GyomatsuYakumonoHankaku => Some(2),
        Mojikumi::YakumonoHankaku => Some(3),
    };
    props.extend(mojikumi.map(|set| txt2("28", E::Int(set))));
    props.extend([
        both(
            "EveryLineComposer",
            "29",
            E::Bool(style.composer == Composer::EveryLine),
        ),
        // The layout: World-Ready, which shapes every script (Arabic included).
        // 0 left to right, 1 right to left.
        txt2("33", E::Int(i64::from(rtl))),
        txt2("35", E::Int(1)),
        txt2(
            "40",
            E::Int(match style.kashida_width {
                KashidaWidth::None => 0,
                KashidaWidth::Short => 1,
                KashidaWidth::Medium => 2,
                KashidaWidth::Long => 3,
                KashidaWidth::Stylistic => 4,
            }),
        ),
    ]);
    props
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn every_property_has_a_place_and_each_key_is_used_once() {
        let font = crate::Font::from_file(format!(
            "{}/tests/fonts/NotoSans-Regular.ttf",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        for props in [
            character(
                0,
                &CharacterStyle::new(font.default_instance(), 12.0),
                None,
                false,
            ),
            paragraph(&ParagraphStyle::default()),
        ] {
            let mut names = std::collections::HashSet::new();
            let mut keys = std::collections::HashSet::new();
            for p in &props {
                assert!(p.engine.is_some() || p.txt2.is_some());
                assert!(p.engine.is_none_or(|n| names.insert(n)), "{:?}", p.engine);
                assert!(p.txt2.is_none_or(|k| keys.insert(k)), "{:?}", p.txt2);
            }
            // In `Txt2` key order.
            let order: Vec<u32> = props.iter().filter_map(|p| p.txt2?.parse().ok()).collect();
            assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}");
        }
    }
}
