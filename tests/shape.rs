//! Shaping: glyphs, advances, clusters, features and scripts, on the fonts in `tests/fonts` (OFL).

// A failing test panics, as tests should.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sazba::{Font, Glyph, Language, shape};

fn test_font(name: &str) -> Font {
    let path = format!("{}/tests/fonts/{name}", env!("CARGO_MANIFEST_DIR"));
    Font::from_file(path, 0).unwrap_or_else(|e| panic!("test font {name} can't be loaded: {e}"))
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
