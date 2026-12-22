//! Character styles: how a span of text is set, as Photoshop's Character panel sets it.

use super::CharacterAlignment;
use crate::units::Units;
use crate::{Error, Instance, Language, Result};

/// Photoshop's range of type sizes, in points.
const SIZES: std::ops::RangeInclusive<f32> = 0.01..=1296.0;

/// Photoshop's range of diacritic positions, in 1/1000 em.
const DIACRITICS: std::ops::RangeInclusive<i32> = -1000..=1000;

/// Photoshop's range of tracking and of manual kerning, in 1/1000 em.
const TRACKING: std::ops::RangeInclusive<i32> = -1000..=10_000;

/// Photoshop's range of leading, in points.
const LEADINGS: std::ops::RangeInclusive<f32> = 0.01..=5000.0;

/// The stylistic sets, `ss01` to `ss20`, in the order of [`CharacterStyle::stylistic_sets`]' bits.
const STYLISTIC_SETS: [&str; 20] = [
    "ss01", "ss02", "ss03", "ss04", "ss05", "ss06", "ss07", "ss08", "ss09", "ss10", "ss11", "ss12",
    "ss13", "ss14", "ss15", "ss16", "ss17", "ss18", "ss19", "ss20",
];

/// Photoshop's range of baseline shifts, in points.
const BASELINE_SHIFTS: std::ops::RangeInclusive<f32> = -1296.0..=1296.0;

/// Photoshop's range of horizontal and vertical scales: 0 % to 1000 %.
const SCALES: std::ops::RangeInclusive<f32> = 0.0..=10.0;

/// The size of superscripts and subscripts, a fraction of the type size: Photoshop's default
/// (EngineData `SuperscriptSize`, `SubscriptSize`).
pub(crate) const POSITION_SIZE: f32 = 0.583;

/// How far superscripts are raised and subscripts lowered, a fraction of the type size:
/// Photoshop's default (EngineData `SuperscriptPosition`, `SubscriptPosition`).
pub(crate) const POSITION_SHIFT: f32 = 0.333;

/// The size of synthesized small capitals, a fraction of the type size: Photoshop's default
/// (EngineData `SmallCapSize`).
pub(crate) const SMALL_CAPS_SIZE: f32 = 0.7;

/// Faux bold widens each character's advance by this much, in em (rounded to whole font units),
/// and grows its outline by half of it on every side.
pub(crate) const FAUX_BOLD: f32 = 0.027;

/// Faux italic slants glyphs by this angle, in degrees.
pub(crate) const FAUX_ITALIC_DEGREES: f64 = 10.0;

/// Automatic leading, a fraction of the type size: Photoshop's default (paragraph
/// `AutoLeading`).
pub(crate) const AUTO_LEADING: f32 = 1.2;

/// Kerning: the space between two characters, adjusted for their shapes (the Character panel's
/// Kerning menu). A pair is kerned as its first character says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kerning {
    /// The font's own pairs (`kern`), and its proportional widths for Chinese, Japanese and
    /// Korean (`palt`). The font's pairs apply between characters shaped together: in the same
    /// font and language, with the same features.
    #[default]
    Metrics,
    /// Spacing measured from the outlines of the pair's glyphs, in place of the font's pairs. A
    /// pair is measured only when both glyphs have ink, are in the same font at the same size, and
    /// are set left to right; any other pair is set as its glyphs' advances do. Lines leave out
    /// the proportional widths of Chinese, Japanese and Korean (`palt`); upright characters in a
    /// column keep full-width cells.
    Optical,
    /// A fixed amount, in 1/1000 em of the first character's size, times its scale along the line
    /// (horizontal, or vertical down a column), in place of the font's pairs: -1000 to 10,000. 0
    /// sets each pair as its glyphs' advances do. A non-zero amount also sets the pair's second
    /// character without the font's proportional widths (`palt`, `vpal`).
    Manual(i32),
}

/// Superscript and subscript (the Character panel's buttons).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Position {
    /// On the baseline.
    #[default]
    Normal,
    /// Smaller (58.3 %) and raised by a third of the size.
    Superscript,
    /// Smaller (58.3 %) and lowered by a third of the size.
    Subscript,
}

/// Capitals (the Character panel's All Caps and Small Caps buttons).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Caps {
    /// As typed.
    #[default]
    Normal,
    /// Lowercase letters as small capitals: the font's own (`smcp`), else capitals at 70 %.
    SmallCaps,
    /// Every letter a capital, with the font's case-sensitive forms and capital spacing
    /// (`case`, `cpsp`).
    AllCaps,
}

/// Japanese glyph forms (the OpenType panel's Japanese alternates): one OpenType feature each.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum JapaneseForms {
    /// The font's default forms.
    #[default]
    Default,
    /// Traditional forms (`trad`).
    Traditional,
    /// Expert forms (`expt`).
    Expert,
    /// JIS X 0208-1978 forms (`jp78`).
    Jis78,
    /// JIS X 0208-1983 forms (`jp83`).
    Jis83,
    /// Half-width forms (`hwid`).
    HalfWidth,
    /// Third-width forms (`twid`).
    ThirdWidth,
    /// Quarter-width forms (`qwid`).
    QuarterWidth,
    /// Full-width forms (`fwid`).
    FullWidth,
    /// Proportional-width forms (`pwid`).
    ProportionalWidth,
}

impl JapaneseForms {
    /// The feature, and Photoshop's number for the forms (`JapaneseAlternateFeature`), 0 for
    /// the default.
    pub(crate) fn feature(self) -> (Option<&'static str>, i64) {
        use JapaneseForms as F;
        match self {
            F::Default => (None, 0),
            F::Traditional => (Some("trad"), 1),
            F::Expert => (Some("expt"), 2),
            F::Jis78 => (Some("jp78"), 3),
            F::Jis83 => (Some("jp83"), 4),
            F::HalfWidth => (Some("hwid"), 5),
            F::ThirdWidth => (Some("twid"), 6),
            F::QuarterWidth => (Some("qwid"), 7),
            F::FullWidth => (Some("fwid"), 8),
            F::ProportionalWidth => (Some("pwid"), 9),
        }
    }
}

/// How a span of text is set: font, size, color, spacing and the styles Photoshop synthesizes.
///
/// The size, leading and baseline shift are in the document's type unit (see
/// [`Unit`](crate::Unit)); their ranges are Photoshop's, in points.
///
/// The settings are listed as Photoshop's panels group them:
///
/// * **Character:** `font` to `language`.
/// * **Type options:** `faux_bold` to `stylistic_sets`.
/// * **East Asian features:** `tsume` to `japanese_forms`.
/// * **Middle Eastern features:** `diacritics` and `digits`.
#[derive(Clone, Debug, PartialEq)]
pub struct CharacterStyle {
    // Character.
    /// The font, at a location of its design space (a static font's only one).
    pub font: Instance,
    /// The size: 0.01 to 1296 points.
    pub size: f32,
    /// The distance from the line before, baseline to baseline: 0.01 to 5000 points. `None`
    /// for automatic leading, the paragraph's [`auto_leading`] times the size. A line is as far
    /// below the one before as the largest leading of its characters.
    ///
    /// [`auto_leading`]: crate::ParagraphStyle::auto_leading
    pub leading: Option<f32>,
    /// How each pair this span's characters start is kerned.
    pub kerning: Kerning,
    /// Space added after each character, in 1/1000 em, times the horizontal scale: -1000 to
    /// 10,000.
    pub tracking: i32,
    /// The height of the glyphs, from the baseline: 1 as designed, 0 to 10. In a column, their
    /// length down it and that of their advances, turned or upright.
    pub vertical_scale: f32,
    /// The width of the glyphs and their advances: 1 as designed, 0 to 10. In a column, the width
    /// of the glyphs across it, turned or upright.
    pub horizontal_scale: f32,
    /// How far the text is moved up from the baseline (down when negative): -1296 to 1296
    /// points.
    pub baseline_shift: f32,
    /// The color, RGB.
    pub color: [u8; 3],
    /// The language, which picks the font's forms for it.
    pub language: Language,
    /// No Break: consecutive characters with it are kept on one line, in a box or a shape, and
    /// their words aren't hyphenated. When no line fits them, with the characters no line may
    /// part them from, they and all the text after them are hidden, as in Photoshop, and the
    /// layer raises [`crate::Warning::Overflow`].
    pub no_break: bool,
    // Type options.
    /// Faux bold: the outlines grown and the advances widened. Photoshop doesn't apply it to a
    /// variable font: such a layer raises [`crate::Warning::FauxStyleInVariableFont`].
    pub faux_bold: bool,
    /// Faux italic: the glyphs slanted by 10°. Photoshop doesn't apply it to a variable font:
    /// such a layer raises [`crate::Warning::FauxStyleInVariableFont`].
    pub faux_italic: bool,
    /// Small caps or all caps.
    pub caps: Caps,
    /// Superscript or subscript.
    pub position: Position,
    /// A line under the text.
    pub underline: bool,
    /// A line through the text.
    pub strikethrough: bool,
    /// Ordinals (`ordn`): the letters after a number raised, as in 1st and 2nd.
    pub ordinals: bool,
    /// Fractions (`frac`): a number, a slash and a number set as one fraction.
    pub fractions: bool,
    /// Oldstyle figures (`onum`), proportionally spaced (`pnum`): digits of varied heights and
    /// widths, set like lowercase.
    pub oldstyle_figures: bool,
    /// Standard ligatures (`liga`); with contextual alternates, contextual ligatures too
    /// (`clig`).
    pub ligatures: bool,
    /// Contextual alternates (`calt`): forms chosen by the characters around them.
    pub contextual_alternates: bool,
    /// Discretionary and historical ligatures (`dlig`, `hlig`).
    pub discretionary_ligatures: bool,
    /// Swashes (`swsh`, `cswh`).
    pub swash: bool,
    /// Stylistic alternates (`salt`).
    pub stylistic_alternates: bool,
    /// Titling alternates (`titl`), for capitals set large.
    pub titling_alternates: bool,
    /// The stylistic sets used, one bit each: bit 0 for `ss01` to bit 19 for `ss20`.
    pub stylistic_sets: u32,
    // East Asian features.
    /// Tsume: the share of each character's side bearings removed, 0 to 1, in horizontal type.
    /// Punctuation a mojikumi set spaces keeps its width (see
    /// [`ParagraphStyle::mojikumi`](crate::ParagraphStyle::mojikumi)).
    pub tsume: f32,
    /// Tate-Chu-Yoko: in vertical type, consecutive characters with it are set across the column
    /// as on a horizontal line, in one upright block centered on the column, one em of the
    /// largest size tall, times its vertical scale (its baseline the em box's top below the
    /// block's), its tracking kept across it. Baseline shift and character alignment move its
    /// characters up within it. Left-to-right text only: a span with it can't hold right-to-left
    /// or complex scripts (Arabic, Hebrew, Indic scripts, Thai…). No effect in horizontal type.
    pub tate_chu_yoko: bool,
    /// Standard Vertical Roman Alignment: in vertical type, Latin and the other horizontal
    /// scripts stand upright, as East Asian text does; off, they turn 90° clockwise. On by
    /// default. Right-to-left and complex scripts turn either way.
    pub standard_vertical_roman: bool,
    /// Where the text sits across its line when it is smaller than the line's largest.
    pub alignment: CharacterAlignment,
    /// Proportional metrics: the font's proportional widths for Chinese, Japanese and Korean
    /// (`palt`; upright in a column, `vpal`) whatever the kerning, except on a line with optical
    /// kerning, which spaces each pair from its outlines. Metrics kerning applies them anyway.
    pub proportional_metrics: bool,
    /// The font's kana designed for horizontal type (`hkna`; upright in a column, its vertical
    /// kana, `vkna`).
    pub kana: bool,
    /// Japanese glyph forms.
    pub japanese_forms: JapaneseForms,
    // Middle Eastern features.
    /// How far Arabic diacritics are moved from where the font puts them (the Character panel's
    /// horizontal and vertical diacritic positions), in 1/1000 em: right, and away from the
    /// baseline (those above a letter up, those below it down); each -1000 to 1000, 0 by default.
    /// The dots of letters, Hebrew points and Latin accents stay, and so do all marks in vertical
    /// type.
    pub diacritics: (i32, i32),
    /// The digits that 0 to 9 are drawn as (see [`Digits`]); by language by default.
    pub digits: Digits,
}

/// The digits that 0 to 9 are drawn as, and how numbers are ordered among right-to-left text (the
/// Character panel's Digits menu).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Digits {
    /// By language: Hindi digits in Arabic, Farsi digits in Farsi, 0 to 9 in others.
    #[default]
    Default,
    /// LTR Arabic: 0 to 9, numbers and their signs ordered left to right (`123%`).
    LeftToRightArabic,
    /// RTL Arabic: 0 to 9, numbers and their signs ordered right to left in Arabic and Farsi
    /// (`%123`).
    RightToLeftArabic,
    /// Hindi: Arabic-Indic digits (`٠١٢٣٤٥٦٧٨٩`).
    Hindi,
    /// Farsi: Persian digits (`۰۱۲۳۴۵۶۷۸۹`).
    Farsi,
}

impl CharacterStyle {
    /// Black type in `font` at `size`, set as the font is designed: automatic leading, the
    /// font's kerning, no tracking, shift or scale, the font's standard ligatures and contextual
    /// alternates, no synthesized style. `font` is an [`Instance`], or a [`Font`] for its default
    /// instance.
    ///
    /// [`Font`]: crate::Font
    pub fn new(font: impl Into<Instance>, size: f32) -> CharacterStyle {
        CharacterStyle {
            font: font.into(),
            size,
            leading: None,
            kerning: Kerning::Metrics,
            tracking: 0,
            vertical_scale: 1.0,
            horizontal_scale: 1.0,
            baseline_shift: 0.0,
            color: [0, 0, 0],
            language: Language::EnglishUsa,
            no_break: false,
            faux_bold: false,
            faux_italic: false,
            caps: Caps::Normal,
            position: Position::Normal,
            underline: false,
            strikethrough: false,
            ordinals: false,
            fractions: false,
            oldstyle_figures: false,
            ligatures: true,
            contextual_alternates: true,
            discretionary_ligatures: false,
            swash: false,
            stylistic_alternates: false,
            titling_alternates: false,
            stylistic_sets: 0,
            tsume: 0.0,
            tate_chu_yoko: false,
            standard_vertical_roman: true,
            alignment: CharacterAlignment::Default,
            proportional_metrics: false,
            kana: false,
            japanese_forms: JapaneseForms::Default,
            diacritics: (0, 0),
            digits: Digits::Default,
        }
    }

    /// Checks every setting is in Photoshop's range (see each field), lengths given in `units`.
    pub(crate) fn check(&self, units: Units) -> Result<()> {
        let bad = |what: &str, v: &dyn std::fmt::Display, range: &str| {
            Err(Error::Invalid(format!(
                "the {what} must be {range}, not {v}"
            )))
        };
        units.check("type size", self.size, SIZES)?;
        if let Some(leading) = self.leading {
            units.check("leading", leading, LEADINGS)?;
        }
        if !TRACKING.contains(&self.tracking) {
            return bad("tracking", &self.tracking, "-1000 to 10000");
        }
        if let Kerning::Manual(k) = self.kerning {
            if !TRACKING.contains(&k) {
                return bad("kerning", &k, "-1000 to 10000");
            }
        }
        for (what, v) in [
            ("horizontal diacritic position", self.diacritics.0),
            ("vertical diacritic position", self.diacritics.1),
        ] {
            if !DIACRITICS.contains(&v) {
                return bad(what, &v, "-1000 to 1000");
            }
        }
        if self.stylistic_sets >> STYLISTIC_SETS.len() != 0 {
            return Err(Error::Invalid(format!(
                "the stylistic sets are bits 0 to 19 (ss01 to ss20), not {:#x}",
                self.stylistic_sets
            )));
        }
        units.check("baseline shift", self.baseline_shift, BASELINE_SHIFTS)?;
        if !SCALES.contains(&self.horizontal_scale) {
            return bad("horizontal scale", &self.horizontal_scale, "0 to 10");
        }
        if !SCALES.contains(&self.vertical_scale) {
            return bad("vertical scale", &self.vertical_scale, "0 to 10");
        }
        if !(0.0..=1.0).contains(&self.tsume) {
            return bad("tsume", &self.tsume, "0 to 1");
        }
        Ok(())
    }

    /// Whether the style has faux bold or italic in a variable font: drawn here, but not in
    /// Photoshop (see [`crate::Warning::FauxStyleInVariableFont`]).
    pub(crate) fn faux_in_variable_font(&self) -> bool {
        (self.faux_bold || self.faux_italic) && !self.font.font().axes().is_empty()
    }

    /// The OpenType features the shaper is given for this style, as Photoshop turns its settings
    /// into features:
    ///
    /// * the font's kerning (`kern`) with metrics kerning only, and its proportional widths
    ///   (`palt`) with metrics kerning, or proportional metrics without optical kerning;
    /// * horizontal kana (`hkna`) and the Japanese forms (`trad`, `expt`, `jp78`, `jp83`, `hwid`,
    ///   `twid`, `qwid`, `fwid`, `pwid`) as asked;
    /// * `liga` off without ligatures, `calt` off without contextual alternates, and `clig` off
    ///   without either;
    /// * `dlig` and `hlig`, `swsh` and `cswh`, `salt`, `titl`, `ordn`, `frac`, `onum` and `pnum`,
    ///   and `ss01` to `ss20` as asked;
    /// * the font's small capitals (`smcp`) for small caps, and case-sensitive forms and capital
    ///   spacing (`case`, `cpsp`) for all caps.
    pub(crate) fn features(&self) -> Vec<(&'static str, u32)> {
        let mut features = Vec::new();
        if self.kerning != Kerning::Metrics {
            features.push(("kern", 0));
        }
        // Optical kerning spaces each pair from its outlines, the proportional widths left out.
        let proportional = self.proportional_metrics && self.kerning != Kerning::Optical;
        if self.kerning == Kerning::Metrics || proportional {
            features.push(("palt", 1));
        }
        if self.kana {
            features.push(("hkna", 1));
        }
        if let (Some(tag), _) = self.japanese_forms.feature() {
            features.push((tag, 1));
        }
        if !self.ligatures {
            features.push(("liga", 0));
        }
        if !(self.ligatures && self.contextual_alternates) {
            features.push(("clig", 0));
        }
        if !self.contextual_alternates {
            features.push(("calt", 0));
        }
        if self.discretionary_ligatures {
            features.extend([("dlig", 1), ("hlig", 1)]);
        }
        if self.swash {
            features.extend([("swsh", 1), ("cswh", 1)]);
        }
        if self.stylistic_alternates {
            features.push(("salt", 1));
        }
        if self.titling_alternates {
            features.push(("titl", 1));
        }
        if self.ordinals {
            features.push(("ordn", 1));
        }
        if self.fractions {
            features.push(("frac", 1));
        }
        if self.oldstyle_figures {
            features.extend([("onum", 1), ("pnum", 1)]);
        }
        for (bit, tag) in STYLISTIC_SETS.iter().enumerate() {
            if self.stylistic_sets >> bit & 1 == 1 {
                features.push((tag, 1));
            }
        }
        match self.caps {
            Caps::SmallCaps if self.own_small_caps() => features.push(("smcp", 1)),
            Caps::AllCaps => features.extend([("case", 1), ("cpsp", 1)]),
            _ => {}
        }
        features
    }

    /// Whether small caps are the font's own (`smcp`), not synthesized.
    pub(crate) fn own_small_caps(&self) -> bool {
        self.font.font().has_gsub_feature(b"smcp")
    }

    /// The character drawn for `c`, and the fraction of the size it is drawn at: capitals for
    /// all caps, and for synthesized small caps lowercase letters as capitals at 70 %. A letter
    /// whose capital isn't one character of the same length in UTF-8 (ß, ŉ) is kept, so the
    /// text's byte offsets don't move.
    pub(crate) fn drawn(&self, c: char) -> (char, f32) {
        let synthesized = self.caps == Caps::SmallCaps && !self.own_small_caps();
        if self.caps != Caps::AllCaps && !synthesized {
            return (c, 1.0);
        }
        let mut upper = c.to_uppercase();
        match (upper.next(), upper.next()) {
            (Some(u), None) if u != c && u.len_utf8() == c.len_utf8() => {
                (u, if synthesized { SMALL_CAPS_SIZE } else { 1.0 })
            }
            _ => (c, 1.0),
        }
    }

    /// The size the span's glyphs are drawn at, in pixels, and how far its baseline is raised:
    /// the size and baseline shift, with superscript or subscript applied. Across a column
    /// (`vertical`), a superscript's or subscript's own shift is times the horizontal scale.
    pub(crate) fn placed_size(&self, vertical: bool) -> (f32, f32) {
        let scale = if vertical { self.horizontal_scale } else { 1.0 };
        let shift = self.size * POSITION_SHIFT * scale;
        match self.position {
            Position::Normal => (self.size, self.baseline_shift),
            Position::Superscript => (self.size * POSITION_SIZE, self.baseline_shift + shift),
            Position::Subscript => (self.size * POSITION_SIZE, self.baseline_shift - shift),
        }
    }
}

/// A run of text in one style.
#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    /// The text.
    pub text: String,
    /// How it is set.
    pub style: CharacterStyle,
}

impl Span {
    /// `text` in `style`.
    pub fn new(text: impl Into<String>, style: CharacterStyle) -> Span {
        Span {
            text: text.into(),
            style,
        }
    }
}
