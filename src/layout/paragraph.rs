//! Paragraph styles: how the lines of a paragraph are placed and spaced, as Photoshop's Paragraph
//! panel and its Justification dialog set them.

use super::{AUTO_LEADING, Burasagari, Hyphenation, Kinsoku, KinsokuOrder, Mojikumi};
use crate::units::Units;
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
/// right by the first-line indent; it can't be justified. In a box, each line sits between the
/// indents, and a justified line fills them (see [`ParagraphStyle::word_spacing`]): every line
/// but the paragraph's last, which is aligned as the alignment says.
///
/// A justified line lengthens its Arabic-script words first, with kashidas: in each word, one of
/// its joins drawn longer with the font's tatweel (U+0640), as long as the paragraph's
/// [`KashidaWidth`] lets it. The line holds room back for them when its words are fitted, so a
/// justified Arabic line takes fewer words than a ragged one. An Arabic word alone on its line
/// opens the gaps between its letters that don't join, or stays short of the room when it has
/// none.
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
    /// Justified, the last line on the left.
    JustifyLeft,
    /// Justified, the last line centered.
    JustifyCenter,
    /// Justified, the last line on the right.
    JustifyRight,
    /// Justified, the last line too.
    JustifyAll,
}

impl Alignment {
    /// Whether lines are justified.
    pub(crate) fn justified(self) -> bool {
        matches!(
            self,
            Alignment::JustifyLeft
                | Alignment::JustifyCenter
                | Alignment::JustifyRight
                | Alignment::JustifyAll
        )
    }

    /// Where a line that isn't justified sits: left, center or right.
    pub(crate) fn unjustified(self) -> Alignment {
        match self {
            Alignment::JustifyLeft | Alignment::JustifyAll => Alignment::Left,
            Alignment::JustifyCenter => Alignment::Center,
            Alignment::JustifyRight => Alignment::Right,
            other => other,
        }
    }
}

/// How a paragraph's lines are broken in a box (the Paragraph panel's menu).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Composer {
    /// Each line takes as many words as fit, one line after the other.
    SingleLine,
    /// The breaks of the whole paragraph are weighed together, for evenly spaced lines and few
    /// hyphens.
    #[default]
    EveryLine,
}

/// The direction a paragraph's text runs in (the Paragraph panel's direction buttons). Unicode's
/// bidi algorithm sets each line from it: right-to-left words read right to left, left-to-right
/// ones (Latin, digits) left to right within them, and trailing spaces go at the paragraph's end.
/// The alignment stays as it says: left is left either way. Vertical type ignores it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    /// Left to right.
    #[default]
    LeftToRight,
    /// Right to left, for Arabic and Hebrew.
    RightToLeft,
}

/// How long the kashidas (tatweels) of a justified line get (the Paragraph panel's kashida width,
/// among its Middle Eastern features). See [`Alignment`] for the lines that take them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KashidaWidth {
    /// None: a justified line widens its spaces only.
    None,
    /// Short: a tatweel, in as many words as there is room for.
    Short,
    /// Medium: one to two tatweels, in every word that takes a kashida.
    #[default]
    Medium,
    /// Long: one to three tatweels, in every word that takes a kashida.
    Long,
    /// Stylistic: three tatweels, in as many words as there is room for.
    Stylistic,
}

/// What a line's leading is measured from (the Paragraph panel menu's leading options).
/// Vertical type ignores it: its columns are always a leading apart from right edge to right
/// edge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LeadingType {
    /// Bottom-to-Bottom: from the line's baseline to the next one's. The leading is the lower
    /// line's.
    #[default]
    BottomToBottom,
    /// Top-to-Top: from the top of the line's highest em box to the top of the next one's, the
    /// baseline shift left out. The leading is the upper line's.
    TopToTop,
}

/// How a paragraph is set: its lines' alignment, indents and spacing.
///
/// The indents and the space before and after are in the document's type unit (see
/// [`Unit`](crate::Unit)), each -1296 to 1296 points.
///
/// The settings are listed as Photoshop's panels group them:
///
/// * **Paragraph:** `alignment` to `roman_hanging`.
/// * **Justification:** `word_spacing` to `auto_leading`.
/// * **East Asian features:** `kinsoku` to `burasagari`.
/// * **Middle Eastern features:** `direction` and `kashida_width`.
#[derive(Clone, Debug, PartialEq)]
pub struct ParagraphStyle {
    // Paragraph.
    /// Where each line sits.
    pub alignment: Alignment,
    /// How far each line is moved right (left when negative). Point type moves left-aligned lines
    /// only. A right-to-left paragraph moves its lines left from the right edge instead, point
    /// type its right-aligned lines only.
    pub start_indent: f32,
    /// How far each line ends before the right edge. Point type moves right-aligned lines left by
    /// it. A right-to-left paragraph's lines end that far after the left edge instead, point type
    /// moving its left-aligned lines right by it.
    pub end_indent: f32,
    /// How far a paragraph's first line is moved right (left when negative), on top of the start
    /// indent. Point type moves the first line by it whatever the alignment. A right-to-left
    /// paragraph moves its first line left instead.
    pub first_line_indent: f32,
    /// Space added above the paragraph's first line. None is added above a document's first
    /// paragraph.
    pub space_before: f32,
    /// Space added below the paragraph's last line.
    pub space_after: f32,
    /// How its words are hyphenated in a box (see [`Hyphenation`]); as Photoshop does by
    /// default.
    pub hyphenation: Hyphenation,
    /// How its lines are broken in a box; the every-line composer by default.
    pub composer: Composer,
    /// Whether punctuation hangs past the sides of a box's lines (the Paragraph panel menu's
    /// Roman Hanging Punctuation); not by default. Full stops, commas, hyphens and quotation
    /// marks hang whole, colons, semicolons, dashes, ellipses and asterisks half, and the line
    /// needs no room for what hangs. Point type and right-to-left paragraphs ignore it.
    pub roman_hanging: bool,
    // Justification.
    /// Word spacing, a fraction of the font's space: minimum, desired and maximum, each from 0
    /// to 10. Word spaces are set at the desired width, times the desired glyph scaling; a
    /// justified line (see [`Alignment`]) moves them between the minimum and the maximum first,
    /// and past them when its other spacings can't take the rest.
    pub word_spacing: [f32; 3],
    /// Letter spacing, a fraction of the font's space: minimum, desired and maximum, each from
    /// -1 to 5. The desired spacing is added after each character, times its horizontal scale, as
    /// tracking is; a justified line moves it within its range once word spaces are at their
    /// limit, with glyph scaling.
    pub letter_spacing: [f32; 3],
    /// Glyph scaling, a fraction of the glyphs' width: minimum, desired and maximum, each from
    /// 0.5 to 2. Characters other than tabs are widened to the desired scale, their advances with
    /// them; a justified line moves it within its range once word spaces are at their limit, with
    /// letter spacing, and on past its maximum, up to twice its room, when it still has to
    /// stretch.
    pub glyph_scaling: [f32; 3],
    /// Automatic leading, a fraction of the type size: 0 to 5, 1.2 by default.
    pub auto_leading: f32,
    // East Asian features.
    /// The characters its lines may not start or end with (see [`Kinsoku`]); none by default.
    pub kinsoku: Kinsoku,
    /// How a line keeps those characters off its start or end (see [`KinsokuOrder`]); push in
    /// first by default.
    pub kinsoku_order: KinsokuOrder,
    /// How Japanese punctuation is spaced, and the gap between Japanese and Western characters
    /// (see [`Mojikumi`]); none by default.
    pub mojikumi: Mojikumi,
    /// What its lines' leading is measured from (see [`LeadingType`]); bottom to bottom by
    /// default.
    pub leading_type: LeadingType,
    /// Whether a line's closing full stop or comma may hang past its end (see [`Burasagari`]);
    /// not by default.
    pub burasagari: Burasagari,
    // Middle Eastern features.
    /// The direction its text runs in; left to right by default.
    pub direction: Direction,
    /// How long its justified lines' kashidas get (see [`KashidaWidth`]); medium by default.
    pub kashida_width: KashidaWidth,
}

impl Default for ParagraphStyle {
    /// Photoshop's defaults: left-aligned, no indents or space, 120 % automatic leading, word
    /// spacing from 80 % to 133 %, no letter spacing, no glyph scaling, no mojikumi or kinsoku set,
    /// left to right, hyphenated, every line composed together, leading from baseline to
    /// baseline.
    fn default() -> ParagraphStyle {
        ParagraphStyle {
            alignment: Alignment::Left,
            start_indent: 0.0,
            end_indent: 0.0,
            first_line_indent: 0.0,
            space_before: 0.0,
            space_after: 0.0,
            hyphenation: Hyphenation::default(),
            composer: Composer::EveryLine,
            roman_hanging: false,
            word_spacing: [0.8, 1.0, 1.33],
            letter_spacing: [0.0, 0.0, 0.0],
            glyph_scaling: [1.0, 1.0, 1.0],
            auto_leading: AUTO_LEADING,
            kinsoku: Kinsoku::None,
            kinsoku_order: KinsokuOrder::PushInFirst,
            mojikumi: Mojikumi::None,
            leading_type: LeadingType::BottomToBottom,
            burasagari: Burasagari::None,
            direction: Direction::LeftToRight,
            kashida_width: KashidaWidth::Medium,
        }
    }
}

impl ParagraphStyle {
    /// Checks every setting is in Photoshop's range (see each field), and each spacing's minimum,
    /// desired and maximum are in that order, lengths given in `units`.
    pub(crate) fn check(&self, units: Units) -> Result<()> {
        for (what, v) in [
            ("first line indent", self.first_line_indent),
            ("start indent", self.start_indent),
            ("end indent", self.end_indent),
            ("space before", self.space_before),
            ("space after", self.space_after),
        ] {
            units.check(what, v, INDENTS)?;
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
        self.hyphenation.check()
    }
}
