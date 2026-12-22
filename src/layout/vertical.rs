//! Vertical type: which characters stand upright in a column, and where an upright glyph sits in
//! its cell.
//!
//! Columns run top to bottom and follow each other right to left. Characters stand upright by
//! default, centered on the column; East Asian brackets and dashes take the font's vertical forms
//! (`vert`). Without Standard Vertical Roman Alignment, Latin, digits and most symbols turn 90°
//! clockwise ([`class`]). Right-to-left and complex scripts always turn, whole words
//! ([`sideways`]).
//!
//! In a font with vertical metrics, these give an upright character's advance and its place in its
//! cell; in a font without, the cell is one em, from the em box's top. Turned characters and
//! whitespace keep their horizontal advances, their baseline half the em box from the column's
//! center.

use skrifa::instance::{LocationRef, Size};
use skrifa::raw::TableProvider;
use skrifa::{GlyphId, MetadataProvider};

use crate::Instance;

/// The share of an em a glyph's advance reaches for the glyph to count as full width.
const FULL_WIDTH: f32 = 0.9;

/// How a character is set in a vertical column without Standard Vertical Roman Alignment, by
/// Unicode block (with it, [`Class::Rotate`] characters stand upright too). It differs from
/// Unicode's `Vertical_Orientation` for many symbols.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Class {
    /// Turned 90° clockwise: Latin, digits, most symbols.
    Rotate,
    /// Upright: ideographs, kana, Hangul, full-width forms, East Asian punctuation.
    Upright,
    /// Upright through the font's vertical form (brackets, the long vowel mark, dashes); in a
    /// font without one, see [`upright`].
    Alternate,
}

/// Whether `c` belongs to a Chinese, Japanese or Korean block: ideographs, kana, Hangul, their
/// punctuation and full-width forms.
pub(crate) fn is_cjk(c: char) -> bool {
    matches!(
        u32::from(c),
        0x1100..=0x11FF
            | 0x2E80..=0x2FDF
            | 0x2FF0..=0x303F
            | 0x3040..=0x31FF
            | 0x3200..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xA960..=0xA97F
            | 0xAC00..=0xD7FF
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE4F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x1F200..=0x1F2FF
            | 0x20000..=0x3FFFF
    )
}

/// How `c` is set in a vertical column (see [`Class`]).
pub(crate) fn class(c: char) -> Class {
    let u = u32::from(c);
    let alternate = matches!(
        u,
        0x2014..=0x2016
            | 0x2025
            | 0x2026
            | 0x2329
            | 0x232A
            | 0x3008..=0x3011
            | 0x3014..=0x301F
            | 0x3030
            | 0x30A0
            | 0x30FC
            | 0xFE59..=0xFE5E
            | 0xFF08
            | 0xFF09
            | 0xFF0D
            | 0xFF1A..=0xFF1E
            | 0xFF3B
            | 0xFF3D
            | 0xFF3F
            | 0xFF5B..=0xFF60
            | 0xFFE3
    );
    if alternate {
        return Class::Alternate;
    }
    // Half-width katakana and Hangul, and enclosed Latin, turn with Latin.
    if (0xFF61..=0xFFDC).contains(&u) || (0x1F100..=0x1F1FF).contains(&u) {
        return Class::Rotate;
    }
    let upright = is_cjk(c)
        || matches!(
            u,
            0xA7 | 0xA8 | 0xB0 | 0xB1 | 0xB6 | 0xD7 | 0xF7
                // Greek and Russian letters.
                | 0x391..=0x3CE
                | 0x401 | 0x410..=0x44F | 0x451
                | 0x2010 | 0x2020 | 0x2021 | 0x2030 | 0x2032 | 0x2033 | 0x203B | 0x203E
                | 0x2103 | 0x2109 | 0x2121
                // Fractions and Roman numerals, arrows, mathematics.
                | 0x2153..=0x217F
                | 0x2190..=0x2199 | 0x21D0..=0x21FF
                | 0x2200..=0x2297 | 0x2299..=0x22FF
                | 0x2312
                // Enclosed figures, box drawing, shapes and symbols.
                | 0x2460..=0x24FF | 0x2500..=0x27BF
                | 0xFE10..=0xFE1F
                | 0xFFE8..=0xFFEE
                | 0x1F000..=0x1F0FF | 0x1F200..=0x1FAFF
        );
    if upright {
        Class::Upright
    } else {
        Class::Rotate
    }
}

/// Whether `c` only reads turned with its word: right-to-left scripts (their digits included),
/// and scripts whose glyphs join, reorder or stack (Indic, Southeast Asian, Tibetan,
/// Mongolian).
pub(crate) fn sideways(c: char) -> bool {
    matches!(
        u32::from(c),
        // Hebrew, Arabic, Syriac, Thaana, N'Ko, Samaritan, Mandaic and their extensions.
        0x0590..=0x08FF
            // Devanagari to Sinhala, Thai, Lao, Tibetan, Myanmar.
            | 0x0900..=0x0DFF
            | 0x0E00..=0x0FFF
            | 0x1000..=0x109F
            // Khmer, Mongolian, then Limbu to the Vedic extensions.
            | 0x1780..=0x18AF
            | 0x1900..=0x1CFF
            | 0xA800..=0xA82F
            | 0xA880..=0xA8FF
            | 0xA900..=0xAAFF
            | 0xABC0..=0xABFF
            // Hebrew and Arabic presentation forms.
            | 0xFB1D..=0xFDFF
            | 0xFE70..=0xFEFF
            // Historic right-to-left and Indic scripts.
            | 0x10800..=0x10FFF
            | 0x11000..=0x11FFF
            | 0x1E800..=0x1EFFF
    )
}

/// Whether `c` belongs to the character before it: combining marks, joiners and variation
/// selectors.
pub(crate) fn follows_base(c: char) -> bool {
    matches!(
        u32::from(c),
        0x0300..=0x036F
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x200C
            | 0x200D
            | 0x20D0..=0x20FF
            | 0x3099
            | 0x309A
            | 0xFE00..=0xFE0F
            | 0xFE20..=0xFE2F
            | 0xE0100..=0xE01EF
    )
}

/// Whether `c` is an East Asian comma or full stop, whose vertical form sits in the cell's top
/// right.
pub(crate) fn reflects(c: char) -> bool {
    matches!(c, '、' | '。' | '，' | '．')
}

/// Whether the font draws East Asian text: it maps an ideograph, a kana or a Hangul syllable.
pub(crate) fn is_cjk_font(instance: &Instance) -> bool {
    ['一', 'あ', '가']
        .iter()
        .any(|&c| instance.font().has_glyph(c))
}

/// Whether the font's glyph for `c` is full width: at least 0.9 em wide.
fn full_width(instance: &Instance, c: char) -> bool {
    let Ok(face) = instance.font().face() else {
        return false;
    };
    let Some(id) = face.charmap().map(c) else {
        return false;
    };
    let em = f32::from(instance.font().units_per_em());
    face.glyph_metrics(Size::unscaled(), LocationRef::new(instance.coords()))
        .advance_width(id)
        .is_some_and(|a| a >= FULL_WIDTH * em)
}

/// Whether the font has a vertical form for `c`: its `vert` feature gives `c` another glyph. A
/// font's `vert` may cover some characters and not others.
pub(crate) fn has_vertical_form(instance: &Instance, c: char) -> bool {
    if !instance.font().has_gsub_feature(b"vert") {
        return false;
    }
    let text = c.to_string();
    let glyph = |vert: u32| {
        super::shape(
            instance,
            &text,
            &[("vert", vert)],
            crate::Language::EnglishUsa,
        )
        .ok()
        .and_then(|g| g.first().map(|g| g.id))
    };
    let horizontal = glyph(0);
    horizontal.is_some() && glyph(1) != horizontal
}

/// Whether `c` stands upright in a vertical column of `instance`, Latin turning when `rotate`
/// (Standard Vertical Roman Alignment off), after a character that stood upright when
/// `previous` says so:
///
/// * a combining mark, joiner or variation selector follows the character before it;
/// * right-to-left and complex scripts turn, whole words;
/// * East Asian characters stand upright; Greek, Cyrillic and symbols too in an East Asian font
///   (its full-width forms), and in other fonts follow Latin;
/// * brackets and dashes stand upright through the font's vertical forms. Without a vertical
///   form for the character, an East Asian font's full-width forms turn and its proportional
///   ones stay upright; in other fonts they follow Latin.
pub(crate) fn upright(c: char, instance: &Instance, rotate: bool, previous: Option<bool>) -> bool {
    if follows_base(c) {
        if let Some(previous) = previous {
            return previous;
        }
    }
    if sideways(c) {
        return false;
    }
    match class(c) {
        Class::Upright => is_cjk(c) || !rotate || is_cjk_font(instance),
        Class::Alternate => {
            if has_vertical_form(instance, c) || matches!(c, '゠' | 'ー') {
                true
            } else if is_cjk_font(instance) {
                !full_width(instance, c)
            } else {
                !rotate
            }
        }
        Class::Rotate => !rotate,
    }
}

/// The top of the em box above the baseline, in em, for upright cells, rotated glyphs, top-to-top
/// leading and the text box: an East Asian font's typographic ascender when its ascender and
/// descender make one em, else the font's em box top (see [`crate::Metrics::em_box_top`]).
pub(crate) fn em_top(instance: &Instance) -> f32 {
    let em_box_top = instance.metrics().em_box_top;
    if !is_cjk_font(instance) {
        return em_box_top;
    }
    let Ok(face) = instance.font().face() else {
        return em_box_top;
    };
    let Ok(os2) = face.os2() else {
        return em_box_top;
    };
    let em = f32::from(instance.font().units_per_em());
    let ascender = f32::from(os2.s_typo_ascender()) / em;
    let descender = f32::from(os2.s_typo_descender()).abs() / em;
    if ascender > 0.0 && (ascender + descender - 1.0).abs() < 0.005 {
        ascender
    } else {
        em_box_top
    }
}

/// How far the baseline of a glyph turned 90° sits from the column's center, in em: half the em
/// box. An East Asian font's ascender and descender make the em box; in other fonts it is
/// centered on half the cap height.
pub(crate) fn rotated_baseline(instance: &Instance) -> f32 {
    em_top(instance) - 0.5
}

/// Whether the font has vertical metrics (`vmtx`).
pub(crate) fn has_vertical_metrics(instance: &Instance) -> bool {
    instance.font().face().is_ok_and(|face| face.vmtx().is_ok())
}

/// Whether the font has vertical metrics (`vmtx`) but gives `c`'s glyph no vertical advance while
/// giving it a width: missing data, set upright as in a font without vertical metrics.
pub(crate) fn zero_vertical_advance(instance: &Instance, c: char) -> bool {
    let Ok(face) = instance.font().face() else {
        return false;
    };
    let (Ok(vmtx), Some(id)) = (face.vmtx(), face.charmap().map(c)) else {
        return false;
    };
    let width = face
        .glyph_metrics(Size::unscaled(), LocationRef::new(instance.coords()))
        .advance_width(id)
        .unwrap_or(0.0);
    vmtx.advance(id) == Some(0) && width > 0.0
}

/// The glyph's ink across, left and right of its origin, in font units; `None` without ink.
pub(crate) fn ink_across(instance: &Instance, id: u32) -> Option<(f32, f32, f32, f32)> {
    let face = instance.font().face().ok()?;
    let location = LocationRef::new(instance.coords());
    let b = face
        .glyph_metrics(Size::unscaled(), location)
        .bounds(GlyphId::new(id))?;
    Some((b.x_min, b.y_min, b.x_max, b.y_max))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn characters_are_classed_by_block() {
        for c in ['縦', 'か', 'カ', '한', '、', '。', 'Ａ', '１'] {
            assert_eq!(class(c), Class::Upright, "{c}");
        }
        for c in ['ー', '「', '」', '（', '）', '〜', '…', '—'] {
            assert_eq!(class(c), Class::Alternate, "{c}");
        }
        for c in [
            '§', '×', 'Δ', 'Ж', '†', '※', '℃', 'Ⅷ', '→', '∀', '①', '─', '▲', '☀', '￫',
        ] {
            assert_eq!(class(c), Class::Upright, "{c}");
        }
        for c in [
            'A', 'z', '1', ' ', '-', 'ｶ', 'é', '©', '®', '¼', '“', '‘', '€', '🄀',
        ] {
            assert_eq!(class(c), Class::Rotate, "{c}");
        }
    }

    #[test]
    fn right_to_left_and_complex_scripts_turn() {
        for c in ['م', '١', 'ש', 'न', 'ส', 'ກ', 'ក', 'က', 'ᠮ'] {
            assert!(sideways(c), "{c}");
        }
        for c in ['A', 'Ж', 'Ω', '1', '中', 'あ', '한', '「', '、'] {
            assert!(!sideways(c), "{c}");
        }
        assert!(follows_base('\u{301}') && follows_base('\u{200D}') && !follows_base('a'));
    }
}
