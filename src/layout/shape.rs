//! Shaping: the glyphs that draw text, and where each one goes.
//!
//! The text is shaped whole, as one line, by HarfRust (the Rust port of HarfBuzz): characters
//! become glyphs through the font's `cmap`, then its `GSUB` substitutions (ligatures, contextual
//! forms, Arabic joining) and `GPOS` positions (kerning, mark placement) apply. One script and one
//! direction are used for all of it: the script of its first character that has one, and that
//! script's direction (left to right when no character has a script). Chinese, Japanese and
//! Korean text is shaped without contextual alternates (`calt`), as Photoshop shapes it.

use crate::{Error, Instance, Language, Result, font::tag_of};

/// A glyph placed by shaping. Distances are in em (multiply by the type size in pixels), `y`
/// upward.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Glyph {
    /// The glyph's index in the font; 0, `.notdef`, for a character the font doesn't map.
    pub id: u32,
    /// The byte offset in the text of the first character the glyph draws:
    /// the glyphs of a ligature share it, as do a letter and the marks placed on it.
    pub cluster: usize,
    /// How far the pen moves after the glyph: across, or down a column when shaped top to
    /// bottom.
    pub advance: f32,
    /// How far the glyph is drawn from the pen, across.
    pub x_offset: f32,
    /// How far the glyph is drawn from the pen, up.
    pub y_offset: f32,
}

/// Shapes `text` as one line with `instance`, the font at its location, in `language`: its glyphs
/// in the order they are drawn, left to right (right-to-left text's last character first). The
/// language picks the font's forms for it (`locl`).
///
/// `features` turns OpenType features on or off for the whole text: a tag and a value,
/// 1 on and 0 off, or an alternate's number (`[("liga", 0), ("ss01", 1)]`).
/// Those the shaper applies by default (`kern`, `liga`, the forms of the script…) stay on unless
/// given 0. A tag that isn't one is ignored, and so is a feature the font doesn't have.
pub(crate) fn shape<S: AsRef<str>>(
    instance: &Instance,
    text: &str,
    features: &[(S, u32)],
    language: Language,
) -> Result<Vec<Glyph>> {
    shape_in(instance, text, features, language, Flow::Guessed, &[])
}

/// The direction text is shaped in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Flow {
    /// The direction of its first character's script, left to right without one.
    Guessed,
    /// Left to right, or right to left: one bidi run's direction.
    Across { right_to_left: bool },
    /// Top to bottom: the shaper takes the font's vertical metrics and forms (`vmtx`, `vert`),
    /// each glyph's advance runs down the column, and its offsets move the cell's top center to
    /// the glyph's own origin.
    Down,
}

/// The byte ranges of `text` in Chinese, Japanese or Korean (see [`east_asian`]): text cut where
/// its script changes, spaces, digits and punctuation joining the script before them (the one
/// after them at the start).
fn east_asian_runs(text: &str) -> Vec<std::ops::Range<usize>> {
    let mut runs: Vec<std::ops::Range<usize>> = Vec::new();
    // The script of the run so far, `None` while it has only neutral characters.
    let mut current: Option<bool> = None;
    let mut start = 0;
    for (at, c) in text.char_indices() {
        let script = if east_asian(c) {
            Some(true)
        } else if c.is_alphabetic() {
            Some(false)
        } else {
            None
        };
        match (current, script) {
            (Some(a), Some(b)) if a != b => {
                if a {
                    runs.push(start..at);
                }
                start = at;
                current = script;
            }
            (None, Some(_)) => current = script,
            _ => {}
        }
    }
    if current == Some(true) {
        runs.push(start..text.len());
    }
    runs
}

/// Whether `c` is Chinese, Japanese or Korean: an ideograph, kana, Hangul, or the punctuation and
/// full-width forms set with them.
fn east_asian(c: char) -> bool {
    super::breaks::chinese_or_japanese(c)
        || matches!(
            u32::from(c),
            0x1100..=0x11FF | 0x3130..=0x318F | 0xA960..=0xA97F | 0xAC00..=0xD7FF
        )
}

/// Shapes `text` as [`shape`] does, in direction `flow`, the characters in byte ranges `fixed`
/// without the font's proportional widths (`palt`, `vpal`), and Chinese, Japanese and Korean
/// text without contextual alternates (see [`east_asian_runs`]).
pub(crate) fn shape_in<S: AsRef<str>>(
    instance: &Instance,
    text: &str,
    features: &[(S, u32)],
    language: Language,
    flow: Flow,
    fixed: &[std::ops::Range<usize>],
) -> Result<Vec<Glyph>> {
    shape_by(instance, text, features, language, flow, fixed, false)
}

/// The byte offset in `text` of the character each glyph draws, a mark's its own, the glyphs as
/// [`shape_in`] gives them.
pub(crate) fn drawn_characters<S: AsRef<str>>(
    instance: &Instance,
    text: &str,
    features: &[(S, u32)],
    language: Language,
    flow: Flow,
    fixed: &[std::ops::Range<usize>],
) -> Result<Vec<usize>> {
    let glyphs = shape_by(instance, text, features, language, flow, fixed, true)?;
    Ok(glyphs.into_iter().map(|g| g.cluster).collect())
}

/// Shapes `text` as [`shape_in`] does, each glyph's cluster the character it draws with
/// `by_character`, else the letter its marks are placed on.
fn shape_by<S: AsRef<str>>(
    instance: &Instance,
    text: &str,
    features: &[(S, u32)],
    language: Language,
    flow: Flow,
    fixed: &[std::ops::Range<usize>],
    by_character: bool,
) -> Result<Vec<Glyph>> {
    let down = flow == Flow::Down;
    let mut features: Vec<harfrust::Feature> = features
        .iter()
        .filter_map(|(tag, value)| Some(harfrust::Feature::new(tag_of(tag.as_ref())?, *value, ..)))
        .collect();
    for range in fixed {
        for tag in [b"palt", b"vpal"] {
            features.push(harfrust::Feature::new(
                harfrust::Tag::new(tag),
                0,
                range.clone(),
            ));
        }
    }
    for range in east_asian_runs(text) {
        features.push(harfrust::Feature::new(
            harfrust::Tag::new(b"calt"),
            0,
            range,
        ));
    }
    let mut buffer = harfrust::Buffer::new();
    buffer.push_str(text);
    if by_character {
        buffer.set_cluster_level(harfrust::ClusterLevel::MonotoneCharacters);
    }
    buffer.set_language(language.tag().parse().ok());
    match flow {
        Flow::Guessed => {}
        Flow::Across { right_to_left } => buffer.set_direction(if right_to_left {
            harfrust::Direction::RightToLeft
        } else {
            harfrust::Direction::LeftToRight
        }),
        Flow::Down => buffer.set_direction(harfrust::Direction::TopToBottom),
    }
    buffer.guess_segment_properties();
    let shaper = harfrust::ShaperFont::new(instance.shaper());
    harfrust::shape(
        &shaper,
        &mut buffer,
        harfrust::ShapeOptions::new().features(&features),
    )
    .map_err(|e| Error::Invalid(format!("the text can't be shaped: {e}")))?;
    let em = |units: i32| units as f32 / f32::from(instance.font().units_per_em());
    Ok(buffer
        .glyph_infos()
        .iter()
        .zip(buffer.glyph_positions())
        .map(|(info, position)| Glyph {
            id: info.glyph_id,
            cluster: info.cluster as usize,
            advance: if down {
                -em(position.y_advance)
            } else {
                em(position.x_advance)
            },
            x_offset: em(position.x_offset),
            y_offset: em(position.y_offset),
        })
        .collect())
}

/// Shaping: glyphs, advances, clusters, features and scripts, on the fonts in `tests/fonts` (OFL).
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::Font;

    fn test_font(name: &str) -> Font {
        let path = format!("{}/tests/fonts/{name}", env!("CARGO_MANIFEST_DIR"));
        Font::from_file(path).unwrap_or_else(|e| panic!("test font {name} can't be loaded: {e}"))
    }

    /// `text` shaped with `font` at its default location and `features`, in English.
    fn shaped(font: &str, text: &str, features: &[(&str, u32)]) -> Vec<Glyph> {
        shape(
            &test_font(font).default_instance(),
            text,
            features,
            Language::EnglishUsa,
        )
        .unwrap()
    }

    /// The glyph ids of `text` shaped with `font` in `language`.
    fn ids_in(font: &str, text: &str, language: Language) -> Vec<u32> {
        shape(
            &test_font(font).default_instance(),
            text,
            &[] as &[(&str, u32)],
            language,
        )
        .unwrap()
        .iter()
        .map(|g| g.id)
        .collect()
    }

    #[test]
    fn the_language_picks_the_fonts_forms_for_it() {
        // Noto Sans KR has Korean brackets, Noto Sans JP Japanese quotes (in Japanese text: quotes
        // alone have no script to look the language up in).
        let english = ids_in("NotoSansKR-Regular.ttf", "(가)", Language::EnglishUsa);
        let korean = ids_in("NotoSansKR-Regular.ttf", "(가)", Language::Korean);
        assert_ne!(english[0], korean[0]);
        assert_ne!(english[2], korean[2]);
        assert_eq!(english[1], korean[1]);
        let text = "あ\u{201c}";
        let english = ids_in("NotoSansJP-Regular.ttf", text, Language::EnglishUsa);
        let japanese = ids_in("NotoSansJP-Regular.ttf", text, Language::Japanese);
        assert_eq!(english[0], japanese[0]);
        assert_ne!(english[1], japanese[1]);
        // A language the font has no forms for draws its default ones.
        let french = ids_in("NotoSansJP-Regular.ttf", text, Language::French);
        assert_eq!(english, french);
    }

    /// Each glyph's id, cluster and advance in font units (1000 per em in every test font).
    fn summary(glyphs: &[Glyph]) -> Vec<(u32, usize, i32)> {
        glyphs
            .iter()
            .map(|g| (g.id, g.cluster, (g.advance * 1000.0).round() as i32))
            .collect()
    }

    #[test]
    fn glyphs_come_with_their_advances_in_em_kerned() {
        // Noto Sans: A and V are 639 and 600 units wide, kerned 40 closer.
        let kerned = shaped("NotoSans-Regular.ttf", "AVA", &[]);
        assert_eq!(summary(&kerned), [(34, 0, 599), (55, 1, 560), (34, 2, 639)]);
        let plain = shaped("NotoSans-Regular.ttf", "AVA", &[("kern", 0)]);
        assert_eq!(summary(&plain), [(34, 0, 639), (55, 1, 600), (34, 2, 639)]);
        assert!(shaped("NotoSans-Regular.ttf", "", &[]).is_empty());
    }

    #[test]
    fn a_ligature_is_one_glyph_at_its_first_characters_cluster() {
        let glyphs = shaped("NotoSans-Regular.ttf", "fi ffi", &[]);
        assert_eq!(
            summary(&glyphs),
            [(260, 0, 602), (1, 2, 260), (262, 3, 946)]
        );
        // Ligatures off: a glyph per character.
        let glyphs = shaped("NotoSans-Regular.ttf", "fi", &[("liga", 0)]);
        assert_eq!(summary(&glyphs), [(71, 0, 344), (74, 1, 258)]);
    }

    #[test]
    fn clusters_are_byte_offsets_in_the_text() {
        // e and a combining acute are composed into é, which takes the e's cluster; x is at byte 3.
        let glyphs = shaped("NotoSans-Regular.ttf", "e\u{301}x", &[]);
        assert_eq!(summary(&glyphs), [(169, 0, 544), (89, 3, 529)]);
    }

    #[test]
    fn a_character_the_font_doesnt_map_is_notdef() {
        let glyphs = shaped("NotoSans-Regular.ttf", "a日", &[]);
        assert_eq!(
            (glyphs[0].id != 0, glyphs[1].id, glyphs[1].cluster),
            (true, 0, 1)
        );
    }

    #[test]
    fn arabic_is_joined_and_drawn_right_to_left() {
        let arabic = "NotoSansArabic-Medium.ttf";
        // سلام: drawn last letter first, each in its joining form.
        let glyphs = shaped(arabic, "سلام", &[]);
        assert_eq!(
            glyphs.iter().map(|g| g.cluster).collect::<Vec<_>>(),
            [6, 4, 2, 0]
        );
        // The initial seen isn't the isolated one.
        assert_ne!(glyphs[3].id, shaped(arabic, "س", &[])[0].id);
        // ب: the dot is a mark glyph placed under the body, without an advance of its own.
        let glyphs = shaped(arabic, "ب", &[]);
        assert_eq!(glyphs.len(), 2);
        let dot = glyphs[0];
        assert!(
            dot.cluster == 0 && dot.advance == 0.0 && dot.x_offset > 0.0 && dot.y_offset < 0.0,
            "{dot:?}"
        );
    }

    #[test]
    fn cff_and_cff2_fonts_shape_as_truetype_ones() {
        // Source Sans (CFF): A and V kerned 14 units closer; no fi ligature.
        let glyphs = shaped("CffSans-Subset.otf", "AV fi", &[]);
        assert_eq!(
            summary(&glyphs),
            [
                (2, 0, 530),
                (23, 1, 515),
                (1, 2, 200),
                (33, 3, 292),
                (36, 4, 246)
            ]
        );
        // Source Serif (CFF2): an fi ligature.
        let glyphs = shaped("Cff2Serif-Variable.otf", "fi", &[]);
        assert_eq!(summary(&glyphs), [(55, 0, 607)]);
    }

    #[test]
    fn a_variable_font_is_shaped_at_its_location() {
        // Noto Sans's a widens with the weight: 511, 561 and 623 units at 100, 400 and 900.
        let font = test_font("NotoSans-Variable.ttf");
        let advance = |wght: f32| {
            let glyphs = shape(
                &font.instance(&[("wght", wght)]),
                "a",
                &[] as &[(&str, u32)],
                Language::EnglishUsa,
            );
            (glyphs.unwrap()[0].advance * 1000.0).round() as i32
        };
        assert_eq!(
            (advance(100.0), advance(400.0), advance(900.0)),
            (511, 561, 623)
        );
    }

    #[test]
    fn features_that_arent_tags_are_ignored() {
        let glyphs = shaped(
            "NotoSans-Regular.ttf",
            "fi",
            &[("", 0), ("ligature", 0), ("zzzz", 1)],
        );
        assert_eq!(summary(&glyphs), [(260, 0, 602)]);
    }

    #[test]
    fn east_asian_text_is_shaped_without_contextual_alternates() {
        // Noto Sans KR's `calt` would set the space between two syllables 0.28 em wide: left out,
        // the space keeps its own 0.224 em.
        let glyphs = shaped("NotoSansKR-Regular.ttf", "가 나", &[("calt", 1)]);
        assert!((glyphs[1].advance - 0.224).abs() < 1e-6, "{glyphs:?}");
        // Spaces, digits and punctuation join the script before them.
        fn runs(text: &str) -> Vec<&str> {
            east_asian_runs(text)
                .into_iter()
                .map(|r| &text[r])
                .collect()
        }
        assert_eq!(runs("Hi 가 나. ok 中文 1"), ["가 나. ", "中文 1"]);
        assert_eq!(runs("… 가a"), ["… 가"]);
    }
}
