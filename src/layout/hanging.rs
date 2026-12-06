//! Roman hanging punctuation (see [`ParagraphStyle::roman_hanging`]): which marks hang past the
//! sides of a box's lines, and by how much. Point type, vertical type and right-to-left
//! paragraphs hang none.
//!
//! * Full stops, commas, hyphens and quotation marks hang whole, colons, semicolons, en and em
//!   dashes, ellipses and asterisks half. Other marks don't hang.
//! * At a line's start its first character hangs, and with it the second when both are
//!   quotation marks. At its end the last character before the spaces it ends on hangs, unless it
//!   and the one before it are both quotation marks: then neither does.
//! * A mark's width is its advance, with half the kerning between it and the character inside
//!   the line when that one hangs too.
//! * A line needs no room for what hangs: it takes in more text, and justified, it spreads over
//!   its room and what hangs. A hyphen the line is broken with doesn't hang.
//! * In a paragraph the every-line composer sets narrowed or widened, the first mark hangs by its
//!   width at 100 %, and the rest of the line moves with it.
//!
//! [`ParagraphStyle::roman_hanging`]: super::ParagraphStyle::roman_hanging

use super::Measure;

/// How much of `c` hangs past a line's edge: all of it, half of it or nothing.
fn fraction(c: char) -> f64 {
    match c {
        '.' | ',' | '-' | '\'' | '"' | '\u{2018}'..='\u{201F}' | '«' | '»' => 1.0,
        ':' | ';' | '\u{2013}' | '\u{2014}' | '\u{2026}' | '*' => 0.5,
        _ => 0.0,
    }
}

/// Whether `c` is a quotation mark that hangs whole.
fn quote(c: char) -> bool {
    matches!(c, '\'' | '"' | '\u{2018}'..='\u{201F}' | '«' | '»')
}

/// For each of `measures` (in the order of the text, whose characters are `chars`), how far the
/// line hangs past its start when it starts there, and past its end when it ends there, in
/// pixels.
pub(super) fn hangs(measures: &[Measure], chars: &[char]) -> Vec<(f64, f64)> {
    let at = |k: usize| measures.get(k).and_then(|m| chars.get(m.index)).copied();
    // Measure `k`'s width as it hangs whole: its advance, with half the kerning between it and
    // its neighbor `j` when that one hangs too.
    let whole = |k: usize, j: usize, kern: f64| {
        let shared = at(j).is_some_and(|c| fraction(c) > 0.0);
        measures[k].width + if shared { kern / 2.0 } else { 0.0 }
    };
    (0..measures.len())
        .map(|k| {
            let c = at(k).unwrap_or(' ');
            let start = match at(k + 1).filter(|&n| quote(c) && quote(n)) {
                Some(n) => {
                    let kern = measures[k + 1].kern;
                    measures[k].width + measures[k].kern + fraction(n) * whole(k + 1, k + 2, kern)
                }
                None => fraction(c) * whole(k, k + 1, measures[k].kern),
            };
            let end = match k.checked_sub(1) {
                Some(p) if at(p).is_some_and(quote) && quote(c) => 0.0,
                Some(p) => fraction(c) * whole(k, p, measures[p].kern),
                None => fraction(c) * measures[k].width,
            };
            (start, end)
        })
        .collect()
}
