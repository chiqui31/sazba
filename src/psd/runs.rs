//! A type layer's text as both `TySh` and `Txt2` write it, and the runs over it.

use crate::Kerning;
use crate::layout::written;
use crate::text::Text;

/// The text as a PSD writes it: returns as Photoshop's two (`\r` and U+0003), ended by the `\r`
/// Photoshop always ends with.
pub(super) fn written_text(t: &Text) -> String {
    let mut text: String = written(&t.spans).iter().map(|w| w.c).collect();
    text.push('\r');
    text
}

/// The style runs of the written text, one per span with text: its span and its length in UTF-16
/// units. The final `\r` belongs to the last span with text.
pub(super) fn style_runs(t: &Text) -> Vec<(usize, usize)> {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for w in written(&t.spans) {
        match runs.last_mut() {
            Some(last) if last.0 == w.span => last.1 += w.c.len_utf16(),
            _ => runs.push((w.span, w.c.len_utf16())),
        }
    }
    match runs.last_mut() {
        Some(last) => last.1 += 1,
        None => runs.push((0, 1)),
    }
    runs
}

/// The paragraph runs of `text`, the written text: each one's paragraph, counted from 0, and its
/// length in UTF-16 units. A run ends after each return, hard or soft, as Photoshop writes them.
pub(super) fn paragraph_runs(text: &str) -> Vec<(usize, usize)> {
    let mut runs = vec![(0, 0)];
    for c in text.chars() {
        let Some(last) = runs.last_mut() else {
            continue;
        };
        last.1 += c.len_utf16();
        let paragraph = last.0 + usize::from(c == '\r');
        if matches!(c, '\r' | '\u{3}') {
            runs.push((paragraph, 0));
        }
    }
    runs.retain(|&(_, n)| n > 0);
    runs
}

/// For each character of the written text but the final `\r`, the manual kerning of the pair it
/// starts, in 1/1000 em: `None` when the pair is kerned automatically, or when there is no pair
/// (the character is a return, or the last before one).
pub(super) fn manual_kerns(t: &Text) -> Vec<Option<i64>> {
    let w = written(&t.spans);
    let breaks = |c: char| matches!(c, '\r' | '\u{3}');
    w.iter()
        .enumerate()
        .map(|(j, c)| {
            let next = w.get(j + 1)?;
            if breaks(c.c) || breaks(next.c) {
                return None;
            }
            match t.spans.get(c.span)?.style.kerning {
                Kerning::Manual(k) => Some(i64::from(k)),
                Kerning::Metrics | Kerning::Optical => None,
            }
        })
        .collect()
}
