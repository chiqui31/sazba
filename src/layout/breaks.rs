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

/// Whether `c` is a breaking space: U+0020, a tab, U+1680, U+2000 to U+200A except the figure
/// space (U+2007), and U+205F. A line may end after one, and where it does the space stays at its
/// end. No-break spaces and the ideographic space are not breaking spaces.
pub(crate) fn breaking_space(c: char) -> bool {
    matches!(
        c,
        ' ' | '\t' | '\u{1680}' | '\u{2000}'..='\u{2006}' | '\u{2008}'..='\u{200a}' | '\u{205f}'
    )
}

/// Whether a line may end between `a` and `b`, as Photoshop breaks a line in a box:
///
/// * after breaking spaces ([`breaking_space`]);
/// * before and after an ideographic space (U+3000), which is set as a character;
/// * after a zero-width space (U+200B);
/// * between two Chinese or Japanese characters (ideographs, kana and their punctuation), and
///   between one and a letter or digit. Korean breaks at its spaces.
///
/// Never after a hyphen or a dash between words.
pub(crate) fn may_break(a: char, b: char) -> bool {
    (breaking_space(a) && !breaking_space(b))
        || a == '\u{3000}'
        || (b == '\u{3000}' && !breaking_space(a))
        || (a == '\u{200b}' && !breaking_space(b))
        || (chinese_or_japanese(a) && (chinese_or_japanese(b) || b.is_alphanumeric()))
        || (a.is_alphanumeric() && chinese_or_japanese(b))
}

/// For each of `chars`, whether a line may break before it at an ellipsis (U+2026) beside a Chinese
/// or Japanese character: before each ellipsis of a run of them, and after the run when a Chinese
/// or Japanese character follows, as Photoshop breaks one in such text.
pub(crate) fn ellipsis_breaks(chars: &[char]) -> Vec<bool> {
    let mut out = vec![false; chars.len()];
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '…' {
            i += 1;
            continue;
        }
        let run = i + chars[i..].iter().take_while(|&&c| c == '…').count();
        let before = i
            .checked_sub(1)
            .is_some_and(|k| chinese_or_japanese(chars[k]));
        let after = chars.get(run).is_some_and(|&c| chinese_or_japanese(c));
        if before || after {
            for (k, b) in out.iter_mut().enumerate().take(run).skip(i.max(1)) {
                *b = k > i || before;
            }
            if after {
                out[run] = true;
            }
        }
        i = run;
    }
    out
}

/// For each of `chars`, whether a line may break before it inside Thai, Lao, Khmer or Myanmar
/// text, which leaves no space between its words: between the words of ICU's dictionaries for
/// these scripts, as Photoshop breaks them.
pub(crate) fn word_breaks(chars: &[char]) -> Vec<bool> {
    if !chars.iter().any(|&c| unspaced(c)) {
        return vec![false; chars.len()];
    }
    SEGMENTER.with(|segmenter| match segmenter {
        Some(segmenter) => breaks_with(segmenter, chars),
        // Without the data, no word breaks: such text breaks between characters.
        None => vec![false; chars.len()],
    })
}

/// [`word_breaks`] with `segmenter`.
fn breaks_with(segmenter: &icu_segmenter::WordSegmenter, chars: &[char]) -> Vec<bool> {
    let segmenter = segmenter.as_borrowed();
    let mut out = vec![false; chars.len()];
    let mut i = 0;
    while i < chars.len() {
        if !unspaced(chars[i]) {
            i += 1;
            continue;
        }
        let run = i + chars[i..].iter().take_while(|&&c| unspaced(c)).count();
        let text: String = chars[i..run].iter().collect();
        // The words' boundaries, as byte offsets in the run, to character indices.
        let mut at = 0;
        let mut k = i;
        for boundary in segmenter.segment_str(&text) {
            while at < boundary && k < run {
                at += chars[k].len_utf8();
                k += 1;
            }
            if k > i && k < run {
                out[k] = true;
            }
        }
        i = run;
    }
    out
}

thread_local! {
    /// ICU's word segmenter with its dictionaries for Thai, Lao, Khmer and Myanmar, made once per
    /// thread.
    static SEGMENTER: Option<icu_segmenter::WordSegmenter> =
        icu_segmenter::WordSegmenter::try_new_dictionary_unstable(&Unspaced, Default::default())
            .ok();
}

/// ICU's built-in word data without its Chinese and Japanese dictionary, which keeps that
/// dictionary out of the binary: lines in a box break between any two of those characters.
struct Unspaced;

/// Data the segmenter loads from ICU's built-in data, as it is.
macro_rules! built_in {
    ($($marker:ident),*) => {$(
        impl icu_provider::DataProvider<icu_segmenter::provider::$marker> for Unspaced {
            fn load(
                &self,
                request: icu_provider::DataRequest,
            ) -> Result<
                icu_provider::DataResponse<icu_segmenter::provider::$marker>,
                icu_provider::DataError,
            > {
                icu_provider::DataProvider::<icu_segmenter::provider::$marker>::load(
                    &icu_segmenter::provider::Baked,
                    request,
                )
            }
        }
    )*};
}

built_in!(
    SegmenterBreakWordV1,
    SegmenterBreakWordOverrideV1,
    SegmenterBreakGraphemeClusterV1,
    SegmenterDictionaryExtendedV1
);

impl icu_provider::DataProvider<icu_segmenter::provider::SegmenterDictionaryAutoV1> for Unspaced {
    fn load(
        &self,
        request: icu_provider::DataRequest,
    ) -> Result<
        icu_provider::DataResponse<icu_segmenter::provider::SegmenterDictionaryAutoV1>,
        icu_provider::DataError,
    > {
        use icu_provider::DataMarker;
        Err(icu_provider::DataErrorKind::IdentifierNotFound.with_req(
            icu_segmenter::provider::SegmenterDictionaryAutoV1::INFO,
            request,
        ))
    }
}

/// Whether `c` is Thai, Lao, Khmer or Myanmar, scripts written without spaces between words.
fn unspaced(c: char) -> bool {
    matches!(
        u32::from(c),
        0x0E00..=0x0EFF | 0x1000..=0x109F | 0x1780..=0x17FF | 0x19E0..=0x19FF | 0xA9E0..=0xA9FF
            | 0xAA60..=0xAA7F
    )
}

/// Whether `c` is a Chinese or Japanese character: an ideograph, kana, or the punctuation and
/// full-width forms set with them.
pub(crate) fn chinese_or_japanese(c: char) -> bool {
    matches!(
        u32::from(c),
        0x2E80..=0x2FDF
            | 0x3001..=0x303F
            | 0x3040..=0x30FF
            | 0x31C0..=0x31FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE4F
            | 0xFF01..=0xFF60
            | 0x20000..=0x3FFFF
    )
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
/// that paragraph's first line and its last.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LineSpans {
    pub(crate) spans: Vec<Span>,
    pub(crate) end: usize,
    pub(crate) paragraph: usize,
    pub(crate) first: bool,
    pub(crate) last: bool,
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
                last: w.c == '\r',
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
        last: true,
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
    use crate::CharacterStyle;

    fn spans(texts: &[&str]) -> Vec<Span> {
        let font = crate::Font::from_file(format!(
            "{}/tests/fonts/NotoSans-Regular.ttf",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        let style = CharacterStyle::new(font.default_instance(), 12.0);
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
        let paragraphs: Vec<(usize, bool, bool)> = lines
            .iter()
            .map(|l| (l.paragraph, l.first, l.last))
            .collect();
        assert_eq!(
            paragraphs,
            [
                (0, true, true),
                (1, true, false),
                (1, false, true),
                (2, true, true)
            ]
        );
        assert_eq!(super::paragraphs(&s), 3);
    }

    #[test]
    fn a_backslash_and_n_are_text() {
        assert_eq!(text(&spans(&["a\\nb"])), "a\\nb");
    }

    #[test]
    fn thai_lao_khmer_and_myanmar_break_between_dictionary_words() {
        let breaks = |text: &str| -> Vec<usize> {
            let chars: Vec<char> = text.chars().collect();
            let words = word_breaks(&chars);
            (0..chars.len()).filter(|&i| words[i]).collect()
        };
        // ทุก สอง สัปดาห์ ("every two weeks").
        assert_eq!(breaks("ทุกสองสัปดาห์"), [3, 6]);
        for text in ["ພາສາລາວບໍ່ມີຍະຫວ່າງ", "ភាសាខ្មែរមិនមានដកឃ្លា", "မြန်မာဘာသာစကား"]
        {
            assert!(!breaks(text).is_empty(), "{text}");
        }
        // Only inside such text: Latin words break at their spaces, and a Thai run between them
        // doesn't break at its edges.
        assert!(breaks("plain Latin text").is_empty());
        assert_eq!(breaks("a ทุกสอง b"), [5]);
    }
}
