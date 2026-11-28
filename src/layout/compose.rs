//! The every-line composer: a paragraph's line breaks chosen together, as Knuth and Plass's
//! algorithm chooses TeX's, for the smallest sum of the lines' demerits.
//!
//! A line may end at each place a line may break (see [`breaks::may_break`]) and at each
//! hyphenation point of a word the paragraph's settings allow (see `hyphen.rs`). Each line's
//! demerits are the square of its cost and its penalty, so one bad line weighs more than several
//! slightly uneven ones:
//!
//! * **Cost.** A line costs nothing while its slack, the room left between its text and its
//!   edge, is no more than its word spaces may shrink, unless it ends with a hyphen. Past that,
//!   a ragged line costs one and a half times its slack; a justified one half its slack, plus
//!   what it stretches past the word spacing's maximum. A justified line costs nothing shrunk
//!   within its spacings' ranges, and 9 for each pixel it shrinks past them. The paragraph's last
//!   line costs nothing unless it is justified.
//! * **Fit.** A justified line fits when its text does shrunk twice as far as its ranges allow,
//!   a word space keeping a fifth of its width (see [`Flex::shrink_twice`]). A ragged line may
//!   run past its room by 1.45 % of its length, and is then squeezed to it; the paragraph's last
//!   line, unless justified with [`Alignment::JustifyAll`], must fit as it is.
//! * **Penalty.** A hyphen costs 32.5 pixels, twice that in the paragraph's last word. Where no
//!   line may end without a hyphen, one may end before the character that doesn't fit, at a
//!   penalty above any line's cost.
//!
//! The breaks are the cheapest path from the paragraph's start to its end through the places a
//! line may end; with a limit of hyphens in a row, each place is reached once per number of
//! hyphens before it. Equal paths keep the one found first, the one with the earlier break.
//!
//! [`breaks::may_break`]: super::breaks::may_break
//! [`Alignment::JustifyAll`]: super::Alignment::JustifyAll

use std::collections::{BTreeMap, HashMap};

use super::justify::Flex;
use super::{FIT_SLACK, Measure, ParagraphStyle};

/// How far a ragged line may run past its room, a share of its length: it is squeezed to fit.
const RAGGED_SQUEEZE: f64 = 0.0145;

/// What each pixel a justified line shrinks past its spacings' minimums costs.
const TIGHT: f64 = 9.0;

/// A hyphen's penalty, in pixels.
const HYPHEN_PENALTY: f64 = 32.5;

/// How many times more a hyphen costs in the paragraph's last word.
const LAST_WORD_HYPHEN: f64 = 2.0;

/// The penalty of a line that ends where it can't break, in pixels: more than any line's cost.
const FORCED_PENALTY: f64 = 1e6;

/// A hyphenation point of a paragraph.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Hyphen {
    /// The hyphen's width, in pixels.
    pub(super) width: f64,
    /// Whether the word is the paragraph's last.
    pub(super) last_word: bool,
}

/// A paragraph to break into lines: its characters' rooms, set on one line, and where its lines
/// may end.
pub(super) struct Paragraph<'a> {
    /// The rooms of its characters (see [`Measure`]), in the order of the text.
    pub(super) measures: &'a [Measure],
    /// For each character, whether it is a breaking space, which hangs at a line's end.
    pub(super) blank: &'a [bool],
    /// For each character, whether a line may end before it without a hyphen.
    pub(super) breaks: &'a [bool],
    /// The hyphenation points: for each character, whether a line may end before it with a
    /// hyphen.
    pub(super) hyphens: &'a HashMap<usize, Hyphen>,
    /// The room of its first line and of the others, in pixels.
    pub(super) rooms: (f64, f64),
    /// Whether its lines are justified, and whether its last line is too.
    pub(super) justified: bool,
    pub(super) end_justified: bool,
    /// The most lines in a row that may end with a hyphen.
    pub(super) most_hyphens: u32,
}

/// A line a paragraph may have: where it ends, whether with a hyphen, and its demerits.
#[derive(Clone, Copy, Debug)]
struct Candidate {
    end: usize,
    hyphenated: bool,
    demerits: f64,
}

/// The cheapest way found to reach a place where a line may end: its demerits, and the place the
/// line that ends there starts at, with the hyphens in a row there.
#[derive(Clone, Copy, Debug)]
struct Node {
    demerits: f64,
    hyphenated: bool,
    previous: Option<(usize, u32)>,
}

impl Paragraph<'_> {
    /// Where its lines end, in order, and whether each ends with a hyphen; the last ends at the
    /// paragraph's end. `None` when no way of breaking it fits: a character is wider than a line.
    pub(super) fn compose(&self, ps: &ParagraphStyle) -> Option<Vec<(usize, bool)>> {
        let len = self.blank.len();
        let mut nodes: BTreeMap<(usize, u32), Node> = BTreeMap::new();
        let start = Node {
            demerits: 0.0,
            hyphenated: false,
            previous: None,
        };
        nodes.insert((0, 0), start);
        let mut lines: HashMap<usize, Vec<Candidate>> = HashMap::new();
        let mut next = (0, 0);
        while let Some((&key, &node)) = nodes.range(next..).next() {
            next = (key.0, key.1 + 1);
            if key.0 == len {
                continue;
            }
            let candidates = lines
                .entry(key.0)
                .or_insert_with(|| self.lines_from(key.0, ps));
            for c in candidates.iter() {
                let in_a_row = if c.hyphenated { key.1 + 1 } else { 0 };
                if in_a_row > self.most_hyphens {
                    continue;
                }
                // Without a limit, how many hyphens in a row doesn't matter.
                let in_a_row = if self.most_hyphens == u32::MAX {
                    0
                } else {
                    in_a_row
                };
                let demerits = node.demerits + c.demerits;
                let better = nodes
                    .get(&(c.end, in_a_row))
                    .is_none_or(|n| demerits < n.demerits);
                if better {
                    let node = Node {
                        demerits,
                        hyphenated: c.hyphenated,
                        previous: Some(key),
                    };
                    nodes.insert((c.end, in_a_row), node);
                }
            }
        }
        let mut best = None;
        for (key, node) in nodes.range((len, 0)..) {
            if best.is_none_or(|(_, d)| node.demerits < d) {
                best = Some((*key, node.demerits));
            }
        }
        let (mut key, _) = best?;
        let mut ends = Vec::new();
        while let Some(node) = nodes.get(&key) {
            let Some(previous) = node.previous else {
                break;
            };
            ends.push((key.0, node.hyphenated));
            key = previous;
        }
        ends.reverse();
        Some(ends)
    }

    /// The lines that may start at character `start`, with their demerits: none when its first
    /// character doesn't fit.
    fn lines_from(&self, start: usize, ps: &ParagraphStyle) -> Vec<Candidate> {
        let len = self.blank.len();
        let room = if start == 0 {
            self.rooms.0
        } else {
            self.rooms.1
        };
        let mut out = Vec::new();
        let from = self.measures.partition_point(|m| m.index < start);
        if let Some(m) = self.measures.get(from) {
            if !self.blank[m.index] && m.width > room + FIT_SLACK {
                return out;
            }
        }
        let line = |end: usize, text: f64, flex: Flex, hyphen: Option<Hyphen>, forced: bool| {
            let cost = self.cost(room, text, flex, hyphen.is_some(), end == len, ps)?;
            let penalty = match hyphen {
                Some(h) if h.last_word => HYPHEN_PENALTY * LAST_WORD_HYPHEN,
                Some(_) => HYPHEN_PENALTY,
                None if forced => FORCED_PENALTY,
                None => 0.0,
            };
            Some(Candidate {
                end,
                hyphenated: hyphen.is_some(),
                demerits: (cost + penalty).powi(2),
            })
        };
        // The line's width, where its text ends, and the flex of its text, as each character
        // is added; then where the line stops fitting, shrunk and as it is.
        let (mut width, mut text_end) = (0.0, 0.0);
        let (mut flex, mut text_flex) = (Flex::default(), Flex::default());
        let (mut over, mut unshrunk) = (None, None);
        for m in &self.measures[from..] {
            let i = m.index;
            if i > start {
                if let Some(&h) = self.hyphens.get(&i) {
                    out.extend(line(i, text_end + h.width, text_flex, Some(h), false));
                } else if self.breaks[i] {
                    out.extend(line(i, text_end, text_flex, None, false));
                }
            }
            if !self.blank[i] {
                let mut with = flex;
                with.push(m);
                if i > start {
                    if width + m.width > room + FIT_SLACK && unshrunk.is_none() {
                        unshrunk = Some((i, text_end, text_flex));
                    }
                    let give = if self.justified {
                        with.shrink_twice(ps)
                    } else {
                        (width + m.width) * RAGGED_SQUEEZE
                    };
                    if width + m.width - give > room + FIT_SLACK {
                        over = Some((i, text_end, text_flex));
                        break;
                    }
                }
                (text_end, text_flex) = (width + m.width, with);
            }
            flex.push(m);
            width += m.width + m.after;
        }
        if over.is_none() {
            out.extend(line(len, text_end, text_flex, None, false));
        }
        // No place to end without a hyphen fits: the line may end before the character that
        // doesn't fit.
        if !out.iter().any(|c| !c.hyphenated) {
            if let Some((i, text, flex)) = over.or(unshrunk) {
                out.extend(line(i, text, flex, None, true));
            }
        }
        out
    }

    /// The cost of a line in a room `room` pixels long whose text is `text` pixels long, of
    /// `flex`, ending with a hyphen or not, the paragraph's last or not; `None` when it doesn't
    /// fit (see the module's doc).
    fn cost(
        &self,
        room: f64,
        text: f64,
        flex: Flex,
        hyphenated: bool,
        last: bool,
        ps: &ParagraphStyle,
    ) -> Option<f64> {
        let justify = self.justified && (!last || self.end_justified);
        let slack = room - text;
        // A ragged line may run over by a share of its length, the paragraph's last not at all.
        let most = match (justify, last) {
            (true, _) => flex.shrink_twice(ps),
            (false, false) => text * RAGGED_SQUEEZE,
            (false, true) => 0.0,
        };
        if -slack > most + FIT_SLACK {
            return None;
        }
        if last && !justify {
            return Some(0.0);
        }
        let (shrink, stretch) = flex.word_rooms(ps);
        Some(match (slack >= 0.0, justify) {
            (true, _) if !hyphenated && slack <= shrink => 0.0,
            (true, true) => slack / 2.0 + (slack - stretch).max(0.0),
            (true, false) => 1.5 * slack,
            (false, true) => TIGHT * (-slack - flex.shrink(ps)).max(0.0),
            (false, false) => 0.0,
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::{Alignment, Kind};
    use super::*;

    /// The rooms of `text`: letters 10 pixels long, spaces 5, the letter spacing unit 5.
    fn measures(text: &str) -> Vec<Measure> {
        let mut out = Vec::new();
        let mut start = 0.0;
        for (index, c) in text.chars().enumerate() {
            let (width, kind) = if c == ' ' {
                (5.0, Kind::Space)
            } else {
                (10.0, Kind::Other)
            };
            out.push(Measure {
                index,
                start,
                width,
                after: 0.0,
                kind,
                advance: width,
                unit: 5.0,
            });
            start += width;
        }
        out
    }

    /// The lines of `text` in a room `room` pixels long, with hyphenation points `hyphens` (a
    /// 5-pixel hyphen), in paragraph style `ps`.
    fn composed(text: &str, room: f64, hyphens: &[usize], ps: &ParagraphStyle) -> Vec<String> {
        let chars: Vec<char> = text.chars().collect();
        let measures = measures(text);
        let blank: Vec<bool> = chars.iter().map(|&c| c == ' ').collect();
        let breaks: Vec<bool> = (0..chars.len())
            .map(|i| i > 0 && blank[i - 1] && !blank[i])
            .collect();
        let hyphens = hyphens
            .iter()
            .map(|&i| {
                let hyphen = Hyphen {
                    width: 5.0,
                    last_word: false,
                };
                (i, hyphen)
            })
            .collect();
        let paragraph = Paragraph {
            measures: &measures,
            blank: &blank,
            breaks: &breaks,
            hyphens: &hyphens,
            rooms: (room, room),
            justified: ps.alignment.justified(),
            end_justified: ps.alignment == Alignment::JustifyAll,
            most_hyphens: ps.hyphenation.most_in_a_row(),
        };
        let mut start = 0;
        let mut out = Vec::new();
        for (end, hyphenated) in paragraph.compose(ps).unwrap() {
            let line: String = chars[start..end].iter().collect();
            let line = line.trim_end().to_string();
            out.push(if hyphenated { line + "-" } else { line });
            start = end;
        }
        out
    }

    #[test]
    fn a_shorter_first_line_spares_a_loose_second_one() {
        // Taking "ccc" on the first line would leave "dddddd" alone on the second, 40 pixels
        // short: two lines 35 and 5 pixels short cost less.
        let ps = ParagraphStyle::default();
        let lines = composed("aaa bbb ccc dddddd eeeeee f", 100.0, &[], &ps);
        assert_eq!(lines, ["aaa bbb", "ccc dddddd", "eeeeee f"]);
    }

    #[test]
    fn a_hyphen_is_taken_when_it_saves_more_than_its_penalty() {
        let ps = ParagraphStyle::default();
        // 30 pixels short without it: 45 for 32.5.
        let lines = composed("aaaaaaa bbbbbbbbbb", 100.0, &[10], &ps);
        assert_eq!(lines, ["aaaaaaa bb-", "bbbbbbbb"]);
        // 20 pixels short: 30 for 32.5.
        let lines = composed("aaaaaaaa bbbbbbbbbb", 100.0, &[10], &ps);
        assert_eq!(lines, ["aaaaaaaa", "bbbbbbbbbb"]);
    }

    #[test]
    fn hyphens_in_a_row_stay_within_the_limit() {
        let text = "b".repeat(30);
        let points = [9, 18, 27];
        let free = composed(&text, 100.0, &points, &ParagraphStyle::default());
        assert_eq!(free.iter().filter(|l| l.ends_with('-')).count(), 3);
        let mut ps = ParagraphStyle::default();
        ps.hyphenation.limit = 2;
        let limited = composed(&text, 100.0, &points, &ps);
        assert_eq!(limited.iter().filter(|l| l.ends_with('-')).count(), 2);
    }

    #[test]
    fn a_justified_line_shrinks_its_word_spaces_twice_their_range_a_ragged_one_a_little() {
        let ps = ParagraphStyle {
            alignment: Alignment::JustifyLeft,
            ..Default::default()
        };
        // A first line 125 pixels long with 3 spaces of 5, which may give 3 pixels within their
        // range and 6 at most: 4.5 pixels over.
        let lines = composed("aaa aa aa aaaa b", 120.5, &[], &ps);
        assert_eq!(lines[0], "aaa aa aa aaaa");
        // 6.5 pixels over.
        let lines = composed("aaa aa aa aaaa b", 118.5, &[], &ps);
        assert_eq!(lines[0], "aaa aa aa");
        // Ragged, the line may run over by 1.45 % of its length (1.81 pixels), not more.
        let ragged = ParagraphStyle::default();
        let lines = composed("aaa aa aa aaaa b", 123.5, &[], &ragged);
        assert_eq!(lines[0], "aaa aa aa aaaa");
        let lines = composed("aaa aa aa aaaa b", 123.0, &[], &ragged);
        assert_eq!(lines[0], "aaa aa aa");
    }

    #[test]
    fn a_justified_line_shrinks_past_its_range_while_a_looser_one_costs_more() {
        let ps = ParagraphStyle {
            alignment: Alignment::JustifyLeft,
            ..Default::default()
        };
        // A first line 145 pixels long whose 3 spaces may give 3 pixels within their range: 0.5
        // pixels past it cost 4.5, against 13.9 for the line without its last word.
        let lines = composed("aaaa aaaa aaaa a b", 141.5, &[], &ps);
        assert_eq!(lines[0], "aaaa aaaa aaaa a");
        // 2 pixels past it cost 18, against 11.7.
        let lines = composed("aaaa aaaa aaaa a b", 140.0, &[], &ps);
        assert_eq!(lines[0], "aaaa aaaa aaaa");
    }

    #[test]
    fn a_word_wider_than_the_line_breaks_between_its_characters() {
        let lines = composed("aa bbbbbbbbbbbb c", 100.0, &[], &ParagraphStyle::default());
        assert_eq!(lines, ["aa", "bbbbbbbbbb", "bb c"]);
    }
}
