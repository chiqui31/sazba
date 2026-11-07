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

/// How a span of text is set: font, size, colour and spacing.
#[derive(Clone, Debug, PartialEq)]
pub struct CharStyle {
    /// The font, at its default location (a variable font's other locations need the `Txt2`
    /// block, not written yet).
    pub font: Instance,
    /// The size in points: pixels in a document of 72 pixels per inch. 0.01 to 1296.
    pub size: f32,
    /// The colour, RGB.
    pub color: [u8; 3],
    /// Space added after each character, in 1/1000 em: -1000 to 10,000.
    pub tracking: i32,
    /// How far the text is moved up from the baseline, in points (down when negative): -1296 to
    /// 1296.
    pub baseline_shift: f32,
    /// The width of the glyphs and their advances: 1 as designed, 0 to 10.
    pub horizontal_scale: f32,
    /// The height of the glyphs, from the baseline: 1 as designed, 0 to 10.
    pub vertical_scale: f32,
    /// Whether the font's standard ligatures (`liga`, `clig`) are used.
    pub ligatures: bool,
}

impl CharStyle {
    /// Black type in `font` at `size` points, set as the font is designed: no tracking, shift or
    /// scale, the font's ligatures.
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
                "type in a variable font is only written at the font's default location for now"
                    .into(),
            ));
        }
        Ok(())
    }

    /// The OpenType features the shaper is given for this style, as Photoshop turns its settings
    /// into features: `liga` and `clig` off with ligatures off. The font's kerning (`kern`) is
    /// always on.
    pub(crate) fn features(&self) -> Vec<(&'static str, u32)> {
        if self.ligatures {
            Vec::new()
        } else {
            vec![("liga", 0), ("clig", 0)]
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
