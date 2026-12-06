//! Roman hanging punctuation (see [`ParagraphStyle::roman_hanging`]): which marks hang past the
//! sides of a box's lines, or past the top and bottom of its columns, and by how much. Point type
//! and right-to-left paragraphs hang none.
//!
//! * Full stops, commas, hyphens and quotation marks hang whole, colons, semicolons, en and em
//!   dashes, ellipses and asterisks half. Other marks don't hang.
//! * A mark hangs by its advance, with its share of the font's kerning. At a line's end only
//!   the last character hangs, before the spaces the line ends on.
//! * At a line's start the first character hangs, with the tracking and the manual or optical
//!   kerning after it; and with it the second, when the first is a quotation mark and both hang.
//!   The line's end stays short of its side by that space and that second mark.
//! * A line needs no room for what hangs: it takes in more text, and justified, it spreads over
//!   its room and what hangs. A hyphen the line is broken with doesn't hang.
//! * In a paragraph the every-line composer sets narrowed or widened, what hangs at the start
//!   does by its width at 100 %, and the rest of the line moves with it.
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

/// How far a line hangs past its sides at a character, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Hang {
    /// Past its start when it starts there, by the character's width.
    pub(super) start: f64,
    /// How much further: by the tracking and kerning after the character, and by the next one
    /// when it hangs too. The line's end moves by as much.
    pub(super) more: f64,
    /// Past its end when it ends there.
    pub(super) end: f64,
}

/// For each of `measures` (in the order of the text, whose characters are `chars`), how far a
/// line that starts or ends there hangs.
pub(super) fn hangs(measures: &[Measure], chars: &[char]) -> Vec<Hang> {
    let at = |m: &Measure| chars.get(m.index).copied().unwrap_or(' ');
    let spaced = |m: &Measure| fraction(at(m)) * (m.width + m.spacing);
    (measures.iter().enumerate())
        .map(|(k, m)| {
            let width = fraction(at(m)) * m.width;
            let second = measures.get(k + 1).filter(|_| quote(at(m)));
            let start = spaced(m).max(0.0) + second.map_or(0.0, spaced).max(0.0);
            Hang {
                start: width,
                more: start - width,
                end: width,
            }
        })
        .collect()
}
