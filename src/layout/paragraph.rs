//! Paragraph styles: how the lines of a paragraph are placed and spaced, as Photoshop's Paragraph
//! panel and its Justification dialog set them.

use super::AUTO_LEADING;
use crate::{Error, Result};

/// Photoshop's range of indents and of the space before and after a paragraph, in points.
const INDENTS: std::ops::RangeInclusive<f32> = -1296.0..=1296.0;

/// Photoshop's range of automatic leading: 0 % to 500 % of the size.
const AUTO_LEADINGS: std::ops::RangeInclusive<f32> = 0.0..=5.0;

/// Photoshop's range of word spacing: 0 % to 1000 % of the space.
const WORD_SPACINGS: std::ops::RangeInclusive<f32> = 0.0..=10.0;

/// Photoshop's range of letter spacing: -100 % to 500 % of the space.
const LETTER_SPACINGS: std::ops::RangeInclusive<f32> = -1.0..=5.0;

/// Photoshop's range of glyph scaling: 50 % to 200 %.
const GLYPH_SCALINGS: std::ops::RangeInclusive<f32> = 0.5..=2.0;

/// Where each line of a paragraph sits (the Paragraph panel's alignment buttons). Point type
/// aligns each line on its origin, trailing spaces included, then moves a paragraph's first line
/// right by the first-line indent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Alignment {
    /// Each line starts at the origin, moved right by the start indent.
    #[default]
    Left,
    /// Each line is centered on the origin.
    Center,
    /// Each line ends at the origin, moved left by the end indent.
    Right,
}

/// How a paragraph is set: its lines' alignment, indents and spacing.
#[derive(Clone, Debug, PartialEq)]
pub struct ParagraphStyle {
    /// Where each line sits.
    pub alignment: Alignment,
    /// How far a paragraph's first line is moved right, in points (left when negative), on top of
    /// the start indent: -1296 to 1296. Point type moves the first line by it whatever the
    /// alignment.
    pub first_line_indent: f32,
    /// How far each line is moved right, in points (left when negative): -1296 to 1296. Point
    /// type moves left-aligned lines only.
    pub start_indent: f32,
    /// How far each line ends before the right edge, in points: -1296 to 1296. Point type moves
    /// right-aligned lines left by it.
    pub end_indent: f32,
    /// Space added above the paragraph's first line, in points: -1296 to 1296. None is added
    /// above a document's first paragraph.
    pub space_before: f32,
    /// Space added below the paragraph's last line, in points: -1296 to 1296.
    pub space_after: f32,
    /// Automatic leading, a fraction of the type size: 0 to 5, 1.2 by default.
    pub auto_leading: f32,
    /// Word spacing, a fraction of the font's space: minimum, desired and maximum, each from 0
    /// to 10. Word spaces are set at the desired width, times the desired glyph scaling.
    pub word_spacing: [f32; 3],
    /// Letter spacing, a fraction of the font's space: minimum, desired and maximum, each from
    /// -1 to 5. The desired spacing is added after each character, as tracking is.
    pub letter_spacing: [f32; 3],
    /// Glyph scaling, a fraction of the glyphs' width: minimum, desired and maximum, each from
    /// 0.5 to 2. Characters other than tabs are widened to the desired scale, their advances with
    /// them.
    pub glyph_scaling: [f32; 3],
}

impl Default for ParagraphStyle {
    /// Photoshop's defaults: left-aligned, no indents or space, 120 % automatic leading, word
    /// spacing from 80 % to 133 %, no letter spacing, no glyph scaling.
    fn default() -> ParagraphStyle {
        ParagraphStyle {
            alignment: Alignment::Left,
            first_line_indent: 0.0,
            start_indent: 0.0,
            end_indent: 0.0,
            space_before: 0.0,
            space_after: 0.0,
            auto_leading: AUTO_LEADING,
            word_spacing: [0.8, 1.0, 1.33],
            letter_spacing: [0.0, 0.0, 0.0],
            glyph_scaling: [1.0, 1.0, 1.0],
        }
    }
}

impl ParagraphStyle {
    /// Checks every setting is in Photoshop's range (see each field), and each spacing's minimum,
    /// desired and maximum are in that order.
    pub(crate) fn check(&self) -> Result<()> {
        for (what, v) in [
            ("first line indent", self.first_line_indent),
            ("start indent", self.start_indent),
            ("end indent", self.end_indent),
            ("space before", self.space_before),
            ("space after", self.space_after),
        ] {
            if !INDENTS.contains(&v) {
                return Err(Error::Invalid(format!(
                    "the {what} must be -1296 to 1296 points, not {v}"
                )));
            }
        }
        if !AUTO_LEADINGS.contains(&self.auto_leading) {
            return Err(Error::Invalid(format!(
                "the automatic leading must be 0 to 5, not {}",
                self.auto_leading
            )));
        }
        for (what, [min, desired, max], range) in [
            ("word spacing", self.word_spacing, WORD_SPACINGS),
            ("letter spacing", self.letter_spacing, LETTER_SPACINGS),
            ("glyph scaling", self.glyph_scaling, GLYPH_SCALINGS),
        ] {
            let ordered = min <= desired && desired <= max;
            if !(ordered && range.contains(&min) && range.contains(&max)) {
                return Err(Error::Invalid(format!(
                    "the {what} must be a minimum, a desired and a maximum value in that order, \
                     each {} to {}, not {:?}",
                    range.start(),
                    range.end(),
                    [min, desired, max]
                )));
            }
        }
        Ok(())
    }
}
