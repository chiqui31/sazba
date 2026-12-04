//! Kashidas: the joins of Arabic-script words lengthened with tatweels (U+0640) in justified
//! lines, as Photoshop lengthens them.
//!
//! Each word takes one kashida, or none (when a justified line's room is weighed, a word cut by a
//! zero width non-joiner holds one back per part):
//!
//! * a kashida lengthens a join between two letters: a letter that joins the next one (a
//!   dual-joining letter) and that next letter, combining marks between them left aside;
//! * neither of the joins of a lam-alef ligature (lam and the alef after it, the letter before
//!   the lam and the lam) takes one, nor that of a kaf or gaf and the lam after it, nor a join
//!   whose second letter the font draws otherwise after a tatweel (some fonts give a final yeh
//!   after a feh or a lam its own form);
//! * of the joins left, the last one after a seen or sheen; else the last one.
//!
//! A justified line's kashidas are each at least one tatweel long, so a word that takes one is a
//! tatweel wider in a justified line than in a ragged one. Its slack goes to them first, up to
//! two tatweels each, then to its word spaces. In a line without word spaces whose words take
//! kashidas, what the kashidas leave goes to the gaps after its letters that join no letter after
//! them (an alef, a dal, a reh…), the letters staying joined; without such gaps the line stays
//! short of its room.

use super::japanese::Moved;

/// How long a kashida gets at most, in tatweels.
pub(super) const MOST_TATWEELS: f64 = 2.0;

/// How a line's Arabic-script words are lengthened: how long each kashida is, in tatweels (none
/// for 0), how much each gap after a letter that joins no letter after it opens, in pixels, and
/// whether a word cut by a zero width non-joiner takes a kashida per part. Also how far its
/// Japanese spacing moves within the rooms its mojikumi set gives it (see
/// [`Aki`](super::japanese::Aki)).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Lengthen {
    pub(super) tatweels: f64,
    pub(super) gaps: f64,
    pub(super) parts: bool,
    pub(super) aki: Moved,
}

impl Lengthen {
    /// The room a justified line holds back for its kashidas: a tatweel per word part.
    pub(super) const RESERVED: Lengthen = Lengthen {
        tatweels: 1.0,
        gaps: 0.0,
        parts: true,
        aki: Moved::NONE,
    };

    /// A justified line's kashidas before its slack is spread: a tatweel per word.
    pub(super) const DRAWN: Lengthen = Lengthen {
        tatweels: 1.0,
        gaps: 0.0,
        parts: false,
        aki: Moved::NONE,
    };
}

/// How a character joins its neighbors in Arabic script (Unicode's joining types, those that
/// matter here).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Joining {
    /// Joins the letter before it and the one after it.
    Dual,
    /// Joins the letter before it only.
    Right,
    /// Transparent: a combining mark, which the letters around it join across.
    Mark,
    /// Joins neither.
    None,
}

/// How `c` joins its neighbors.
fn joining(c: char) -> Joining {
    match c {
        // Combining marks: harakat, Quranic marks, superscript alef.
        '\u{610}'..='\u{61a}'
        | '\u{64b}'..='\u{65f}'
        | '\u{670}'
        | '\u{6d6}'..='\u{6dc}'
        | '\u{6df}'..='\u{6e4}'
        | '\u{6e7}'
        | '\u{6e8}'
        | '\u{6ea}'..='\u{6ed}' => Joining::Mark,
        // Letters that join the one before them only: the alefs, dal, thal, reh, zain, waw, teh
        // marbuta and their variants.
        '\u{622}'..='\u{625}'
        | '\u{627}'
        | '\u{629}'
        | '\u{62f}'..='\u{632}'
        | '\u{648}'
        | '\u{671}'..='\u{673}'
        | '\u{675}'..='\u{677}'
        | '\u{688}'..='\u{699}'
        | '\u{6c0}'
        | '\u{6c3}'..='\u{6cb}'
        | '\u{6cd}'
        | '\u{6cf}'
        | '\u{6d2}'
        | '\u{6d3}'
        | '\u{6d5}'
        | '\u{6ee}'
        | '\u{6ef}' => Joining::Right,
        // The other letters, and the tatweel itself.
        '\u{620}'..='\u{64a}'
        | '\u{66e}'
        | '\u{66f}'
        | '\u{678}'..='\u{6bf}'
        | '\u{6c1}'
        | '\u{6c2}'
        | '\u{6cc}'
        | '\u{6ce}'
        | '\u{6d0}'
        | '\u{6d1}'
        | '\u{6fa}'..='\u{6fc}'
        | '\u{6ff}' => match c {
            HAMZA => Joining::None,
            _ => Joining::Dual,
        },
        _ => Joining::None,
    }
}

/// Whether `c` is an alef: a lam before it makes the lam-alef ligature.
fn alef(c: char) -> bool {
    matches!(c, '\u{622}' | '\u{623}' | '\u{625}' | '\u{627}' | '\u{671}')
}

/// Whether `c` is a kaf (Arabic or Persian) or a gaf.
fn kaf(c: char) -> bool {
    matches!(c, '\u{643}' | '\u{6a9}' | '\u{6af}')
}

const LAM: char = '\u{644}';

/// The hamza, a letter that joins nothing.
const HAMZA: char = '\u{621}';

/// Whether `c` is a seen or a sheen.
fn seen(c: char) -> bool {
    matches!(c, '\u{633}' | '\u{634}')
}

/// Whether `c` ends a word part: anything but a letter or a mark (a space, a non-joiner,
/// punctuation).
fn ends_part(c: char) -> bool {
    joining(c) == Joining::None && c != HAMZA
}

/// Where `chars` take kashidas: the indices of the letters a kashida follows, in order, one per
/// word, or one per word part with `parts` (see the module's doc). `same(part, b)` says whether
/// the font draws the letter at `b` as it is after a tatweel, `part` the range of its word part.
pub(super) fn points(
    chars: &[char],
    parts: bool,
    same: &mut dyn FnMut(std::ops::Range<usize>, usize) -> bool,
) -> Vec<usize> {
    let mut out = Vec::new();
    // The letters of the current word part, by index, where the part starts, and the kashida
    // chosen in the word: the last allowed join, and whether it follows a seen.
    let mut letters: Vec<usize> = Vec::new();
    let mut start = 0;
    let mut chosen: Option<(usize, bool)> = None;
    for (i, &c) in chars.iter().enumerate() {
        let kind = joining(c);
        if kind == Joining::Mark {
            continue;
        }
        if ends_part(c) {
            if c != '\u{200c}' || parts {
                out.extend(chosen.take().map(|(i, _)| i));
            }
            letters.clear();
            start = i + 1;
            continue;
        }
        let joins = letters
            .last()
            .is_some_and(|&p| joining(chars[p]) == Joining::Dual && kind != Joining::None);
        letters.push(i);
        if !joins {
            continue;
        }
        // The join between the letter before (`a`) and this one (`c`).
        let n = letters.len();
        let a = chars[letters[n - 2]];
        let next = chars[i + 1..]
            .iter()
            .copied()
            .find(|&c| joining(c) != Joining::Mark);
        let ligature = (a == LAM && alef(c)) || (c == LAM && next.is_some_and(alef));
        if ligature || (kaf(a) && c == LAM) {
            continue;
        }
        let end = chars[i..]
            .iter()
            .position(|&c| ends_part(c))
            .map_or(chars.len(), |n| i + n);
        if !same(start..end, i) {
            continue;
        }
        let after_seen = seen(a);
        if after_seen || !chosen.is_some_and(|(_, s)| s) {
            chosen = Some((letters[n - 2], after_seen));
        }
    }
    out.extend(chosen.map(|(i, _)| i));
    out
}

/// Where `chars` open gaps in a line without word spaces: the indices of the Arabic-script
/// letters that join no letter after them though one follows in the same word part, in order.
pub(super) fn gaps(chars: &[char]) -> Vec<usize> {
    let mut out = Vec::new();
    for (i, &c) in chars.iter().enumerate() {
        if joining(c) != Joining::Right && c != HAMZA {
            continue;
        }
        let next = chars[i + 1..]
            .iter()
            .copied()
            .find(|&c| joining(c) != Joining::Mark);
        if next.is_some_and(|n| joining(n) != Joining::None || n == HAMZA) {
            out.push(i);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `word` with a tatweel at each of its kashidas, after the marks of the letter it follows.
    fn lengthened(word: &str) -> String {
        let chars: Vec<char> = word.chars().collect();
        let points = points(&chars, true, &mut |_, _| true);
        let mut out = String::new();
        let mut pending = false;
        for (i, &c) in chars.iter().enumerate() {
            if pending && joining(c) != Joining::Mark {
                out.push('\u{640}');
                pending = false;
            }
            out.push(c);
            pending |= points.contains(&i);
        }
        out
    }

    #[test]
    fn a_word_takes_its_last_join() {
        for (word, expected) in [
            ("جميل", "جميـل"),
            ("صبر", "صبـر"),
            ("كبير", "كبيـر"),
            ("تعلم", "تعلـم"),
            ("پیک", "پیـک"),
        ] {
            assert_eq!(lengthened(word), expected);
        }
    }

    #[test]
    fn a_join_after_a_seen_or_sheen_comes_first() {
        for (word, expected) in [
            ("سعيد", "سـعيد"),
            ("شمس", "شـمس"),
            ("مستشفى", "مستشـفى"),
            ("سطرها", "سـطرها"),
        ] {
            assert_eq!(lengthened(word), expected);
        }
    }

    #[test]
    fn lam_alef_and_kaf_lam_keep_their_joins() {
        assert_eq!(lengthened("سلام"), "سلام");
        assert_eq!(lengthened("گل"), "گل");
        assert_eq!(lengthened("كلمة"), "كلمـة");
    }

    #[test]
    fn a_join_whose_letter_a_tatweel_would_change_keeps_its_length() {
        // The font draws the final yeh otherwise after a tatweel: "في" takes none, "فارسی" its
        // join before.
        let chars: Vec<char> = "في فارسی".chars().collect();
        let mut same = |part: std::ops::Range<usize>, b: usize| b + 1 != part.end;
        assert_eq!(points(&chars, true, &mut same), [3]);
    }

    #[test]
    fn only_joins_are_lengthened() {
        // Dal, alef and reh join no letter after them.
        assert_eq!(lengthened("دار"), "دار");
        assert_eq!(lengthened("منزل"), "منـزل");
        // Marks between two letters stay with the first.
        assert_eq!(lengthened("كَتَب"), "كَتَـب");
    }

    #[test]
    fn a_word_cut_by_a_non_joiner_holds_one_back_per_part_and_takes_one() {
        assert_eq!(lengthened("نیم\u{200c}فاصله"), "نیـم\u{200c}فاصلـه");
        let chars: Vec<char> = "نیم\u{200c}فاصله".chars().collect();
        assert_eq!(points(&chars, false, &mut |_, _| true), [7]);
    }
}
