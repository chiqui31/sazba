//! A type layer's character and paragraph properties, one table for both places a PSD stores
//! them: the layer's EngineData, by name, and the document's `Txt2`, by number. Each property is
//! computed once and written wherever it has a key, so the two can't drift apart.
//!
//! Where the two encode a property differently (underline as a flag or a number, the fill color's
//! wrapper), it has a row for each.

use super::engine_data::{Value as E, dict, real, reals};
use crate::layout::AUTO_LEADING;
use crate::{Caps, CharStyle, Position};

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

/// A run's character properties: `style`'s, with its font `font` (an index into the font list).
/// Every property is written, so that no reader depends on its own defaults. Kerning is the
/// font's (automatic, `Txt2` mode 1).
pub(super) fn character(font: i64, style: &CharStyle) -> Vec<Prop> {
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
    vec![
        both("Font", "0", E::Int(font)),
        both("FontSize", "1", real(f64::from(style.size))),
        both("FauxBold", "2", E::Bool(style.faux_bold)),
        both("FauxItalic", "3", E::Bool(style.faux_italic)),
        both("AutoLeading", "4", E::Bool(true)),
        both("Leading", "5", real(0.0)),
        both(
            "HorizontalScale",
            "6",
            real(f64::from(style.horizontal_scale)),
        ),
        both("VerticalScale", "7", real(f64::from(style.vertical_scale))),
        both("Tracking", "8", E::Int(i64::from(style.tracking))),
        both("BaselineShift", "9", real(f64::from(style.baseline_shift))),
        engine("AutoKerning", E::Bool(true)),
        engine("Kerning", E::Int(0)),
        txt2("11", E::Int(1)),
        both("FontCaps", "12", E::Int(caps)),
        both("FontBaseline", "13", E::Int(position)),
        // A flag in EngineData, a number in `Txt2` (0 off).
        engine("Strikethrough", E::Bool(style.strikethrough)),
        txt2("15", E::Int(i64::from(style.strikethrough))),
        engine("Underline", E::Bool(style.underline)),
        txt2("16", E::Int(i64::from(style.underline))),
        both("Ligatures", "18", E::Bool(style.ligatures)),
        both("DLigatures", "19", E::Bool(false)),
        both("BaselineDirection", "35", E::Int(2)),
        both("Tsume", "36", real(0.0)),
        both("StyleRunAlignment", "37", E::Int(2)),
        both("Language", "38", E::Int(0)),
        both("NoBreak", "52", E::Bool(false)),
        engine("FillColor", paint([1.0, r, g, b])),
        txt2("53", simple_paint([1.0, r, g, b])),
        engine("StrokeColor", paint([1.0, 0.0, 0.0, 0.0])),
        // Photopea draws a run's text only when its fill is on.
        both("FillFlag", "56", E::Bool(true)),
        engine("StrokeFlag", E::Bool(false)),
        engine("FillFirst", E::Bool(true)),
        engine("YUnderline", E::Int(1)),
        engine("OutlineWidth", real(1.0)),
        engine("CharacterDirection", E::Int(0)),
        engine("HindiNumbers", E::Bool(false)),
        engine("Kashida", E::Int(1)),
        engine("DiacriticPos", E::Int(2)),
    ]
}

/// A paragraph's properties: Photoshop's defaults, left-aligned. Every hyphenation and spacing
/// value is written: a reader takes a missing one as 0 (no word spacing to justify with).
pub(super) fn paragraph() -> Vec<Prop> {
    vec![
        both("Justification", "0", E::Int(0)),
        both("FirstLineIndent", "1", real(0.0)),
        both("StartIndent", "2", real(0.0)),
        both("EndIndent", "3", real(0.0)),
        both("SpaceBefore", "4", real(0.0)),
        both("SpaceAfter", "5", real(0.0)),
        both("AutoLeading", "7", real(f64::from(AUTO_LEADING))),
        both("LeadingType", "8", E::Int(0)),
        both("AutoHyphenate", "9", E::Bool(true)),
        both("HyphenatedWordSize", "10", E::Int(6)),
        both("PreHyphen", "11", E::Int(2)),
        both("PostHyphen", "12", E::Int(2)),
        both("ConsecutiveHyphens", "13", E::Int(8)),
        both("Zone", "14", real(36.0)),
        both("WordSpacing", "17", reals(&[0.8, 1.0, 1.33])),
        both("LetterSpacing", "18", reals(&[0.0, 0.0, 0.0])),
        both("GlyphSpacing", "19", reals(&[1.0, 1.0, 1.0])),
        both("Hanging", "21", E::Bool(false)),
        // A flag in EngineData, a number in `Txt2` (0 none).
        engine("Burasagari", E::Bool(false)),
        txt2("24", E::Int(0)),
        both("KinsokuOrder", "25", E::Int(0)),
        both("EveryLineComposer", "29", E::Bool(false)),
        // The layout: World-Ready, which shapes every script (Arabic included).
        txt2("35", E::Int(1)),
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn every_property_has_a_place_and_each_key_is_used_once() {
        let font = crate::Font::from_file(
            format!(
                "{}/tests/fonts/NotoSans-Regular.ttf",
                env!("CARGO_MANIFEST_DIR")
            ),
            0,
        )
        .unwrap();
        for props in [
            character(0, &CharStyle::new(&font.default_instance(), 12.0)),
            paragraph(),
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
