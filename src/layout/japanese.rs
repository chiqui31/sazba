//! Japanese spacing: the mojikumi sets, which space punctuation and the gap between Japanese and
//! Western characters; tsume, which trims the space around characters; and character alignment,
//! which places a smaller run against the line's largest.
//!
//! * **Mojikumi** applies to Japanese fonts only: a font whose OS/2 code pages list Japanese and
//!   not Korean. Chinese and Korean fonts keep their widths under every set.
//!   * Yakumono Hankaku sets brackets, quotes, commas and full stops half an em wide; the other
//!     sets, a full em.
//!   * In the full-width sets, two marks in a row share half an em, as JIS X 4051 sets them: a
//!     closing mark loses its blank half before an opening or closing one, and a closing bracket
//!     or comma before a middle dot; an opening mark loses its blank half after an opening one
//!     or a middle dot. A full stop keeps its room before a middle dot.
//!   * The two Gyomatsu sets halve an opening mark that starts a line; Gyomatsu Yakumono Hankaku
//!     also halves a closing mark that ends one.
//!   * Middle dots, colons and semicolons are a full em under every set.
//!   * Every set puts a quarter em between an East Asian letter (ideograph, kana, Hangul) and a
//!     Western character (letter, digit or punctuation; not a space), either way round, in
//!     horizontal type.
//!
//!   Each set takes the font's widths as they are shaped, so with metrics kerning the font's
//!   proportional widths (`palt`, `vpal`) apply to the punctuation it doesn't set.
//! * **Tsume** removes a share of each character's side bearings, in horizontal type.
//! * **Character alignment** moves a run smaller than the line's largest across the line, so that
//!   a point of its em box (or of its ideographic character face, the ICF box) meets the same
//!   point of the largest one's.

use skrifa::raw::TableProvider;
use skrifa::raw::tables::base::{BaseAxis, BaseInstance};
use skrifa::raw::types::Tag;

use super::{Cluster, Kind, Span, vertical};
use crate::Instance;

/// A mojikumi set: how Japanese punctuation is spaced (the Paragraph panel's Mojikumi menu).
///
/// A set changes only characters in a Japanese font (one whose code pages list Japanese and not
/// Korean); Chinese and Korean fonts keep their widths. Under every set, middle dots, colons and
/// semicolons are a full em, and a quarter em goes between an East Asian letter and a Western
/// character (letter, digit or punctuation, not a space) in horizontal type. The marks a set
/// doesn't space keep the widths they are shaped with: proportional ones with metrics kerning.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mojikumi {
    /// None: every character keeps the font's width.
    #[default]
    None,
    /// Yakumono Hankaku: brackets, quotes, commas and full stops half an em wide.
    YakumonoHankaku,
    /// Yakumono Zenkaku: punctuation a full em wide, two marks in a row sharing half an em (a
    /// closing mark before an opening or closing one, or a closing bracket or comma before a
    /// middle dot, loses its blank half; so does an opening mark after an opening one or a middle
    /// dot).
    YakumonoZenkaku,
    /// Gyomatsu Yakumono Hankaku: as Yakumono Zenkaku, with an opening mark that starts a line and
    /// a closing mark that ends one half an em wide.
    GyomatsuYakumonoHankaku,
    /// Gyomatsu Yakumono Zenkaku: as Yakumono Zenkaku, with an opening mark that starts a line half
    /// an em wide.
    GyomatsuYakumonoZenkaku,
}

impl Mojikumi {
    /// The width of brackets, quotes, commas and full stops inside a line, in em.
    fn width(self) -> f64 {
        if self == Mojikumi::YakumonoHankaku {
            0.5
        } else {
            1.0
        }
    }
}

/// Where a run sits across its line when it is smaller than the line's largest (the Character
/// panel's Character Alignment menu). In vertical type, top is right and bottom is left.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CharacterAlignment {
    /// The orientation's own: the Roman baseline in horizontal type, the em box's center in
    /// vertical type.
    #[default]
    Default,
    /// On the line's baseline.
    RomanBaseline,
    /// The em box's top on the top of the largest one's.
    EmBoxTop,
    /// The em box's center on the center of the largest one's.
    EmBoxCenter,
    /// The em box's bottom on the bottom of the largest one's.
    EmBoxBottom,
    /// The ICF box's top on the same point of the largest em box: the font's `BASE` table's
    /// `icft`, else 5 % of the em below its top.
    IcfTop,
    /// The ICF box's bottom on the same point of the largest em box: the font's `BASE` table's
    /// `icfb`, else 5 % of the em above its bottom.
    IcfBottom,
}

/// Where the punctuation a mojikumi set spaces has its ink, which says on which side it loses or
/// gains room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Punctuation {
    /// Opening brackets and quotes: the ink in the right half, the blank half before it.
    Opening,
    /// Closing brackets and quotes, commas and full stops: the ink in the left half.
    Closing,
    /// Middle dots, colons and semicolons: the ink in the middle.
    Middle,
}

/// The class of `c`, if a mojikumi set spaces it.
fn punctuation(c: char) -> Option<Punctuation> {
    match c {
        '「' | '『' | '（' | '【' | '〈' | '《' | '〔' | '［' | '｛' | '‘' | '“' | '〘' | '〖' => {
            Some(Punctuation::Opening)
        }
        '」' | '』' | '）' | '】' | '〉' | '》' | '〕' | '］' | '｝' | '’' | '”' | '〙' | '〗'
        | '、' | '，' | '。' | '．' => Some(Punctuation::Closing),
        '・' | '：' | '；' => Some(Punctuation::Middle),
        _ => None,
    }
}

/// Which of the marks `a` and `b`, in a row, loses half an em in the full-width sets: `Some(true)`
/// the first, `Some(false)` the second, `None` neither.
fn shared(a: char, b: char) -> Option<bool> {
    use Punctuation::{Closing, Middle, Opening};
    match (punctuation(a)?, punctuation(b)?) {
        (Closing, Opening | Closing) => Some(true),
        (Closing, Middle) if !matches!(a, '。' | '．') => Some(true),
        (Opening | Middle, Opening) => Some(false),
        _ => None,
    }
}

/// Whether `c` is a Chinese or Japanese letter, or a Korean one: ideographs, kana and Hangul.
fn is_east_asian_letter(c: char) -> bool {
    matches!(
        u32::from(c),
        0x1100..=0x11FF
            | 0x3040..=0x30FF
            | 0x3130..=0x318F
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xA960..=0xA97F
            | 0xAC00..=0xD7AF
            | 0xF900..=0xFAFF
    )
}

/// Whether `c` is a Western character for the quarter em the mojikumi sets put next to Japanese:
/// Latin, digits and their punctuation, not spaces.
fn is_western(c: char) -> bool {
    u32::from(c) < 0x0250 && !c.is_whitespace() && !c.is_control()
}

/// Whether the font is a Japanese one: its OS/2 code pages list Japanese (bit 17) and not Korean
/// (bits 19 and 21), as Korean fonts often list their neighbors' code pages too.
fn is_japanese_font(instance: &Instance) -> bool {
    let pages = instance
        .font()
        .face()
        .ok()
        .and_then(|face| face.os2().ok())
        .and_then(|os2| os2.ul_code_page_range_1())
        .unwrap_or(0);
    let bit = |n: u32| pages >> n & 1 == 1;
    bit(17) && !bit(19) && !bit(21)
}

/// The ICF box's bottom and top, as fractions of the em box from its bottom: the `BASE` table's
/// `icfb` and `icft` for Han, kana or the default script, else a 5 % inset.
fn icf(instance: &Instance) -> (f64, f64) {
    let inset = (0.05, 0.95);
    let Ok(face) = instance.font().face() else {
        return inset;
    };
    let Ok(base) = face.base() else {
        return inset;
    };
    let base = BaseInstance::with_coords(base, instance.coords());
    let upem = f64::from(instance.font().units_per_em());
    let at = |tag: &[u8; 4]| {
        [b"hani", b"kana", b"DFLT"].iter().find_map(|script| {
            base.baseline(Tag::new(tag), BaseAxis::Horizontal, Tag::new(script))
                .map(|v| v.to_f64() / upem)
        })
    };
    let bottom = f64::from(vertical::em_top(instance)) - 1.0;
    match (at(b"icfb"), at(b"icft")) {
        (Some(b), Some(t)) if t > b => (b - bottom, t - bottom),
        _ => inset,
    }
}

impl CharacterAlignment {
    /// How far a run in `font` at `size` is moved up (right, in a column) on a line whose largest
    /// size is `largest`.
    pub(crate) fn shift(self, font: &Instance, size: f64, largest: f64, vertical: bool) -> f64 {
        if self == CharacterAlignment::Default || largest <= size {
            return 0.0;
        }
        // Points of the em box, as fractions of it from its bottom (left, in a column).
        let roman = 1.0 - f64::from(vertical::em_top(font));
        let point = match self {
            CharacterAlignment::Default | CharacterAlignment::RomanBaseline => roman,
            CharacterAlignment::EmBoxTop => 1.0,
            CharacterAlignment::EmBoxCenter => 0.5,
            CharacterAlignment::EmBoxBottom => 0.0,
            CharacterAlignment::IcfTop => icf(font).1,
            CharacterAlignment::IcfBottom => icf(font).0,
        };
        let default = if vertical { 0.5 } else { roman };
        (point - default) * (largest - size)
    }

    /// Photoshop's number for the alignment (`StyleRunAlignment`): 0 em box bottom, 1 ICF bottom,
    /// 2 the Roman baseline, 3 the em box's center, 4 ICF top, 5 em box top. In vertical type 2
    /// and 3 trade places, 2 staying the orientation's own.
    pub(crate) fn number(self, vertical: bool) -> i64 {
        use CharacterAlignment as A;
        match (self, vertical) {
            (A::EmBoxBottom, _) => 0,
            (A::IcfBottom, _) => 1,
            (A::Default, _) | (A::RomanBaseline, false) | (A::EmBoxCenter, true) => 2,
            (A::RomanBaseline, true) | (A::EmBoxCenter, false) => 3,
            (A::IcfTop, _) => 4,
            (A::EmBoxTop, _) => 5,
        }
    }
}

/// Space a character gains before and after it (negative when it loses some): `before` and
/// `after` in em of its size, scaled as its advances are, and `gap` in pixels, unscaled.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Spacing {
    pub(super) before: f64,
    pub(super) after: f64,
    pub(super) gap: f64,
}

/// The spacing of each of a line's `clusters`, in drawing order, under mojikumi set `set` and,
/// in horizontal type, each span's tsume.
pub(super) fn spacing(
    spans: &[Span],
    clusters: &[Cluster],
    set: Mojikumi,
    vertical: bool,
) -> Vec<Spacing> {
    let mut out = vec![Spacing::default(); clusters.len()];
    // A cluster's width as shaped, in em.
    let natural = |c: &Cluster| c.glyphs.iter().map(|g| f64::from(g.advance)).sum::<f64>();
    let japanese: Vec<bool> = spans
        .iter()
        .map(|s| set != Mojikumi::None && is_japanese_font(&s.style.font))
        .collect();
    // The class of a cluster's mark, when the set spaces it.
    let mark = |c: &Cluster| {
        c.character
            .filter(|_| japanese[c.span])
            .and_then(punctuation)
    };
    // Gains `delta` em on the side the mark's class says.
    let widen = |s: &mut Spacing, class: Punctuation, delta: f64| match class {
        Punctuation::Opening => s.before += delta,
        Punctuation::Closing => s.after += delta,
        Punctuation::Middle => {
            s.before += delta / 2.0;
            s.after += delta / 2.0;
        }
    };
    if set != Mojikumi::None {
        for (c, s) in clusters.iter().zip(&mut out) {
            if let Some(class) = mark(c) {
                let width = if class == Punctuation::Middle {
                    1.0
                } else {
                    set.width()
                };
                widen(s, class, width - natural(c));
            }
        }
        if set.width() >= 1.0 {
            for i in 1..clusters.len() {
                let (Some(a), Some(b)) = (clusters[i - 1].character, clusters[i].character) else {
                    continue;
                };
                let Some(first) = shared(a, b) else {
                    continue;
                };
                let k = if first { i - 1 } else { i };
                let Some(class) = mark(&clusters[k]) else {
                    continue;
                };
                // Only a mark still about an em wide: one already halved by its other neighbor
                // keeps its half.
                let s = &mut out[k];
                if natural(&clusters[k]) + s.before + s.after >= 0.75 {
                    widen(s, class, -0.5);
                }
            }
        }
        let gyomatsu = matches!(
            set,
            Mojikumi::GyomatsuYakumonoHankaku | Mojikumi::GyomatsuYakumonoZenkaku
        );
        let content = |c: &Cluster| c.kind == Kind::Other;
        if let Some(first) = clusters.iter().position(content) {
            if gyomatsu && mark(&clusters[first]) == Some(Punctuation::Opening) {
                out[first].before -= 0.5;
            }
        }
        if let Some(last) = clusters.iter().rposition(content) {
            let closing = mark(&clusters[last]) == Some(Punctuation::Closing);
            if set == Mojikumi::GyomatsuYakumonoHankaku && closing {
                out[last].after -= 0.5;
            }
        }
        if !vertical {
            for i in 1..clusters.len() {
                let (a, b) = (&clusters[i - 1], &clusters[i]);
                let (Some(x), Some(y)) = (a.character, b.character) else {
                    continue;
                };
                let japanese_then_western =
                    is_east_asian_letter(x) && is_western(y) && japanese[a.span];
                let western_then_japanese =
                    is_western(x) && is_east_asian_letter(y) && japanese[b.span];
                if japanese_then_western || western_then_japanese {
                    out[i - 1].gap += 0.25 * a.size;
                }
            }
        }
    }
    if !vertical {
        for (c, s) in clusters.iter().zip(&mut out) {
            let tsume = f64::from(spans[c.span].style.tsume);
            // Punctuation a mojikumi set spaced keeps its width.
            let spaced = s.before != 0.0 || s.after != 0.0;
            if tsume <= 0.0 || spaced || c.kind != Kind::Other || c.glyphs.len() != 1 {
                continue;
            }
            let g = &c.glyphs[0];
            if let Some((left, right)) = side_bearings(&spans[c.span].style.font, g.id) {
                s.before -= tsume * left;
                s.after -= tsume * (f64::from(g.advance) - right).max(0.0);
            }
        }
    }
    out
}

/// Where the glyph's ink starts and ends, in em from its origin, the start no less than 0;
/// `None` for a glyph without ink.
fn side_bearings(instance: &Instance, id: u32) -> Option<(f64, f64)> {
    let (x0, _, x1, _) = vertical::ink_across(instance, id)?;
    let upem = f64::from(instance.font().units_per_em());
    Some((f64::from(x0).max(0.0) / upem, f64::from(x1) / upem))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_in_a_row_share_half_an_em() {
        assert_eq!(shared('。', '「'), Some(true));
        assert_eq!(shared('」', '、'), Some(true));
        assert_eq!(shared('「', '「'), Some(false));
        assert_eq!(shared('」', '・'), Some(true));
        assert_eq!(shared('、', '・'), Some(true));
        assert_eq!(shared('。', '・'), None);
        assert_eq!(shared('・', '「'), Some(false));
        assert_eq!(shared('・', '」'), None);
        assert_eq!(shared('？', '！'), None);
        assert_eq!(shared('漢', '「'), None);
    }

    #[test]
    fn alignment_numbers_trade_places_in_vertical_type() {
        use CharacterAlignment as A;
        assert_eq!(A::Default.number(false), 2);
        assert_eq!(A::Default.number(true), 2);
        assert_eq!(A::RomanBaseline.number(true), 3);
        assert_eq!(A::EmBoxCenter.number(true), 2);
        assert_eq!(A::EmBoxCenter.number(false), 3);
    }
}
