//! Digits (see [`Digits`]): which ones the digits 0 to 9 are drawn as, and the order they and the
//! signs beside them are set in.
//!
//! * Drawn as Arabic-Indic or Persian digits, a percent sign beside one is drawn as the Arabic
//!   percent sign (U+066A) and a full stop between two as the Arabic decimal separator (U+066B),
//!   where the font has them.
//! * Digits ordered as Arabic ones are, typed Persian digits among them, follow the rules of
//!   Unicode's bidi algorithm for Arabic numbers, but a slash parts two numbers and a percent
//!   sign beside a digit reads right to left.
//! * Under [`Digits::LeftToRightArabic`], the digits of Arabic and Farsi text follow the rules
//!   for European numbers after Arabic letters too.

use super::{CharacterStyle, Digits, Language};

/// How a span's digits are set: the zero of the digits they are drawn as, if not their own, and
/// their order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Setting {
    zero: Option<u32>,
    order: Order,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Order {
    /// Unicode's, by each character.
    Own,
    /// As Arabic numbers.
    Arabic,
    /// As European numbers, after Arabic letters too.
    European,
}

fn setting(style: &CharacterStyle) -> Setting {
    let arabic = matches!(style.language, Language::Arabic | Language::Farsi);
    let (zero, order) = match (style.digits, style.language) {
        (Digits::Hindi, _) | (Digits::Default, Language::Arabic) => (Some(0x660), Order::Arabic),
        (Digits::Farsi, _) | (Digits::Default, Language::Farsi) => (Some(0x6F0), Order::Arabic),
        (Digits::RightToLeftArabic, _) if arabic => (None, Order::Arabic),
        (Digits::LeftToRightArabic, _) if arabic => (None, Order::European),
        _ => (None, Order::Own),
    };
    Setting { zero, order }
}

/// Each of `chars`, with its style, as it is drawn, and as a character that stands for it in the
/// bidi algorithm.
pub(super) fn drawn(chars: &[(char, &CharacterStyle)]) -> Vec<(char, char)> {
    let digit = |k: Option<usize>| {
        k.and_then(|k| chars.get(k))
            .is_some_and(|(c, _)| c.is_ascii_digit())
    };
    (chars.iter().enumerate())
        .map(|(k, &(c, style))| {
            let Setting { zero, order } = setting(style);
            let beside = (digit(k.checked_sub(1)), digit(Some(k + 1)));
            let other = zero.and_then(|zero| match c {
                '0'..='9' => char::from_u32(zero + u32::from(c) - u32::from('0')),
                '%' if beside.0 || beside.1 => Some('\u{66A}'),
                '.' if beside.0 && beside.1 => Some('\u{66B}'),
                _ => None,
            });
            let shown = other
                .filter(|&c| style.font.font().has_glyph(c))
                .unwrap_or(c);
            let stands = match (order, c) {
                (Order::Arabic, '0'..='9' | '\u{6F0}'..='\u{6F9}') => '\u{660}',
                // A right-to-left letter, and a sign that parts numbers.
                (Order::Arabic, '%') if beside.0 || beside.1 => '\u{5D0}',
                (Order::Arabic, '/') => '+',
                (Order::European, c) if arabic_letter(c) => '\u{5D0}',
                _ => c,
            };
            (shown, stands)
        })
        .collect()
}

/// Whether the bidi algorithm takes `c` as an Arabic letter, which the digits after it follow.
fn arabic_letter(c: char) -> bool {
    unicode_bidi::bidi_class(c) == unicode_bidi::BidiClass::AL
}
