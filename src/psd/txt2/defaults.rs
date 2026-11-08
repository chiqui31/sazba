//! The parts of `Txt2` that don't depend on the document: the default character and paragraph
//! styles, the composite fonts, the Japanese composition sets, the list styles, the document
//! settings and the version. Photoshop writes them in every document and needs some of them to
//! open one (a document without its settings is refused), and runs refer to the sets by index.
//!
//! The values are Photoshop's defaults: a run's properties that Sazba doesn't set keep them.

use super::super::engine_data::{Value as E, dict, real, reals};
use crate::layout::{AUTO_LEADING, POSITION_SHIFT, POSITION_SIZE, SMALL_CAPS_SIZE};

/// A string.
fn s(v: &str) -> E {
    E::String(v.into())
}

/// A color, `<< /99 /SimplePaint /0 << /0 1 /1 [a r g b] >> >>`.
fn paint(argb: [f64; 4]) -> E {
    dict([
        ("99", E::Name("SimplePaint")),
        ("0", dict([("0", E::Int(1)), ("1", reals(&argb))])),
    ])
}

/// A set of named resources: `/0` the entries, `/1` their indices.
fn set(entries: Vec<E>) -> E {
    let indices = (0..entries.len() as i64)
        .map(|i| dict([("0", E::Int(i))]))
        .collect();
    dict([("0", E::Array(entries)), ("1", E::Array(indices))])
}

/// An entry of a resource set: `<< /0 << /0 (name) /key data >> >>`.
fn entry(name: &str, key: &'static str, data: E) -> E {
    dict([("0", dict([("0", s(name)), (key, data)]))])
}

/// The default character style, every property at its default, in the font `font` (an index
/// into the font list). The normal character sheet holds the same.
pub(super) fn character(font: i64) -> E {
    let int = E::Int;
    let no = E::Bool(false);
    let yes = E::Bool(true);
    E::Dict(vec![
        ("0", int(font)),
        ("1", real(12.0)),
        ("2", no.clone()),
        ("3", no.clone()),
        ("4", yes.clone()),
        ("5", real(0.0)),
        ("6", real(1.0)),
        ("7", real(1.0)),
        ("8", int(0)),
        ("9", real(0.0)),
        ("10", real(0.0)),
        ("11", int(1)),
        ("12", int(0)),
        ("13", int(0)),
        ("14", int(0)),
        ("15", int(0)),
        ("16", int(0)),
        ("17", real(0.0)),
        ("18", yes.clone()),
        ("19", no.clone()),
        ("20", no.clone()),
        ("21", no.clone()),
        ("22", no.clone()),
        ("23", no.clone()),
        ("24", no.clone()),
        ("25", no.clone()),
        ("26", no.clone()),
        ("27", no.clone()),
        ("28", no.clone()),
        ("29", no.clone()),
        ("30", int(0)),
        ("31", no.clone()),
        ("32", no.clone()),
        ("33", no.clone()),
        ("34", no.clone()),
        ("35", int(2)),
        ("36", real(0.0)),
        ("37", int(2)),
        ("38", int(0)),
        ("39", int(0)),
        ("40", no.clone()),
        ("41", int(2)),
        ("42", int(0)),
        ("43", dict([("0", real(0.5))])),
        ("44", int(2)),
        ("45", int(2)),
        ("46", int(7)),
        ("47", int(0)),
        ("48", int(0)),
        ("49", real(-1.0)),
        ("50", real(-1.0)),
        ("51", int(0)),
        ("52", no.clone()),
        ("53", paint([1.0, 0.0, 0.0, 0.0])),
        ("54", paint([1.0, 0.0, 0.0, 0.0])),
        ("55", dict([("99", E::Name("SimpleBlender"))])),
        ("56", yes.clone()),
        ("57", no.clone()),
        ("58", yes.clone()),
        ("59", no.clone()),
        ("60", no.clone()),
        ("61", int(0)),
        ("62", int(0)),
        ("63", real(1.0)),
        ("64", real(4.0)),
        ("65", real(0.0)),
        ("66", E::Array(vec![])),
        ("67", E::Array(vec![])),
        ("68", int(0)),
        ("69", int(0)),
        ("70", int(0)),
        ("71", int(4)),
        ("72", real(0.0)),
        ("73", real(0.0)),
        ("74", no.clone()),
        ("75", no.clone()),
        ("76", no.clone()),
        ("77", yes.clone()),
        ("78", yes.clone()),
        ("79", paint([1.0, 1.0, 1.0, 0.0])),
        ("80", no.clone()),
        ("81", int(0)),
        ("82", real(3.0)),
        ("83", real(3.0)),
        ("84", no),
        ("85", int(0)),
        ("86", dict([("99", E::Name("SimpleCustomFeature"))])),
        ("87", real(100.0)),
        ("88", yes.clone()),
        // The default font again.
        ("91", int(font)),
        ("92", real(0.0)),
        ("95", dict([("0", real(0.0)), ("1", int(0))])),
        ("96", yes),
    ])
}

/// The default paragraph style, every property at its default. The normal paragraph sheet holds
/// the same.
pub(super) fn paragraph() -> E {
    let int = E::Int;
    let nil = || E::Name("nil");
    E::Dict(vec![
        ("0", int(0)),
        ("1", real(0.0)),
        ("2", real(0.0)),
        ("3", real(0.0)),
        ("4", real(0.0)),
        ("5", real(0.0)),
        ("6", int(1)),
        ("7", real(f64::from(AUTO_LEADING))),
        ("8", int(0)),
        ("9", E::Bool(true)),
        ("10", int(6)),
        ("11", int(2)),
        ("12", int(2)),
        ("13", int(0)),
        ("14", real(36.0)),
        ("15", E::Bool(true)),
        ("16", real(0.5)),
        ("17", reals(&[0.8, 1.0, 1.33])),
        ("18", reals(&[0.0, 0.0, 0.0])),
        ("19", reals(&[1.0, 1.0, 1.0])),
        ("20", int(6)),
        ("21", E::Bool(false)),
        ("22", int(0)),
        ("23", E::Bool(true)),
        ("24", int(0)),
        ("25", int(0)),
        // No kinsoku set (27) or mojikumi set (28).
        ("27", nil()),
        ("26", E::Bool(false)),
        ("28", nil()),
        ("29", E::Bool(false)),
        ("30", dict([])),
        ("31", real(36.0)),
        ("32", dict([])),
        ("33", int(0)),
        ("34", int(7)),
        // World-Ready layout, which shapes every script (Arabic included).
        ("35", int(1)),
        // No list style.
        ("36", nil()),
        ("37", int(0)),
        ("38", E::Bool(false)),
        ("39", int(0)),
        ("40", int(2)),
        ("41", int(0)),
        ("47", E::Bool(false)),
        ("48", nil()),
    ])
}

/// The composite fonts: one, empty.
pub(super) fn composite_fonts() -> E {
    set(vec![dict([("0", dict([("0", s(""))]))])])
}

/// The mojikumi sets (Japanese character spacing), by name and kind. Paragraph key 28 indexes
/// them.
pub(super) fn mojikumi_sets() -> E {
    let sets = [
        ("Photoshop6MojiKumiSet4", 2),
        ("Photoshop6MojiKumiSet3", 4),
        ("Photoshop6MojiKumiSet2", 3),
        ("Photoshop6MojiKumiSet1", 1),
        ("YakumonoHankaku", 1),
        ("GyomatsuYakumonoHankaku", 3),
        ("GyomatsuYakumonoZenkaku", 4),
        ("YakumonoZenkaku", 2),
        ("GyomatsuYakumonoZenkakuOrHankaku", 5),
    ];
    set(sets
        .iter()
        .map(|&(name, kind)| entry(name, "5", dict([("0", E::Int(0)), ("3", E::Int(kind))])))
        .collect())
}

/// The kinsoku sets (Japanese line breaking): the characters that can't start a line, that can't
/// end one, that can't be split, that may hang, and the set's kind. Paragraph key 27 indexes them.
pub(super) fn kinsoku_sets() -> E {
    const HARD_START: &str = "!),.:;?]}¢—’”‰℃℉、。々〉》」』】〕ぁぃぅぇぉっゃゅょゎ゛゜ゝゞァィゥェォッャュョヮヵヶ\
                              ・ーヽヾ！％），．：；？］｝";
    const HARD_END: &str = "([{£§‘“〈《「『【〒〔＃＄（＠［｛￥";
    const SOFT_START: &str = "’”、。々〉》」』】〕ゝゞ・ヽヾ！），．：；？］｝";
    const SOFT_END: &str = "‘“〈《「『【〔（［｛";
    const UNSPLIT: &str = "—‥…";
    const HANGING: &str = "、。，．";
    let kinsoku = |name: &str, start: &str, end: &str, unsplit: &str, hanging: &str, kind| {
        let data = dict([
            ("0", s(start)),
            ("1", s(end)),
            ("2", s(unsplit)),
            ("3", s(hanging)),
            ("4", E::Int(kind)),
        ]);
        entry(name, "5", data)
    };
    set(vec![
        kinsoku("None", "", "", "", "", 0),
        kinsoku(
            "PhotoshopKinsokuHard",
            HARD_START,
            HARD_END,
            UNSPLIT,
            HANGING,
            1,
        ),
        kinsoku(
            "PhotoshopKinsokuSoft",
            SOFT_START,
            SOFT_END,
            UNSPLIT,
            HANGING,
            2,
        ),
        kinsoku("Hard", HARD_START, HARD_END, UNSPLIT, HANGING, 1),
        kinsoku("Soft", SOFT_START, SOFT_END, UNSPLIT, HANGING, 2),
        kinsoku(
            "Soft_v2",
            "’”、。々〉》」』】〕ゝゞ・ヽヾ！），．：；？］｝〵〟〙〗)]}⦆».,",
            "‘“(〔[{〈《「『【⦅〘〖«〝（［｛〳〴",
            "—‥…―",
            "、。，．\u{3000}",
            3,
        ),
    ])
}

/// The list styles, by name and kind. Paragraph key 36 indexes them.
pub(super) fn list_styles() -> E {
    let styles = [
        ("kPredefinedNumericListStyleTag", 1),
        ("kPredefinedUppercaseAlphaListStyleTag", 2),
        ("kPredefinedLowercaseAlphaListStyleTag", 3),
        ("kPredefinedUppercaseRomanNumListStyleTag", 4),
        ("kPredefinedLowercaseRomanNumListStyleTag", 5),
        ("kPredefinedBulletListStyleTag", 6),
        ("kPredefinedDashBulletListStyleTag", 6),
        ("kPredefinedEmptyCircleBulletListStyleTag", 6),
        ("kPredefinedFilledSquareBulletListStyleTag", 6),
        ("kPredefinedSingleZeroPrefixNumericListStyleTag", 7),
        ("kPredefinedDoubleZeroPrefixNumericListStyleTag", 8),
    ];
    set(styles
        .iter()
        .map(|&(name, kind)| entry(name, "6", E::Int(kind)))
        .collect())
}

/// The quotes of each language, in the order of their numbers (character key 38): the double
/// quotes, then the single ones, opening before closing.
const QUOTES: [&str; 46] = [
    "“”‘’",
    "””’’",
    "«»‘’",
    "«»‘’",
    "„“‚‘",
    "„“‚‘",
    "«»‹›",
    "“”‘’",
    "«»‘’",
    "«»‘’",
    "“”‘’",
    "“”‘’",
    "“”‘’",
    "””’’",
    "“”‘’",
    "“”‘’",
    "””’’",
    "“”‘’",
    "«»‘’",
    "«»‘’",
    "„“‚‘",
    "„“‚‘",
    "„“‚‘",
    "„”‘’",
    "„”‚’",
    "«»‹›",
    "“”‘’",
    "“”‘’",
    "„”’’",
    "〝〞",
    "「」",
    "„“‘’",
    "“”‘’",
    "„“‚‘",
    "«»‘’",
    "“”‘’",
    "„“‚‘",
    "«»‘’",
    "„“‚‘",
    "«»<>",
    "„“‚‘",
    "«»<>",
    "„“‚‘",
    "“”‘’",
    "«»‹›",
    "“”‘’",
];

/// The document settings: the hidden characters, drawn in the font `hidden_font` (an index into
/// the font list) as its glyphs; the size and shift of superscripts and subscripts and the size
/// of synthetic small caps; fractional glyph widths; the quotes of each language.
pub(super) fn settings(hidden_font: i64) -> E {
    let hidden = [
        (" ", "1"),
        ("\r", "6"),
        ("\t", "0"),
        ("\u{2029}", "5"),
        ("\u{3}", "5"),
        ("\u{3000}", "1"),
        ("\u{ad}", "3"),
    ]
    .iter()
    .map(|&(c, glyph)| dict([("0", s(c)), ("1", s(glyph))]))
    .collect();
    let quotes = QUOTES
        .iter()
        .enumerate()
        .map(|(language, q)| {
            let mut entry = vec![("0", E::Int(language as i64))];
            let keys = ["1", "2", "3", "4"];
            entry.extend(
                keys.into_iter()
                    .zip(q.chars())
                    .map(|(k, c)| (k, s(&c.to_string()))),
            );
            E::Dict(entry)
        })
        .collect();
    dict([
        (
            "0",
            dict([("0", E::Int(hidden_font)), ("1", E::Array(hidden))]),
        ),
        ("1", E::Int(0)),
        ("2", E::Int(0)),
        ("3", real(f64::from(POSITION_SIZE))),
        ("4", real(f64::from(POSITION_SHIFT))),
        ("5", real(f64::from(POSITION_SIZE))),
        ("6", real(f64::from(POSITION_SHIFT))),
        ("7", real(f64::from(SMALL_CAPS_SIZE))),
        // Fractional glyph widths.
        ("8", E::Bool(true)),
        ("9", E::Array(quotes)),
        ("15", dict([("0", s(""))])),
        ("16", E::Bool(true)),
        ("17", E::Int(0)),
    ])
}

/// The version of the text engine that wrote the document, also written in each text object.
pub(super) fn version() -> E {
    dict([
        ("0", E::Int(7)),
        ("1", E::Int(11)),
        ("2", E::Int(0)),
        ("3", s("Photoshop")),
    ])
}
