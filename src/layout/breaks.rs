//! Returns: the characters that break text into lines, of two kinds, as in Photoshop.
//!
//! | Kind | Effect | Written as | Accepted |
//! |---|---|---|---|
//! | Hard return | ends the paragraph | `\r` | CR, CRLF (one return), LF, U+2029 |
//! | Soft return | a new line in the same paragraph | U+0003 | U+0003, U+2028, VT |
//!
//! FF, NEL and the separators FS, GS and RS break text in some conventions without saying which
//! kind: they are taken as hard returns, with a warning. Any other character, such as a backslash
//! followed by `n`, is text.

use super::Span;

/// Whether `c` is a hard return, which ends the paragraph: CR (`\r\n` is one return), LF, U+2029,
/// or an ambiguous return ([`ambiguous_return`]).
pub fn hard_return(c: char) -> bool {
    matches!(c, '\r' | '\n' | '\u{2029}') || ambiguous_return(c)
}

/// Whether `c` is a soft return, which starts a new line in the same paragraph: U+0003, U+2028
/// or VT.
pub fn soft_return(c: char) -> bool {
    matches!(c, '\u{3}' | '\u{2028}' | '\u{b}')
}

/// Whether `c` breaks text in some conventions without saying whether as a hard or a soft return:
/// FF, NEL and the information separators FS, GS and RS. It is taken as a hard return.
pub fn ambiguous_return(c: char) -> bool {
    matches!(c, '\u{c}' | '\u{85}' | '\u{1c}'..='\u{1e}')
}

/// A character of spans' text as a PSD writes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Written {
    /// The character: a hard return as `\r`, a soft return as U+0003, any other as it is.
    pub(crate) c: char,
    /// The span it comes from.
    pub(crate) span: usize,
}

/// The characters of `spans` as a PSD writes them: returns as Photoshop's two, the LF of a CRLF
/// left out (also when the CR ends one span and the LF starts the next).
pub(crate) fn written(spans: &[Span]) -> Vec<Written> {
    let mut out = Vec::new();
    let mut after_cr = false;
    for (span, s) in spans.iter().enumerate() {
        for c in s.text.chars() {
            let crlf = after_cr && c == '\n';
            after_cr = c == '\r';
            if crlf {
                continue;
            }
            let c = if hard_return(c) {
                '\r'
            } else if soft_return(c) {
                '\u{3}'
            } else {
                c
            };
            out.push(Written { c, span });
        }
    }
    out
}

/// A line of spans: the spans cut to the line's text, returns left out, so that each keeps its
/// index; the span of the return that ends the line (the last span for the last line), whose
/// style an empty line takes; and the paragraph the line is in, counted from 0, and whether it is
/// that paragraph's first line.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LineSpans {
    pub(crate) spans: Vec<Span>,
    pub(crate) end: usize,
    pub(crate) paragraph: usize,
    pub(crate) first: bool,
}

/// The lines of `spans`, cut at every return. Text ending with a return ends with an empty line.
pub(crate) fn lines(spans: &[Span]) -> Vec<LineSpans> {
    let empty = || -> Vec<Span> {
        spans
            .iter()
            .map(|s| Span::new(String::new(), s.style.clone()))
            .collect()
    };
    let mut lines = Vec::new();
    let mut current = empty();
    let (mut paragraph, mut first) = (0, true);
    for w in written(spans) {
        if matches!(w.c, '\r' | '\u{3}') {
            lines.push(LineSpans {
                spans: std::mem::replace(&mut current, empty()),
                end: w.span,
                paragraph,
                first,
            });
            first = w.c == '\r';
            paragraph += usize::from(first);
        } else if let Some(s) = current.get_mut(w.span) {
            s.text.push(w.c);
        }
    }
    lines.push(LineSpans {
        spans: current,
        end: spans.len().saturating_sub(1),
        paragraph,
        first,
    });
    lines
}

/// The number of paragraphs in `spans`: one more than their hard returns.
pub(crate) fn paragraphs(spans: &[Span]) -> usize {
    1 + written(spans).iter().filter(|w| w.c == '\r').count()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::CharStyle;

    fn spans(texts: &[&str]) -> Vec<Span> {
        let font = crate::Font::from_file(
            format!(
                "{}/tests/fonts/NotoSans-Regular.ttf",
                env!("CARGO_MANIFEST_DIR")
            ),
            0,
        )
        .unwrap();
        let style = CharStyle::new(&font.default_instance(), 12.0);
        texts.iter().map(|t| Span::new(*t, style.clone())).collect()
    }

    fn text(spans: &[Span]) -> String {
        written(spans).iter().map(|w| w.c).collect()
    }

    #[test]
    fn every_convention_becomes_photoshops_two_returns() {
        let s = spans(&[
            "a\r\nb\nc\u{2029}d\u{c}e\u{85}f\u{1d}g",
            "\u{3}h\u{2028}i\u{b}j",
        ]);
        assert_eq!(text(&s), "a\rb\rc\rd\re\rf\rg\u{3}h\u{3}i\u{3}j");
    }

    #[test]
    fn a_crlf_across_two_spans_is_one_return() {
        let s = spans(&["a\r", "\nb"]);
        let w = written(&s);
        assert_eq!(text(&s), "a\rb");
        assert_eq!(w[1], Written { c: '\r', span: 0 });
    }

    #[test]
    fn lines_keep_their_spans_and_the_span_ending_them() {
        let s = spans(&["ab\rc", "d\u{2028}", "e\r"]);
        let lines = lines(&s);
        let texts: Vec<Vec<&str>> = lines
            .iter()
            .map(|l| l.spans.iter().map(|s| s.text.as_str()).collect())
            .collect();
        assert_eq!(
            texts,
            [
                vec!["ab", "", ""],
                vec!["c", "d", ""],
                vec!["", "", "e"],
                vec!["", "", ""]
            ]
        );
        let ends: Vec<usize> = lines.iter().map(|l| l.end).collect();
        assert_eq!(ends, [0, 1, 2, 2]);
        let paragraphs: Vec<(usize, bool)> = lines.iter().map(|l| (l.paragraph, l.first)).collect();
        assert_eq!(paragraphs, [(0, true), (1, true), (1, false), (2, true)]);
        assert_eq!(super::paragraphs(&s), 3);
    }

    #[test]
    fn a_backslash_and_n_are_text() {
        assert_eq!(text(&spans(&["a\\nb"])), "a\\nb");
    }
}
