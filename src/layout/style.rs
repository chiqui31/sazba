//! Character styles: how a span of text is set, as Photoshop's Character panel sets it.

use crate::{Error, Instance, Result};

/// Photoshop's range of type sizes, in points.
const SIZES: std::ops::RangeInclusive<f32> = 0.01..=1296.0;

/// Photoshop's range of tracking, in 1/1000 em.
const TRACKING: std::ops::RangeInclusive<i32> = -1000..=10_000;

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

/// How a span of text is set: font, size, color, spacing and the styles Photoshop synthesizes.
#[derive(Clone, Debug, PartialEq)]
pub struct CharStyle {
    /// The font, at its default location.
    pub font: Instance,
    /// The size in points: pixels in a document of 72 pixels per inch. 0.01 to 1296.
    pub size: f32,
    /// The color, RGB.
    pub color: [u8; 3],
    /// Space added after each character, in 1/1000 em: -1000 to 10,000.
    pub tracking: i32,
    /// How far the text is moved up from the baseline, in points (down when negative):
    /// -1296 to 1296.
    pub baseline_shift: f32,
    /// The width of the glyphs and their advances: 1 as designed, 0 to 10.
    pub horizontal_scale: f32,
    /// The height of the glyphs, from the baseline: 1 as designed, 0 to 10.
    pub vertical_scale: f32,
    /// Whether the font's standard ligatures (`liga`, `clig`) are used.
    pub ligatures: bool,
    /// Faux bold: the outlines grown and the advances widened.
    /// Raise a warning when true for a variable font since Photoshop doesn't apply it.
    pub faux_bold: bool,
    /// Faux italic: the glyphs slanted by 10°.
    /// Raise a warning when true for a variable font since Photoshop doesn't apply it.
    pub faux_italic: bool,
    /// Superscript or subscript.
    pub position: Position,
    /// Small caps or all caps.
    pub caps: Caps,
    /// A line under the text.
    pub underline: bool,
    /// A line through the text.
    pub strikethrough: bool,
}

impl CharStyle {
    /// Black type in `font` at `size` points, set as the font is designed: no tracking, shift or
    /// scale, the font's ligatures, no synthesized style.
    pub fn new(font: &Instance, size: f32) -> CharStyle {
        CharStyle {
            font: font.clone(),
            size,
            color: [0, 0, 0],
            tracking: 0,
            baseline_shift: 0.0,
            horizontal_scale: 1.0,
            vertical_scale: 1.0,
            ligatures: true,
            faux_bold: false,
            faux_italic: false,
            position: Position::Normal,
            caps: Caps::Normal,
            underline: false,
            strikethrough: false,
        }
    }

    /// Checks every setting is in Photoshop's range (see each field).
    pub(crate) fn check(&self) -> Result<()> {
        let bad = |what: &str, v: &dyn std::fmt::Display, range: &str| {
            Err(Error::Invalid(format!(
                "the {what} must be {range}, not {v}"
            )))
        };
        if !SIZES.contains(&self.size) {
            return bad("type size", &self.size, "0.01 to 1296 points");
        }
        if !TRACKING.contains(&self.tracking) {
            return bad("tracking", &self.tracking, "-1000 to 10000");
        }
        if !BASELINE_SHIFTS.contains(&self.baseline_shift) {
            return bad(
                "baseline shift",
                &self.baseline_shift,
                "-1296 to 1296 points",
            );
        }
        if !SCALES.contains(&self.horizontal_scale) {
            return bad("horizontal scale", &self.horizontal_scale, "0 to 10");
        }
        if !SCALES.contains(&self.vertical_scale) {
            return bad("vertical scale", &self.vertical_scale, "0 to 10");
        }
        if !self.font.is_default() {
            return Err(Error::Invalid(
                "type in a variable font is written at the font's default location only".into(),
            ));
        }
        Ok(())
    }

    /// Whether the style has faux bold or italic in a variable font: drawn here, but not in
    /// Photoshop (see [`crate::Warning::FauxStyleInVariableFont`]).
    pub(crate) fn faux_in_variable_font(&self) -> bool {
        (self.faux_bold || self.faux_italic) && !self.font.font().axes().is_empty()
    }

    /// The OpenType features the shaper is given for this style, as Photoshop turns its settings
    /// into features: `liga` and `clig` off with ligatures off; the font's small capitals
    /// (`smcp`) for small caps; case-sensitive forms and capital spacing (`case`, `cpsp`) for all
    /// caps. The font's kerning (`kern`) is always on.
    pub(crate) fn features(&self) -> Vec<(&'static str, u32)> {
        let mut features = Vec::new();
        if !self.ligatures {
            features.extend([("liga", 0), ("clig", 0)]);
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

    /// The size the span's glyphs are drawn at, in points, and how far its baseline is raised:
    /// the size and baseline shift, with superscript or subscript applied.
    pub(crate) fn placed_size(&self) -> (f32, f32) {
        match self.position {
            Position::Normal => (self.size, self.baseline_shift),
            Position::Superscript => (
                self.size * POSITION_SIZE,
                self.baseline_shift + self.size * POSITION_SHIFT,
            ),
            Position::Subscript => (
                self.size * POSITION_SIZE,
                self.baseline_shift - self.size * POSITION_SHIFT,
            ),
        }
    }
}

/// A run of text in one style.
#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    /// The text.
    pub text: String,
    /// How it is set.
    pub style: CharStyle,
}

impl Span {
    /// `text` in `style`.
    pub fn new(text: impl Into<String>, style: CharStyle) -> Span {
        Span {
            text: text.into(),
            style,
        }
    }
}
