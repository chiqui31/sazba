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
//!   * Middle dots, colons and semicolons are a full em under every set. A middle dot that ends a
//!     line loses the quarter em after it, under every set but Yakumono Zenkaku.
//!   * Every set puts a quarter em between an East Asian letter (ideograph, kana, Hangul) and a
//!     Western character (letter, digit or punctuation; not a space), either way round, in
//!     horizontal type.
//!   * A set places the marks it spaces from their em boxes, and a kana or ideograph after a
//!     closing mark at a full em; it takes the other characters' widths as they are shaped, so
//!     with metrics kerning the font's proportional widths (`palt`, `vpal`) apply to them.
//!   * How a justified line widens that spacing, and how a line that takes in a character its
//!     kinsoku set keeps off the next line narrows it, is told at [`Aki`].
//! * **Tsume** removes a share of each character's side bearings, in horizontal type.
//! * **Character alignment** moves a run smaller than the line's largest across the line, so that
//!   a point of its em box (or of its ideographic character face, the ICF box) meets the same
//!   point of the largest one's.

use skrifa::raw::TableProvider;
use skrifa::raw::tables::base::{BaseAxis, BaseInstance};
use skrifa::raw::types::Tag;

use super::{Cluster, Kind, Span, vertical};
use crate::Instance;

/// A mojikumi set: how Japanese punctuation is spaced (the Mojikumi menu of the Paragraph panel's
/// East Asian features).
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
    /// Whether a middle dot that ends a line loses the quarter em after it: under every set but
    /// Yakumono Zenkaku.
    fn trims_middle(self) -> bool {
        !matches!(self, Mojikumi::None | Mojikumi::YakumonoZenkaku)
    }

    /// The width of brackets, quotes, commas and full stops inside a line, in em.
    fn width(self) -> f64 {
        if self == Mojikumi::YakumonoHankaku {
            0.5
        } else {
            1.0
        }
    }
}

/// A kinsoku set: the characters a line may not start or end with (the Kinsoku menu of the
/// Paragraph panel's East Asian features).
///
/// A line in a box doesn't end before a character its set forbids at a line's start (closing
/// brackets, full stops and commas, middle dots, small kana), after one it forbids at a line's
/// end (opening brackets), or between two ellipses or dashes of the same kind: both composers
/// break it at an earlier place, pushing the character onto the next line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kinsoku {
    /// None: a line may start or end with any character.
    #[default]
    None,
    /// JIS Maximum (Hard): JIS X 4051's characters.
    Hard,
    /// JIS Weak (Soft): fewer, a line may start with small kana and the long vowel mark.
    Soft,
}

impl Kinsoku {
    /// The characters a line may not start with, that it may not end with, and that may not be
    /// split when two are in a row; then the punctuation the set lets Photoshop's burasagari hang
    /// past a line's end.
    pub(crate) fn characters(self) -> [&'static str; 4] {
        const HANGING: &str = "、。，．";
        const UNSPLIT: &str = "—‥…";
        match self {
            Kinsoku::None => ["", "", "", ""],
            Kinsoku::Hard => [
                "!),.:;?]}¢—’”‰℃℉、。々〉》」』】〕ぁぃぅぇぉっゃゅょゎ゛゜ゝゞァィゥェォッャュョヮヵヶ\
                 ・ーヽヾ！％），．：；？］｝",
                "([{£§‘“〈《「『【〒〔＃＄（＠［｛￥",
                UNSPLIT,
                HANGING,
            ],
            Kinsoku::Soft => [
                "’”、。々〉》」』】〕ゝゞ・ヽヾ！），．：；？］｝",
                "‘“〈《「『【〔（［｛",
                UNSPLIT,
                HANGING,
            ],
        }
    }

    /// Whether `c` may hang past a line's end under `burasagari`: a full stop or comma the set
    /// lists as hanging.
    pub(crate) fn hangs(self, burasagari: Burasagari, c: char) -> bool {
        burasagari != Burasagari::None && self.characters()[3].contains(c)
    }

    /// Whether a line may not end between `a` and `b`: `b` may not start one, `a` may not end
    /// one, or both are the same character that may not be split.
    pub(crate) fn forbids(self, a: char, b: char) -> bool {
        let [start, end, unsplit, _] = self.characters();
        start.contains(b) || end.contains(a) || (a == b && unsplit.contains(a))
    }
}

/// How a line keeps a character its kinsoku set forbids off its start or end (the Paragraph
/// panel menu's Kinsoku Shori).
///
/// Under Push In First, a line in a paragraph with a mojikumi set may take in a character its
/// kinsoku set keeps off the next line's start, the space the set puts around its marks giving
/// the room: the quarters around middle dots, the blank half of full-width marks and an eighth of
/// an em of each quarter between Japanese and Western characters. Without a set, or under the
/// other orders, the character is pushed onto the next line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KinsokuOrder {
    /// Push In First: the character is pulled back onto the line before it first.
    #[default]
    PushInFirst,
    /// Push Out First: the character is pushed onto the next line first.
    PushOutFirst,
    /// Push Out Only: the character is always pushed onto the next line.
    PushOutOnly,
}

/// Whether a full stop or comma that ends a line may hang past its end instead of moving to the
/// next line (the Paragraph panel menu's Burasagari).
///
/// It needs a kinsoku set, and hangs the marks the set lists as hanging (`、。，．`): such a mark
/// that doesn't fit at a line's end stays on the line, past its edge, and the line's other
/// characters are spread so that the mark starts at the edge. Regular leaves a justified line
/// as it is instead, the mark hanging where it ends. Lines break alike under both modes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Burasagari {
    /// None: punctuation doesn't hang.
    #[default]
    None,
    /// Regular: a justified line is left as it is, the mark hanging where it ends.
    Regular,
    /// Force: the line's other characters are spread so that the mark starts at the edge.
    Force,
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
/// `after` in em of its size, scaled as its advances are, and `gap` in pixels, unscaled. Under a
/// mojikumi set, also how that space may change: in em, scaled as `before` and `after` are.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Spacing {
    pub(super) before: f64,
    pub(super) after: f64,
    pub(super) gap: f64,
    /// The space before and after it a justified line widens first (see [`Aki`]).
    pub(super) stretch: (f64, f64),
    /// The space before and after a middle dot that a line may lose to take in a character its
    /// kinsoku set keeps off the next line's start.
    pub(super) dot: (f64, f64),
    /// The space before and after another mark that such a line may lose.
    pub(super) shrink: (f64, f64),
    /// The space after it that such a line may lose when it is the line's last character.
    pub(super) end: f64,
    /// How much of a justified line's remaining slack the gap after it takes, as a width in em:
    /// 0 where none goes.
    pub(super) share: f64,
}

/// What a mojikumi set lets a line do with the space around its marks, in pixels.
///
/// * A justified line widens the blank half of each bracket, quote and comma that Yakumono
///   Hankaku sets half an em wide, back to a full em, and each quarter em between Japanese and
///   Western characters, up to half an em; each in proportion to its room. The rest of its
///   slack goes to the gaps between its characters, in proportion to the width of the one
///   before (a kana or ideograph's a full em): none next to a mark the set spaces, save after a
///   full stop set half an em wide, nor next to an exclamation or question mark.
/// * A line that takes in a character its kinsoku set forbids at a line's start, the order being
///   [`KinsokuOrder::PushInFirst`], loses first the quarters around its middle dots, that
///   character's quarter before it included; then the blank half of each mark a full em wide and
///   an eighth of an em of each quarter between Japanese and Western characters, in proportion to
///   their rooms; last, the blank half of a closing mark that ends it under Gyomatsu Yakumono
///   Zenkaku.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Aki {
    /// What a justified line may widen it by first.
    pub(super) stretch: f64,
    /// What it may lose inside a line that takes a character in, around a middle dot.
    pub(super) dots: f64,
    /// What it may lose inside such a line around another mark, or beside a Western character.
    pub(super) shrink: f64,
    /// What it may lose as the character taken in, before it.
    pub(super) lead: f64,
    /// What it may lose after it as the last character of such a line.
    pub(super) end: f64,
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
        // A mark is set from its em box, without the offset the font's proportional widths give
        // it: its blank part trimmed to the width the set gives it.
        for (c, s) in clusters.iter().zip(&mut out) {
            if let Some(class) = mark(c) {
                let width = if class == Punctuation::Middle {
                    1.0
                } else {
                    set.width()
                };
                let offset = c.glyphs.first().map_or(0.0, |g| f64::from(g.x_offset));
                let trim = match class {
                    Punctuation::Opening => width - 1.0,
                    Punctuation::Closing => 0.0,
                    Punctuation::Middle => (width - 1.0) / 2.0,
                };
                s.before = trim - offset;
                s.after = width - s.before - natural(c);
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
            if mark(&clusters[last]) == Some(Punctuation::Middle) && set.trims_middle() {
                out[last].after -= 0.25;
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
        // A kana or ideograph after a closing mark is set at a full em, without the font's
        // proportional width.
        for k in 1..clusters.len() {
            let (a, c) = (&clusters[k - 1], &clusters[k]);
            let letter = c.character.is_some_and(is_east_asian_letter) && japanese[c.span];
            if mark(a) == Some(Punctuation::Closing) && letter && c.glyphs.len() == 1 {
                let offset = f64::from(c.glyphs[0].x_offset);
                out[k].before = -offset;
                out[k].after = 1.0 - out[k].before - natural(c);
            }
        }
        rooms(clusters, set, &mark, &mut out);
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

/// Sets how the spacing `out` of `clusters` under mojikumi set `set` may change (see [`Aki`]),
/// `mark` giving the class of a cluster's mark when the set spaces it.
fn rooms(
    clusters: &[Cluster],
    set: Mojikumi,
    mark: &dyn Fn(&Cluster) -> Option<Punctuation>,
    out: &mut [Spacing],
) {
    let natural = |c: &Cluster| c.glyphs.iter().map(|g| f64::from(g.advance)).sum::<f64>();
    let full_stop = |c: &Cluster| matches!(c.character, Some('。' | '．'));
    let bang = |c: &Cluster| matches!(c.character, Some('！' | '？' | '‼' | '⁇' | '⁈' | '⁉'));
    for (k, c) in clusters.iter().enumerate() {
        let width = natural(c) + out[k].before + out[k].after;
        let class = mark(c);
        let s = &mut out[k];
        match class {
            Some(Punctuation::Middle) => s.dot = (0.25, 0.25),
            Some(side) => {
                let room = (width - 0.5).max(0.0);
                let stretch = match set == Mojikumi::YakumonoHankaku && !full_stop(c) {
                    true => (1.0 - width).max(0.0),
                    false => 0.0,
                };
                if side == Punctuation::Opening {
                    (s.shrink, s.stretch) = ((room, 0.0), (stretch, 0.0));
                } else {
                    (s.shrink, s.stretch) = ((0.0, room), (0.0, stretch));
                    if set == Mojikumi::GyomatsuYakumonoZenkaku {
                        s.end = room;
                    }
                }
            }
            None => {}
        }
        // The gap after it, widened in proportion to its width, unless a mark is next to it.
        let next = clusters.get(k + 1);
        let before_mark = next.is_some_and(|n| bang(n) || mark(n).is_some());
        let after_mark = match class {
            Some(Punctuation::Closing) => !(full_stop(c) && set == Mojikumi::YakumonoHankaku),
            Some(_) => true,
            None => bang(c),
        };
        // Its width as set, a kana or ideograph's a full em whatever its proportional width.
        let em = match c.character.is_some_and(is_east_asian_letter) {
            true => 1.0,
            false => width,
        };
        s.share = match before_mark || after_mark || s.gap > 0.0 {
            true => 0.0,
            false => em,
        };
    }
}

/// How far a line's Japanese spacing moves within its rooms (see [`Aki`]): each a share of its
/// room, from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Moved {
    pub(super) stretch: f64,
    pub(super) dots: f64,
    pub(super) shrink: f64,
    pub(super) end: f64,
}

impl Moved {
    /// The spacing as the set gives it.
    pub(super) const NONE: Moved = Moved {
        stretch: 0.0,
        dots: 0.0,
        shrink: 0.0,
        end: 0.0,
    };

    /// What a line whose text is `over` pixels longer than its room loses, its rooms adding up to
    /// `rooms` (see [`Aki`]): the rooms around its middle dots first, then those around its other
    /// marks, then the one after its last character; as much as fits in them.
    pub(super) fn shrunk(over: f64, rooms: Aki) -> Moved {
        let mut left = over.max(0.0);
        let mut take = |room: f64| {
            if room <= 0.0 {
                return 0.0;
            }
            let taken = left.min(room);
            left -= taken;
            taken / room
        };
        let dots = take(rooms.dots + rooms.lead);
        let shrink = take(rooms.shrink);
        let end = take(rooms.end);
        Moved {
            stretch: 0.0,
            dots,
            shrink,
            end,
        }
    }
}

/// How much shorter each of a line's `clusters`, spaced as `spacing` says under mojikumi set
/// `set`, is when it starts a line and when it ends one, in em: a Gyomatsu set halves an opening
/// mark that starts a line, and Gyomatsu Yakumono Hankaku a closing mark that ends one, down to
/// half an em (a mark halved already, as the line's first or last or beside another mark, keeps
/// its half).
pub(super) fn edges(
    spans: &[Span],
    clusters: &[Cluster],
    set: Mojikumi,
    spacing: &[Spacing],
) -> Vec<(f64, f64)> {
    let gyomatsu = matches!(
        set,
        Mojikumi::GyomatsuYakumonoHankaku | Mojikumi::GyomatsuYakumonoZenkaku
    );
    clusters
        .iter()
        .zip(spacing)
        .map(|(c, s)| {
            let class = c
                .character
                .filter(|_| set != Mojikumi::None && is_japanese_font(&spans[c.span].style.font))
                .and_then(punctuation);
            if class == Some(Punctuation::Middle) && set.trims_middle() {
                return (0.0, 0.25);
            }
            let class = class.filter(|_| gyomatsu);
            let width =
                c.glyphs.iter().map(|g| f64::from(g.advance)).sum::<f64>() + s.before + s.after;
            let trim = (width - 0.5).max(0.0);
            match class {
                Some(Punctuation::Opening) => (trim, 0.0),
                Some(Punctuation::Closing) if set == Mojikumi::GyomatsuYakumonoHankaku => {
                    (0.0, trim)
                }
                _ => (0.0, 0.0),
            }
        })
        .collect()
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
