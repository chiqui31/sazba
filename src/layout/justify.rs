//! Justification: how a line's slack, the room between its text and the box's width, is spread
//! over its word spaces, letter spacing and glyph scaling, within the paragraph's Justification
//! ranges (see [`ParagraphStyle::word_spacing`]), in three stages:
//!
//! 1. word spaces alone, up to the word spacing's maximum (or down to its minimum);
//! 2. then letter spacing and glyph scaling together, each in proportion to its room;
//! 3. past every range, glyph scaling goes on (stretching, up to twice its room, as the slack
//!    grows; shrinking, it stays at its limit), and word spaces and letter spacing share the
//!    rest in proportion to their rooms: word spaces alone when neither has room, the gaps
//!    between characters alone in a line without spaces. A word space keeps at least a fifth of
//!    its width.
//!
//! A justified line fits when its text fits once shrunk to every minimum. The single-line
//! composer weighs a line that only fits so against the line one break shorter, stretched, by
//! [`Fill::cost`].

use super::{Kind, Measure, ParagraphStyle};

/// The least a word space keeps of its width when a line shrinks past the word spacing's minimum.
const LEAST_SPACE: f64 = 0.2;

/// How much a line's spacing scales, from its desired values: the sum of its word spaces' widths,
/// of the letter spacing units of the gaps between its characters, and of its other characters'
/// advances, in pixels; also the sum of the units of the gaps inside its words, between two
/// characters as shaped (a ligature is one) that are neither spaces nor tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Flex {
    spaces: f64,
    gaps: f64,
    glyphs: f64,
    inner: f64,
    /// The letter spacing unit of the last character, for the gap a next one would make, and
    /// whether it is neither a space nor a tab.
    unit: f64,
    letter: bool,
}

impl Flex {
    /// The flex of `measures`, a line's text without the spaces it ends on.
    pub(super) fn of(measures: &[Measure]) -> Flex {
        let mut flex = Flex::default();
        for m in measures {
            flex.push(m);
        }
        flex
    }

    /// Adds `m`, the character after the others.
    pub(super) fn push(&mut self, m: &Measure) {
        self.gaps += self.unit;
        let letter = m.kind == Kind::Other;
        if self.letter && letter {
            self.inner += self.unit;
        }
        (self.unit, self.letter) = (m.unit, letter);
        match m.kind {
            Kind::Space => self.spaces += m.advance,
            Kind::Other => self.glyphs += m.advance,
            Kind::Tab => {}
        }
    }

    /// The letter spacing units of the gaps inside its words, in pixels.
    pub(super) fn inner_gaps(&self) -> f64 {
        self.inner
    }

    /// Whether the line has word spaces.
    pub(super) fn has_spaces(&self) -> bool {
        self.spaces > 0.0
    }

    /// How much the line may shrink in pixels, every spacing at its minimum.
    pub(super) fn shrink(&self, ps: &ParagraphStyle) -> f64 {
        let rooms = Rooms::new(*self, ps, false);
        rooms.words + rooms.letters + rooms.glyphs
    }

    /// How much the line's word spaces may shrink and stretch in pixels, to the word spacing's
    /// minimum and maximum.
    pub(super) fn word_rooms(&self, ps: &ParagraphStyle) -> (f64, f64) {
        let shrink = Rooms::new(*self, ps, false).words;
        (shrink, Rooms::new(*self, ps, true).words)
    }

    /// How much the line may shrink in pixels at most: twice what it may within every range, its
    /// word spaces keeping a fifth of their width.
    pub(super) fn shrink_twice(&self, ps: &ParagraphStyle) -> f64 {
        let rooms = Rooms::new(*self, ps, false);
        let most = self.spaces * (1.0 - LEAST_SPACE) + rooms.letters + rooms.glyphs;
        (2.0 * self.shrink(ps)).min(most)
    }
}

/// What each spacing can give or take, in pixels, up to its limit.
#[derive(Clone, Copy, Debug)]
struct Rooms {
    words: f64,
    letters: f64,
    glyphs: f64,
}

impl Rooms {
    /// The rooms of a line of `flex` in paragraph style `ps`, stretching or shrinking.
    fn new(flex: Flex, ps: &ParagraphStyle, stretch: bool) -> Rooms {
        let ([w0, w1, w2], [l0, l1, l2], [g0, g1, g2]) = (
            ps.word_spacing.map(f64::from),
            ps.letter_spacing.map(f64::from),
            ps.glyph_scaling.map(f64::from),
        );
        let ratio = |min: f64, desired: f64, max: f64| match (stretch, desired > 0.0) {
            (_, false) => 0.0,
            (true, true) => max / desired - 1.0,
            (false, true) => 1.0 - min / desired,
        };
        let words = ratio(w0, w1, w2);
        Rooms {
            words: flex.spaces
                * if stretch {
                    words
                } else {
                    words.min(1.0 - LEAST_SPACE)
                },
            letters: flex.gaps * if stretch { l2 - l1 } else { l1 - l0 },
            glyphs: flex.glyphs * ratio(g0, g1, g2),
        }
    }
}

/// A line's desired spacing once justified: the word spacing, letter spacing and glyph scaling
/// it is set at, whether the line stretched or shrank to get there, and whether one of them is
/// past its range.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Fill {
    pub(super) word: f64,
    pub(super) letter: f64,
    pub(super) glyph: f64,
    pub(super) stretched: bool,
    pub(super) over: bool,
}

impl Fill {
    /// The spacing that spreads `slack` pixels (shrinking when negative) over a line of `flex` in
    /// paragraph style `ps` (see the module's doc).
    pub(super) fn new(flex: Flex, slack: f64, ps: &ParagraphStyle) -> Fill {
        let stretch = slack >= 0.0;
        let sign = if stretch { 1.0 } else { -1.0 };
        let rooms = Rooms::new(flex, ps, stretch);
        let need = slack.abs();
        // The pixels each spacing takes.
        let (mut words, mut letters, mut glyphs) = (0.0, 0.0, 0.0);
        let mut over = false;
        if need <= rooms.words {
            words = need;
        } else if need - rooms.words <= rooms.letters + rooms.glyphs {
            words = rooms.words;
            let share = (need - rooms.words) / (rooms.letters + rooms.glyphs);
            letters = share * rooms.letters;
            glyphs = share * rooms.glyphs;
        } else {
            over = true;
            // Stretching, glyphs go on toward twice their room as the slack grows.
            let past = need - rooms.words - rooms.letters - rooms.glyphs;
            glyphs = match (stretch, rooms.glyphs > 0.0) {
                (true, true) => rooms.glyphs + past.min(rooms.glyphs),
                _ => rooms.glyphs,
            };
            let rest = need - glyphs;
            let both = rooms.words + rooms.letters;
            if both > 0.0 {
                words = rest * rooms.words / both;
                letters = rest * rooms.letters / both;
            } else if flex.spaces > 0.0 {
                words = rest;
            } else {
                letters = rest;
            }
            if !stretch {
                // A word space keeps a fifth of its width; letters take what it can't.
                let most = flex.spaces * (1.0 - LEAST_SPACE);
                if words > most {
                    letters += words - most;
                    words = most;
                }
            }
        }
        let (w1, l1, g1) = (
            f64::from(ps.word_spacing[1]),
            f64::from(ps.letter_spacing[1]),
            f64::from(ps.glyph_scaling[1]),
        );
        let part = |taken: f64, whole: f64| if whole > 0.0 { taken / whole } else { 0.0 };
        Fill {
            word: w1 * (1.0 + sign * part(words, flex.spaces)),
            letter: l1 + sign * part(letters, flex.gaps),
            glyph: g1 * (1.0 + sign * part(glyphs, flex.glyphs)),
            stretched: stretch,
            over,
        }
    }

    /// The single-line composer's cost of the fill in paragraph style `ps`: how far each spacing
    /// moves from its desired value (word spacing and glyph scaling as fractions of it, letter
    /// spacing as a fraction of the space), weighted, shrinking dearer than stretching; ten times
    /// more past a range.
    pub(super) fn cost(&self, ps: &ParagraphStyle) -> f64 {
        let (w1, l1, g1) = (
            f64::from(ps.word_spacing[1]),
            f64::from(ps.letter_spacing[1]),
            f64::from(ps.glyph_scaling[1]),
        );
        let ratio = |v: f64, desired: f64| {
            if desired > 0.0 {
                v / desired - 1.0
            } else {
                0.0
            }
        };
        let (word, letter, glyph) = (
            ratio(self.word, w1),
            self.letter - l1,
            ratio(self.glyph, g1),
        );
        let (a, b, c) = if self.stretched {
            (100.0 / 51.0, 150.0, 200.0 / 133.0)
        } else {
            (150.0 / 49.0, 200.0, 3.75)
        };
        let cost = word.abs() * a + letter.abs() * b + glyph.abs() * c;
        if self.over { cost * 10.0 } else { cost }
    }

    /// Paragraph style `ps` with this fill as its desired spacing.
    pub(super) fn style(&self, ps: &ParagraphStyle) -> ParagraphStyle {
        let mut style = ps.clone();
        style.word_spacing[1] = self.word as f32;
        style.letter_spacing[1] = self.letter as f32;
        style.glyph_scaling[1] = self.glyph as f32;
        style
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flex(spaces: f64, gaps: f64, glyphs: f64) -> Flex {
        Flex {
            spaces,
            gaps,
            glyphs,
            ..Default::default()
        }
    }

    #[test]
    fn word_spaces_take_the_slack_first() {
        let ps = ParagraphStyle::default();
        // 6 spaces of 4.17 px, 3.17 px of slack: each space 13 % wider.
        let fill = Fill::new(flex(25.0, 200.0, 250.0), 3.17, &ps);
        assert!((fill.word - (1.0 + 3.17 / 25.0)).abs() < 1e-6);
        assert_eq!((fill.letter, fill.glyph, fill.over), (0.0, 1.0, false));
        // Shrinking, toward the minimum of 80 %.
        let fill = Fill::new(flex(25.0, 200.0, 250.0), -4.0, &ps);
        assert!((fill.word - 0.84).abs() < 1e-6 && !fill.over);
    }

    #[test]
    fn letters_and_glyphs_share_once_word_spaces_are_full() {
        let ps = ParagraphStyle {
            letter_spacing: [0.0, 0.0, 0.1],
            glyph_scaling: [1.0, 1.0, 1.02],
            ..Default::default()
        };
        // Rooms: words 25 × 0.33 = 8.25, letters 200 × 0.1 = 20, glyphs 250 × 0.02 = 5.
        let fill = Fill::new(flex(25.0, 200.0, 250.0), 8.25 + 12.5, &ps);
        assert!((fill.word - 1.33).abs() < 1e-6);
        assert!((fill.letter - 0.05).abs() < 1e-6 && (fill.glyph - 1.01).abs() < 1e-6);
    }

    #[test]
    fn past_every_range_word_spaces_take_the_rest_and_lines_without_spaces_their_gaps() {
        let ps = ParagraphStyle::default();
        let fill = Fill::new(flex(25.0, 200.0, 250.0), 50.0, &ps);
        assert!((fill.word - 3.0).abs() < 1e-6 && fill.over);
        // A Chinese line: the gaps between characters.
        let fill = Fill::new(flex(0.0, 100.0, 300.0), 10.0, &ps);
        assert!((fill.letter - 0.1).abs() < 1e-6 && fill.word == 1.0);
        // A word space keeps a fifth of its width.
        let fill = Fill::new(flex(25.0, 200.0, 250.0), -30.0, &ps);
        assert!((fill.word - 0.2).abs() < 1e-6 && fill.letter < 0.0);
    }

    #[test]
    fn past_every_range_glyphs_stretch_up_to_twice_their_room() {
        let ps = ParagraphStyle {
            glyph_scaling: [0.95, 1.0, 1.05],
            ..Default::default()
        };
        // Rooms: words 25 × 0.33 = 8.25, glyphs 200 × 0.05 = 10. Past both, the glyphs take
        // the next 10 pixels too, then word spaces the rest.
        let fill = |slack| Fill::new(flex(25.0, 0.0, 200.0), slack, &ps);
        assert!((fill(8.25 + 15.0).glyph - 1.075).abs() < 1e-6);
        let far = fill(8.25 + 30.0);
        assert!((far.glyph - 1.1).abs() < 1e-6 && (far.word - (1.0 + 18.25 / 25.0)).abs() < 1e-6);
        // Shrinking, they stay at their limit.
        assert!((fill(-30.0).glyph - 0.95).abs() < 1e-6);
    }

    #[test]
    fn shrinking_costs_more_than_stretching_as_much() {
        let ps = ParagraphStyle::default();
        let stretched = Fill::new(flex(25.0, 200.0, 250.0), 2.0, &ps).cost(&ps);
        let shrunk = Fill::new(flex(25.0, 200.0, 250.0), -2.0, &ps).cost(&ps);
        assert!(shrunk > stretched, "{shrunk} {stretched}");
    }
}
