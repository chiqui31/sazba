//! The every-line composer: a paragraph's line breaks chosen together, as Knuth and Plass's
//! algorithm chooses TeX's. A line may end at each place a line may break (see
//! [`breaks::may_break`]) and at each hyphenation point the paragraph's settings allow (see
//! `hyphen.rs`, which only finds those points). Which lines ending there fit, and what each
//! costs, is decided here. The breaks are the path through those places with the smallest sum of
//! demerits, each line's being the square of its cost plus its penalty, so one bad line weighs
//! more than several slightly uneven ones. Equal paths keep the earlier break.
//!
//! A line's slack is the room left between its text and its edge; a line whose text runs past
//! its edge has none. Its shrink is what its word spaces may give, down to the word spacing's
//! minimum.
//!
//! **Ragged lines.**
//!
//! * A line with slack costs nothing up to its shrink, unless it ends with a hyphen; otherwise,
//!   1.5 per pixel of slack, or 2.5 in a line without word spaces in a Chinese, Japanese or
//!   Korean paragraph (see below).
//! * A line whose text, at full size, is wider than its room fits when it runs past by no more
//!   than 2 % of that width; a break that leaves it running further isn't taken. It costs 20 for
//!   each percent of that width it runs past, however it is then made to fit. A Chinese,
//!   Japanese or Korean paragraph is broken otherwise (see below).
//! * Such a line is made to fit in one of two ways, its cutoff deciding (see [`squeeze`]). Run
//!   past by no more than its cutoff, it is squeezed: its word spaces shrink evenly by what it
//!   runs past, or in a line without word spaces (Chinese, Japanese) the gaps between its
//!   characters; its glyphs stay at full size. Further, the whole paragraph is set at 98 %,
//!   glyphs and spaces alike.
//! * The cutoff depends on the line alone, not on how far it runs past: 4 % of the font's space
//!   for each gap between two glyphs of a word (a ligature is one glyph). It is only counted from
//!   those gaps: a line with word spaces shrinks its spaces, not them. When it is more than 2 %
//!   of the line's width, the largest of three quarters, half or a quarter of it that isn't.
//! * In vertical type, 98 % narrows the glyphs across the column only, so a column that runs
//!   past its edge is squeezed along it, set at 98 % or not.
//! * The paragraph's last line costs nothing while it fits and may run past as any other line
//!   may, but the paragraph's only line is squeezed, never set at 98 %.
//!
//! **Chinese, Japanese and Korean.** A ragged paragraph more than half of whose characters,
//! whitespace left out, are Chinese, Japanese or Korean is a Chinese, Japanese or Korean
//! paragraph. It is broken three times, each line fitting its room: at full size, and for rooms
//! 2 % longer and 1 % shorter, as if set at 98 % and at 101 %.
//!
//! * Broken at 98 %, it is set with those lines when their demerits, times 1.08, are less than
//!   at full size. A line that runs past its edge at full size is then squeezed, or sets the
//!   paragraph at 98 %, as a ragged line that runs past is.
//! * Else, broken at 101 %, it is set with those lines at 101 %, glyphs and spaces, when they
//!   cost less counted at the width they are drawn (their demerits times 1.01 squared); in
//!   vertical type, glyphs widened across the column.
//! * When no way of breaking it fits at full size or at 98 %, its lines run past their edges as
//!   another paragraph's do.
//!
//! **Shapes.** In a shape, a line also depends on which of the paragraph's slots it takes (see
//! `area.rs`): the next one, or when nothing fits it, the next one that something fits, at no cost.
//! When nothing fits any slot left, the line takes the first that a character fits, and ends where
//! it can't break. A ragged paragraph of one word doesn't run past its slot.
//!
//! **Justified lines.**
//!
//! * A line with slack costs nothing up to its shrink, unless it ends with a hyphen; otherwise,
//!   half its slack, plus what it stretches past the word spacing's maximum.
//! * A line may shrink twice as far as its spacing ranges allow, a word space keeping a fifth of
//!   its width (see [`Flex::shrink_twice`]). Within the ranges it costs nothing; past them, 9 per
//!   pixel.
//! * A line without word spaces (Chinese, Japanese) may also run past its edge by its cutoff
//!   (see [`squeeze`]), the gaps between its characters shrinking evenly; it costs 10 for each
//!   percent of its width it runs past. Not with a mojikumi set.
//! * The paragraph's last line is set ragged, unless it is justified with
//!   [`Alignment::JustifyAll`]; it runs past as a ragged line does, but is squeezed, never set at
//!   98 %, since a justified paragraph never is.
//!
//! **Kinsoku.** A line that takes in a character its kinsoku set keeps off the next line's start
//! may lose what it runs past its room from the space its mojikumi set puts around its marks
//! (see [`Aki`](super::japanese::Aki)), at 1.5 per pixel lost; in a ragged paragraph, at any of
//! its scales.
//!
//! **Tabs.** A line with a tab is weighed as if it were only what follows its last tab, in the
//! room left past that tab's stop. Justified, it may shrink to the word spacing's minimum at no
//! cost, then by 2 % of that text's width, at 10 for each percent. A line that ends with a tab
//! doesn't shrink.
//!
//! **Penalties.** A hyphen costs 32.5 pixels, twice that in the paragraph's last word; with a
//! limit of hyphens in a row, each place a line may end is reached once per number of hyphens
//! before it. Where no line may end without a hyphen, one may end before the character that
//! doesn't fit, at a penalty above any line's cost, but not between two characters set in No
//! Break.
//!
//! **Lines shown.** A paragraph whose box shows only some of its lines is broken for those lines
//! alone: the cheapest path through that many lines, or fewer that reach its end. Its last shown
//! line costs as any other; the text after it is hidden.
//!
//! [`breaks::may_break`]: super::breaks::may_break
//! [`Alignment::JustifyAll`]: super::Alignment::JustifyAll

use std::collections::{BTreeMap, HashMap};

use super::justify::Flex;
use super::{FIT_SLACK, Kind, Measure, ParagraphStyle, Room, Tabs};

/// The scale a ragged paragraph is set at, glyphs and spaces, when one of its lines runs past its
/// edge further than it may be squeezed.
pub(super) const NARROWED: f64 = 0.98;

/// The scale a ragged paragraph of Chinese, Japanese or Korean characters is set at when its
/// lines fit so for less.
pub(super) const WIDENED: f64 = 1.01;

/// What the demerits of a ragged paragraph of Chinese, Japanese or Korean characters broken at
/// 98 % are multiplied by before they are compared with its demerits at 100 %.
const NARROWED_PREFERENCE: f64 = 1.08;

/// How far a ragged line may be squeezed for each gap between two glyphs of a word, a share of
/// the letter spacing unit, the font's space.
const SQUEEZE_PER_GAP: f64 = 0.04;

/// What a ragged line that runs past its edge costs for each percent of its width it runs past.
const RUN_OVER: f64 = 20.0;

/// What each pixel of slack costs a ragged line past what its word spaces may shrink.
const RAGGED_SLACK: f64 = 1.5;

/// What each pixel of slack costs a line without word spaces in a ragged paragraph mostly of
/// Chinese, Japanese or Korean characters.
const SPACELESS_SLACK: f64 = 2.5;

/// What each pixel a justified line shrinks past its spacings' minimums costs.
const TIGHT: f64 = 9.0;

/// What a justified line with a tab or without word spaces that runs past its edge costs for each
/// percent of its width it runs past.
const SPACELESS_RUN_OVER: f64 = 10.0;

/// What a line costs for each pixel it loses of the rooms its mojikumi set gives, to take in a
/// character its kinsoku set keeps off the next line's start.
const PUSHED_IN: f64 = 1.5;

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
    /// For each character, whether No Break keeps it on the line of the one before it: a line
    /// is never cut there, even when it can't end elsewhere.
    pub(super) kept: &'a [bool],
    /// For each character, whether it may hang past the end of the line it ends (see
    /// [`Burasagari`](crate::Burasagari)): it needs no room there, and the line's text is
    /// measured to its start.
    pub(super) hanging: &'a [bool],
    /// For each character, whether a line that ends with it takes it in, its kinsoku set keeping
    /// it off the next line's start (see [`pushes_in`](super::pushes_in)): that line may lose the
    /// rooms its mojikumi set gives, before that character first (see
    /// [`Aki`](super::japanese::Aki)).
    pub(super) pushed: &'a [bool],
    /// Whether it has a mojikumi set: its justified lines don't run past their edges.
    pub(super) mojikumi: bool,
    /// The hyphenation points: for each character, whether a line may end before it with a
    /// hyphen.
    pub(super) hyphens: &'a HashMap<usize, Hyphen>,
    /// How long its lines are and their tab stops, the last room for every line after it: one room
    /// in a box; in a shape, its slots' (see `area.rs`), then the longest's for the lines past
    /// them.
    pub(super) rooms: &'a [Room],
    /// What the indents take from its first line and from the others, in pixels.
    pub(super) indents: (f64, f64),
    /// What its end indent takes of them: tab stops don't count it.
    pub(super) end_indent: f64,
    /// Whether its lines are justified, and whether its last line is too.
    pub(super) justified: bool,
    pub(super) end_justified: bool,
    /// The most lines in a row that may end with a hyphen.
    pub(super) most_hyphens: u32,
    /// The most lines it may have: as many as its box shows.
    pub(super) most_lines: Option<usize>,
    /// Whether it is a ragged paragraph mostly of Chinese, Japanese or Korean characters: it may
    /// be set at [`WIDENED`], and the slack of its lines without word spaces costs
    /// [`SPACELESS_SLACK`].
    pub(super) widenable: bool,
}

/// A paragraph's lines: where each ends, whether with a hyphen, and the length it takes (see
/// [`Paragraph::rooms`]); and the scale the paragraph is set at: [`NARROWED`], [`WIDENED`] or 1.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Composed {
    pub(super) ends: Vec<(usize, bool, usize)>,
    pub(super) scale: f64,
    /// The lines' demerits.
    demerits: f64,
}

/// A line a paragraph may have: where it ends, whether with a hyphen, its demerits, whether it
/// fits only narrowed, and whether it ends where it can't break.
#[derive(Clone, Copy, Debug)]
struct Candidate {
    end: usize,
    hyphenated: bool,
    demerits: f64,
    narrowed: bool,
    forced: bool,
}

/// The cheapest way found to reach a place where a line may end: its demerits, and the place the
/// line that ends there starts at, with the hyphens in a row there and the lengths taken before
/// it; and the length that line takes.
#[derive(Clone, Copy, Debug)]
struct Node {
    demerits: f64,
    hyphenated: bool,
    narrowed: bool,
    length: usize,
    previous: Option<(usize, u32, usize)>,
}

/// The text of a line, without the spaces and tabs it ends with.
#[derive(Clone, Copy, Debug, Default)]
struct Text {
    /// Where it ends, in pixels from the line's start.
    end: f64,
    /// Where the last tab in it ends, if it has one: only what follows is spread or shrunk.
    after_tab: Option<f64>,
    /// Whether a tab comes after it on the line.
    tab_after: bool,
    /// The flex of what follows its last tab.
    flex: Flex,
    /// How many pixels it loses of the rooms its mojikumi set gives.
    lost: f64,
}

impl Text {
    /// How long what follows its last tab is.
    fn width(&self) -> f64 {
        self.end - self.after_tab.unwrap_or(0.0)
    }
}

impl Paragraph<'_> {
    /// Its lines, in order; the last ends at the paragraph's end, or where the most lines it may
    /// have end. `None` when no way of breaking it fits: a character is wider than a line, or
    /// characters kept together by No Break are.
    pub(super) fn compose(&self, ps: &ParagraphStyle) -> Option<Composed> {
        if !self.widenable {
            return self.compose_in(None, ps);
        }
        // Broken at 100 %, 98 % and 101 %, its lines fitting their rooms at that scale.
        let at = |scale: f64| self.compose_in(Some(scale), ps);
        let full = at(1.0);
        let narrowed = at(NARROWED).filter(|n| {
            full.as_ref()
                .is_none_or(|f| n.demerits * NARROWED_PREFERENCE < f.demerits)
        });
        // Its lines that run past their rooms at full size are squeezed, or set it at 98 %.
        if narrowed.is_some() {
            return narrowed;
        }
        // No way of breaking it fits at either scale: its lines run past as other paragraphs'.
        let Some(full) = full else {
            return self.compose_in(None, ps);
        };
        let widened = at(WIDENED).filter(|w| w.demerits * WIDENED * WIDENED < full.demerits);
        Some(widened.map_or(full, |w| Composed {
            scale: WIDENED,
            ..w
        }))
    }

    /// Its lines as [`Paragraph::compose`] breaks them: at `scale`, its rooms divided by it, each
    /// line fitting its room; else at 100 % or narrowed, lines running past theirs.
    ///
    /// A line takes the next length; in a shape, when nothing fits there, the next slot something
    /// fits, else the first that a character fits. When none does, the text ends there.
    fn compose_in(&self, scale: Option<f64>, ps: &ParagraphStyle) -> Option<Composed> {
        let len = self.blank.len();
        let mut nodes: BTreeMap<(usize, u32, usize), Node> = BTreeMap::new();
        let start = Node {
            demerits: 0.0,
            hyphenated: false,
            narrowed: false,
            length: 0,
            previous: None,
        };
        nodes.insert((0, 0, 0), start);
        // In a shape, how many slots it has, the lengths before the last one; 0 in a box.
        let last = self.rooms.len().saturating_sub(1);
        let mut lines: HashMap<(usize, u64, u64), Vec<Candidate>> = HashMap::new();
        let mut next = (0, 0, 0);
        // Whether a node holds as many lines as the paragraph may have.
        let full = |key: (usize, u32, usize)| self.most_lines == Some(key.2);
        while let Some((&key, &node)) = nodes.range(next..).next() {
            next = (key.0, key.1, key.2 + 1);
            if key.0 == len || full(key) {
                continue;
            }
            let indent = if key.0 == 0 {
                self.indents.0
            } else {
                self.indents.1
            };
            // A line may end with a hyphen when no more lines before it do than allowed.
            let in_a_row = |c: &Candidate| if c.hyphenated { key.1 + 1 } else { 0 };
            // The lines it may be in a length, those with too many hyphens in a row left out.
            let mut lines_in = |length: usize| -> Vec<Candidate> {
                let Some(&Room { length, tabs }) = self.rooms.get(length.min(last)) else {
                    return Vec::new();
                };
                let scaled = scale.unwrap_or(1.0);
                let room = (length - indent) / scaled;
                let tabs = tabs.moved(indent - self.end_indent);
                (lines.entry((key.0, room.to_bits(), tabs.before.to_bits())))
                    .or_insert_with(|| self.lines_from(key.0, (room, tabs), scale, ps))
                    .iter()
                    .filter(|&c| in_a_row(c) <= self.most_hyphens)
                    .copied()
                    .collect()
            };
            // The length it takes, and its lines there: in a shape, a slot that something fits,
            // else the first that a character fits, else the length past them all.
            let mut taken = None;
            for length in key.2..last {
                let found = lines_in(length);
                if found.iter().any(|c| !c.forced) {
                    taken = Some((length, found));
                    break;
                }
                if taken.is_none() && !found.is_empty() {
                    taken = Some((length, found));
                }
            }
            let (length, candidates) = match (taken, self.most_lines) {
                (Some(taken), _) => taken,
                (None, Some(most)) if last > 0 => {
                    // The text ends here.
                    let end = Node {
                        hyphenated: false,
                        narrowed: false,
                        length: most,
                        previous: Some(key),
                        ..node
                    };
                    let key = (key.0, key.1, most);
                    if nodes.get(&key).is_none_or(|n| end.demerits < n.demerits) {
                        nodes.insert(key, end);
                    }
                    continue;
                }
                (None, _) => {
                    let length = key.2.max(last);
                    (length, lines_in(length))
                }
            };
            // Without a limit, how many lines there are past the last length doesn't matter.
            let after = match self.most_lines {
                Some(_) => length + 1,
                None => (length + 1).min(last),
            };
            for c in &candidates {
                // Without a limit, how many hyphens in a row doesn't matter.
                let in_a_row = if self.most_hyphens == u32::MAX {
                    0
                } else {
                    in_a_row(c)
                };
                let key_after = (c.end, in_a_row, after);
                let demerits = node.demerits + c.demerits;
                if (nodes.get(&key_after)).is_none_or(|n| demerits < n.demerits) {
                    let node = Node {
                        demerits,
                        hyphenated: c.hyphenated,
                        narrowed: c.narrowed,
                        length,
                        previous: Some(key),
                    };
                    nodes.insert(key_after, node);
                }
            }
        }
        let mut best = None;
        let ends = nodes.iter().filter(|&(&key, _)| key.0 == len || full(key));
        for (key, node) in ends {
            if best.is_none_or(|(_, d)| node.demerits < d) {
                best = Some((*key, node.demerits));
            }
        }
        let (mut key, demerits) = best?;
        let mut ends = Vec::new();
        let mut narrowed = false;
        while let Some(node) = nodes.get(&key) {
            let Some(previous) = node.previous else {
                break;
            };
            // Where the text ends early, no line ends.
            if previous.0 < key.0 {
                ends.push((key.0, node.hyphenated, node.length));
            }
            narrowed |= node.narrowed;
            key = previous;
        }
        ends.reverse();
        let scale = if narrowed { NARROWED } else { 1.0 };
        Some(Composed {
            ends,
            scale,
            demerits,
        })
    }

    /// The lines that may start at character `start`, with their demerits, in a room `room` pixels
    /// long with tab stops `tabs`, at `scale` (see [`Paragraph::compose_in`]): none when its first
    /// character, or the characters No Break keeps with it, don't fit.
    fn lines_from(
        &self,
        start: usize,
        (room, tabs): (f64, Tabs),
        scale: Option<f64>,
        ps: &ParagraphStyle,
    ) -> Vec<Candidate> {
        let len = self.blank.len();
        let mut out = Vec::new();
        let from = self.measures.partition_point(|m| m.index < start);
        if let Some(m) = self.measures.get(from) {
            if !self.blank[m.index] && m.width > room + FIT_SLACK {
                return out;
            }
        }
        // A line that takes in a character its kinsoku set keeps off the next line's start loses
        // `lost` pixels of the rooms its mojikumi set gives.
        let line = |end, text: Text, hyphen: Option<Hyphen>, forced| {
            let place = (end == len, start == 0);
            let (cost, narrowed) = self.cost(room, scale, text, hyphen, place, ps)?;
            let cost = cost + PUSHED_IN * text.lost;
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
                narrowed,
                forced,
            })
        };
        // The line's width, and its text, as each character is added; then where the line stops
        // fitting, shrunk and as it is. Its first and last characters are as long as they are at a
        // line's start and end.
        let first = self.measures.get(from).filter(|m| !self.blank[m.index]);
        let mut width = -first.map_or(0.0, |m| m.edges.0);
        let (mut flex, mut text) = (Flex::default(), Text::default());
        // Where the line's last tab so far ends.
        let mut after_tab = None;
        let (mut over, mut unshrunk) = (None, None);
        // What the characters so far may lose for one their kinsoku set pushes in.
        let mut inside = 0.0;
        for m in &self.measures[from..] {
            let i = m.index;
            if i > start {
                if let Some(&h) = self.hyphens.get(&i) {
                    out.extend(line(i, Text { lost: 0.0, ..text }, Some(h), false));
                } else if self.breaks[i] {
                    out.extend(line(i, text, None, false));
                }
            }
            // Only the text after a line's last tab is spread or shrunk.
            if m.kind == Kind::Tab {
                width += tabs.width(width * scale.unwrap_or(1.0)) / scale.unwrap_or(1.0);
                (flex, inside, after_tab) = (Flex::default(), 0.0, Some(width));
                text.tab_after = true;
                continue;
            }
            if !self.blank[i] {
                let mut with = flex;
                with.push(m);
                // A mark that hangs needs no room at the line's end.
                let last = m.width - m.edges.1;
                let hangs = self.hanging[i] && width + last > room + FIT_SLACK;
                let mut needs = if hangs { 0.0 } else { last };
                // A line that takes it in loses what it runs past from the rooms its mojikumi set
                // gives.
                let mut lost = 0.0;
                if self.pushed[i] && i > start {
                    let rooms = inside + m.aki.lead + m.aki.end;
                    lost = (width + needs - room).clamp(0.0, rooms);
                    needs -= lost;
                }
                if i > start && width + needs > room + FIT_SLACK && unshrunk.is_none() {
                    unshrunk = Some((i, text));
                }
                let with = Text {
                    end: width + needs,
                    after_tab,
                    tab_after: false,
                    flex: with,
                    lost,
                };
                let give = self.give(self.justified, with, scale, ps);
                if i > start && with.end - give > room + FIT_SLACK {
                    over = Some((i, text));
                    break;
                }
                text = with;
                inside += m.aki.dots + m.aki.shrink;
            }
            flex.push(m);
            width += m.width + m.after;
        }
        if over.is_none() {
            out.extend(line(len, text, None, false));
        }
        // No place to end without a hyphen fits: the line may end before the character that
        // doesn't fit, unless No Break keeps it there.
        if !out.iter().any(|c| !c.hyphenated) {
            if let Some((i, text)) = over.or(unshrunk).filter(|o| !self.kept[o.0]) {
                out.extend(line(i, Text { lost: 0.0, ..text }, None, true));
            }
        }
        out
    }

    /// How much `text`, a line's, may shrink in pixels, justified or not, at `scale` (see
    /// [`Paragraph::compose_in`]).
    fn give(&self, justify: bool, text: Text, scale: Option<f64>, ps: &ParagraphStyle) -> f64 {
        let (flex, width) = (text.flex, text.width());
        if justify && text.after_tab.is_some() {
            flex.shrink(ps) + width * (1.0 - NARROWED)
        } else if justify && !flex.has_spaces() && !self.mojikumi {
            flex.shrink_twice(ps).max(squeeze(flex, width))
        } else if justify {
            flex.shrink_twice(ps)
        } else if scale.is_some() {
            0.0
        } else {
            width * (1.0 - NARROWED)
        }
    }

    /// The cost of a line in a room `room` pixels long, at `scale` (see
    /// [`Paragraph::compose_in`]), of `text`, ending with `hyphen` or not, the paragraph's last
    /// line or not and its first or not (see the module's doc); also whether the line sets the
    /// paragraph at [`NARROWED`]. `None` when it doesn't fit.
    fn cost(
        &self,
        room: f64,
        scale: Option<f64>,
        text: Text,
        hyphen: Option<Hyphen>,
        (last, first): (bool, bool),
        ps: &ParagraphStyle,
    ) -> Option<(f64, bool)> {
        let justify = self.justified && (!last || self.end_justified);
        let hyphenated = hyphen.is_some();
        // A line that ends with a tab is set as it is.
        if text.tab_after && !hyphenated && text.end > room + FIT_SLACK {
            return None;
        }
        // The hyphen isn't part of what the text is measured to.
        let text = Text {
            end: text.end + hyphen.map_or(0.0, |h| h.width),
            ..text
        };
        let most = self.give(justify, text, scale, ps);
        let slack = room - text.end;
        let (tabbed, flex) = (text.after_tab.is_some(), text.flex);
        // Only what follows a tab is weighed, in the room left there.
        let room = room - text.after_tab.unwrap_or(0.0);
        let text = text.width();
        if -slack > most + FIT_SLACK {
            return None;
        }
        // A justified paragraph, and a paragraph of one line, are never set narrowed.
        let narrowable = !(self.justified || (last && first));
        // How far it runs past its room at full size.
        let past = text - room * scale.unwrap_or(1.0);
        let narrowed = narrowable && past > squeeze(flex, text) + FIT_SLACK;
        // In a shape, a ragged paragraph of one word never runs past its slot.
        let one_word = last && first && !self.justified && !self.breaks.contains(&true);
        if self.rooms.len() > 1 && one_word && past > FIT_SLACK {
            return None;
        }
        if last && !justify {
            return Some((RUN_OVER * 100.0 * (-slack).max(0.0) / text, narrowed));
        }
        let (shrink, stretch) = flex.word_rooms(ps);
        let cost = match (slack >= 0.0, justify) {
            (true, _) if !hyphenated && slack <= shrink => 0.0,
            (true, true) => slack / 2.0 + (slack - stretch).max(0.0),
            (true, false) if self.widenable && !flex.has_spaces() => SPACELESS_SLACK * slack,
            (true, false) => RAGGED_SLACK * slack,
            (false, true) if tabbed => {
                SPACELESS_RUN_OVER * 100.0 * (-slack - flex.shrink(ps)).max(0.0) / text
            }
            (false, true) if !flex.has_spaces() => SPACELESS_RUN_OVER * 100.0 * -slack / text,
            (false, true) => TIGHT * (-slack - flex.shrink(ps)).max(0.0),
            (false, false) => RUN_OVER * 100.0 * -slack / text,
        };
        Some((cost, narrowed))
    }
}

/// The cutoff of a line whose text is `text` pixels long, of `flex`: how far a ragged line may run
/// past its room and leave the paragraph at full size, and a justified line without word spaces
/// may run past it at all. [`SQUEEZE_PER_GAP`] of each gap inside its words; when that is more
/// than setting the line at [`NARROWED`] takes back, the largest of three quarters, half or a
/// quarter of it that isn't, else nothing.
fn squeeze(flex: Flex, text: f64) -> f64 {
    let gaps = flex.inner_gaps() * SQUEEZE_PER_GAP;
    if gaps <= 0.0 {
        return 0.0;
    }
    let quarters = (4.0 * text * (1.0 - NARROWED) / gaps + FIT_SLACK).floor();
    gaps * quarters.min(4.0) / 4.0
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
                spacing: 0.0,
                edges: (0.0, 0.0),
                hang: Default::default(),
                aki: Default::default(),
            });
            start += width;
        }
        out
    }

    /// The lines of `text` in a room `room` pixels long, with hyphenation points `hyphens` (a
    /// 5-pixel hyphen), in paragraph style `ps`.
    fn composed(text: &str, room: f64, hyphens: &[usize], ps: &ParagraphStyle) -> Vec<String> {
        composed_in(text, room, hyphens, ps, None)
    }

    /// The lines of `text` as [`composed`] breaks them, in at most `most_lines` lines.
    fn composed_in(
        text: &str,
        room: f64,
        hyphens: &[usize],
        ps: &ParagraphStyle,
        most_lines: Option<usize>,
    ) -> Vec<String> {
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
            kept: &vec![false; blank.len()],
            hanging: &vec![false; blank.len()],
            pushed: &vec![false; blank.len()],
            mojikumi: false,
            hyphens: &hyphens,
            rooms: &[Room::new(room, 0.0)],
            indents: (0.0, 0.0),
            end_indent: 0.0,
            justified: ps.alignment.justified(),
            end_justified: ps.alignment == Alignment::JustifyAll,
            most_hyphens: ps.hyphenation.most_in_a_row(),
            most_lines,
            widenable: false,
        };
        let mut start = 0;
        let mut out = Vec::new();
        for (end, hyphenated, _) in paragraph.compose(ps).unwrap().ends {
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
    fn only_the_lines_shown_are_weighed() {
        // Shown alone, the first line takes "ccc": the lines after it don't count.
        let ps = ParagraphStyle::default();
        let text = "aaa bbb ccc dddddd eeeeee f";
        let lines = composed_in(text, 100.0, &[], &ps, Some(1));
        assert_eq!(lines, ["aaa bbb ccc"]);
        let lines = composed_in(text, 100.0, &[], &ps, Some(2));
        assert_eq!(lines, ["aaa bbb", "ccc dddddd"]);
        // A limit past the paragraph's lines changes nothing.
        let lines = composed_in(text, 100.0, &[], &ps, Some(5));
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
        // Ragged, the line may run over by 2 % of its length (2.5 pixels), not more.
        let ragged = ParagraphStyle::default();
        let lines = composed("aaa aa aa aaaa b", 122.5, &[], &ragged);
        assert_eq!(lines[0], "aaa aa aa aaaa");
        let lines = composed("aaa aa aa aaaa b", 122.4, &[], &ragged);
        assert_eq!(lines[0], "aaa aa aa");
    }

    #[test]
    fn a_ragged_line_squeezes_4_percent_of_a_space_per_glyph_gap_then_narrows_its_paragraph() {
        let ps = ParagraphStyle::default();
        // 7 gaps between letters, of a 5-pixel space: 1.4 pixels.
        let narrowed = |room: f64| {
            let (text, chars) = ("aaa aa aa aaaa b", 16);
            let measures = measures(text);
            let blank: Vec<bool> = text.chars().map(|c| c == ' ').collect();
            let breaks: Vec<bool> = (0..chars)
                .map(|i| i > 0 && blank[i - 1] && !blank[i])
                .collect();
            let paragraph = Paragraph {
                measures: &measures,
                blank: &blank,
                breaks: &breaks,
                kept: &vec![false; blank.len()],
                hanging: &vec![false; blank.len()],
                pushed: &vec![false; blank.len()],
                mojikumi: false,
                hyphens: &HashMap::new(),
                rooms: &[Room::new(room, 0.0)],
                end_indent: 0.0,
                indents: (0.0, 0.0),
                justified: false,
                end_justified: false,
                most_hyphens: u32::MAX,
                most_lines: None,
                widenable: false,
            };
            let composed = paragraph.compose(&ps).unwrap();
            assert_eq!(composed.ends[0].0, 15);
            composed.scale < 1.0
        };
        assert!(!narrowed(123.6));
        assert!(narrowed(123.5));
    }

    #[test]
    fn the_squeeze_is_taken_in_quarters_within_2_percent_of_the_line() {
        // Letters 10 pixels long with a 20-pixel space between each two: 0.8 pixels a gap.
        let flex = |letters: usize| {
            let mut m = measures(&"a".repeat(letters));
            for m in &mut m {
                m.unit = 20.0;
            }
            Flex::of(&m)
        };
        // 4 gaps, 3.2 pixels, within 2 % of 50 pixels (1 pixel): one quarter, 0.8 pixels.
        assert!((squeeze(flex(5), 50.0) - 0.8).abs() < 1e-9);
        // 2 % of 100 pixels: two quarters.
        assert!((squeeze(flex(5), 100.0) - 1.6).abs() < 1e-9);
        // 2 % of 200 pixels: all of it.
        assert!((squeeze(flex(5), 200.0) - 3.2).abs() < 1e-9);
        // 2 % of 30 pixels: not a quarter.
        assert_eq!(squeeze(flex(5), 30.0), 0.0);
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
