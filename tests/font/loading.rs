//! Loading and validation, names, axes and coverage.

use super::*;
use sazba::{NamedInstance, OutlineKind};

#[test]
fn font_loads_with_its_names() {
    let f = test_font("NotoSans-Regular.ttf");
    assert_eq!(
        (f.postscript_name(), f.family(), f.style()),
        ("NotoSans-Regular", "Noto Sans", "Regular")
    );
    assert_eq!(f.units_per_em(), 1000);
    assert_eq!(f.kind(), OutlineKind::TrueType);
    assert_eq!((f.index(), f.path().is_some()), (0, true));
    assert!(
        f.axes().is_empty() && f.named_instances().is_empty(),
        "a static font has no axes"
    );
}

#[test]
fn font_loads_from_bytes_without_a_path() {
    let f = Font::from_bytes(std::fs::read(path("NotoSansJP-Regular.ttf")).unwrap()).unwrap();
    assert_eq!(f.postscript_name(), "NotoSansJP-Regular");
    assert_eq!(f.path(), None);
}

#[test]
fn every_test_font_loads() {
    for name in [
        "Estedad-Subset.ttf",
        "NotoSans-Variable.ttf",
        "NotoSansArabic-Medium.ttf",
        "NotoSansKR-Regular.ttf",
    ] {
        let f = test_font(name);
        assert!(
            !f.postscript_name().is_empty() && !f.postscript_name().contains(' '),
            "{name}: {f:?}"
        );
    }
}

#[test]
fn the_outline_kind_is_read_from_the_tables() {
    for (name, kind) in [
        ("NotoSans-Regular.ttf", OutlineKind::TrueType),
        ("CffSans-Subset.otf", OutlineKind::Cff),
        ("Cff2Serif-Variable.otf", OutlineKind::Cff2),
    ] {
        assert_eq!(test_font(name).kind(), kind, "{name}");
    }
}

#[test]
fn a_single_font_file_has_one_face() {
    let data = std::fs::read(path("NotoSans-Regular.ttf")).unwrap();
    assert_eq!(Font::faces(&data).unwrap(), ["NotoSans-Regular"]);
    assert!(
        Font::from_collection_bytes(data, 1)
            .unwrap_err()
            .to_string()
            .contains("no face 1")
    );
}

#[test]
fn files_that_arent_fonts_are_refused() {
    for data in [
        vec![],
        vec![0u8; 3],
        b"OTTO\0\0\0\0garbage".to_vec(),
        vec![0xFF; 4096],
    ] {
        assert!(Font::from_bytes(data).is_err());
    }
    assert!(refusal(b"wOF2\0\0\0\0".to_vec()).contains("web fonts"));
    assert!(Font::from_file(path("missing.ttf")).is_err_and(|e| matches!(e, sazba::Error::Io(_))));
}

#[test]
fn damaged_and_implausible_fonts_are_refused() {
    let noto = std::fs::read(path("NotoSans-Regular.ttf")).unwrap();
    // Truncated: refused when loaded, not drawn as .notdef later.
    assert!(refusal(noto[..noto.len() / 2].to_vec()).contains("damaged font"));
    // A required table renamed away.
    let mut no_cmap = noto.clone();
    let cmap = record(&noto, b"cmap");
    no_cmap[cmap..cmap + 4].copy_from_slice(b"xmap");
    assert!(refusal(no_cmap).contains("no 'cmap' table"));
    // Implausible: 5 units per em.
    let mut bad_upem = noto.clone();
    put(&mut bad_upem, table(&noto, b"head") + 18, 5);
    assert!(refusal(bad_upem).contains("unitsPerEm 5 out of range"));
}

#[test]
fn an_empty_table_may_point_anywhere() {
    // An empty `post` table whose offset is past the end of the file: not a truncation.
    let mut data = std::fs::read(path("NotoSans-Regular.ttf")).unwrap();
    let post = record(&data, b"post");
    data[post + 8..post + 16].copy_from_slice(&[0xFF, 0xFF, 0xFF, 0xF0, 0, 0, 0, 0]);
    assert!(Font::from_bytes(data).is_ok());
}

#[test]
fn missing_characters_are_reported_at_their_offsets() {
    let f = test_font("NotoSans-Regular.ttf");
    assert!(f.has_glyph('A'));
    assert!(!f.has_glyph('漢'), "Noto Sans has no Han glyphs");
    // A line break is never drawn, so never missing; the Han character is, at byte 2.
    assert_eq!(f.missing("A\n漢"), vec![(2, '漢')]);
    // Nor are invisible format characters: a zero-width joiner, a variation selector.
    assert_eq!(f.missing("a\u{200D}b\u{FE0F}"), vec![]);
    // Tabs and line breaks aren't drawn; other controls are, as the missing-glyph box.
    assert_eq!(f.missing("a\t\u{1}\r"), vec![(2, '\u{1}')]);
}

#[test]
fn font_reports_the_substitution_features_it_has() {
    let f = test_font("NotoSans-Regular.ttf");
    for tag in [b"liga", b"smcp", b"onum", b"zero"] {
        assert!(f.has_gsub_feature(tag), "{}", String::from_utf8_lossy(tag));
    }
    for tag in [b"swsh", b"dlig", b"zzzz"] {
        assert!(!f.has_gsub_feature(tag), "{}", String::from_utf8_lossy(tag));
    }
}

#[test]
fn font_equals_its_clones_not_a_reload() {
    let a = test_font("NotoSans-Regular.ttf");
    let b = test_font("NotoSans-Regular.ttf");
    assert_eq!(a, a.clone());
    assert_ne!(a, b, "the same file loaded twice is two fonts");
}

#[test]
fn variable_font_has_its_axes_and_named_styles() {
    let f = test_font("NotoSans-Variable.ttf");
    let axes: Vec<(&str, f32, f32, f32)> = f
        .axes()
        .iter()
        .map(|a| (a.tag.as_str(), a.min, a.default, a.max))
        .collect();
    assert_eq!(
        axes,
        [("wght", 100.0, 400.0, 900.0), ("wdth", 62.5, 100.0, 100.0)]
    );
    let named = f.named_instances();
    assert_eq!(named.len(), 9);
    assert_eq!(
        named[0],
        NamedInstance {
            name: "Thin".to_string(),
            coords: vec![("wght".to_string(), 100.0), ("wdth".to_string(), 100.0)]
        }
    );
}

/// Noto Sans with its name records `ids` given an unused name ID, as if it didn't have them.
fn without_names(ids: &[u16]) -> Vec<u8> {
    let mut data = std::fs::read(path("NotoSans-Regular.ttf")).unwrap();
    let name = table(&data, b"name");
    let count = usize::from(u16::from_be_bytes([data[name + 2], data[name + 3]]));
    for r in (0..count).map(|i| name + 6 + 12 * i) {
        let id = u16::from_be_bytes([data[r + 6], data[r + 7]]);
        if ids.contains(&id) {
            put(&mut data, r + 6, 300);
        }
    }
    data
}

#[test]
fn a_font_without_a_family_or_postscript_name_is_refused() {
    // A PSD finds a font by these names: a font without them couldn't be found again.
    assert!(refusal(without_names(&[1, 16])).contains("no family name"));
    assert!(refusal(without_names(&[6])).contains("no PostScript name"));
    assert!(Font::faces(&without_names(&[6])).is_err());
    // Without a style name, the style is "Regular".
    let f = Font::from_bytes(without_names(&[2, 17])).unwrap();
    assert_eq!(f.style(), "Regular");
}

#[test]
fn a_font_with_too_many_axes_is_refused() {
    // `fvar`'s axis count (at byte 8) raised from 2 to 21: more axes than any real font has.
    let mut data = std::fs::read(path("NotoSans-Variable.ttf")).unwrap();
    let fvar = table(&data, b"fvar");
    put(&mut data, fvar + 8, 21);
    assert!(refusal(data).contains("too many variation axes (21; at most 20)"));
}

#[test]
fn a_damaged_table_is_refused_when_loaded() {
    // A GSUB table cut to 2 bytes, inside the file but too short for its header.
    let mut data = std::fs::read(path("NotoSans-Regular.ttf")).unwrap();
    let gsub = record(&data, b"GSUB");
    data[gsub + 12..gsub + 16].copy_from_slice(&2u32.to_be_bytes());
    assert!(refusal(data).contains("table 'GSUB'"));
}

#[test]
fn a_gsub_table_without_lists_has_no_features() {
    // A GSUB header whose script, feature and lookup lists are all null offsets.
    let mut data = std::fs::read(path("NotoSans-Regular.ttf")).unwrap();
    let gsub = table(&data, b"GSUB");
    data[gsub + 4..gsub + 10].fill(0);
    let empty = Font::from_bytes(data).unwrap();
    assert!(!empty.has_gsub_feature(b"liga"));
    // Its text is drawn as with substitutions turned off.
    let draw = |font: &Font, substitutes: bool| {
        let style = sazba::CharacterStyle {
            ligatures: substitutes,
            contextual_alternates: substitutes,
            ..sazba::CharacterStyle::new(font, 40.0)
        };
        let mut doc = sazba::Document::new(sazba::Canvas::new(100, 60)).unwrap();
        let text = sazba::Text::new("fi ff", style);
        doc.add(sazba::Layer::text(text, (5.0, 45.0))).unwrap();
        doc.composite().unwrap().pixels().to_vec()
    };
    let noto = test_font("NotoSans-Regular.ttf");
    assert_eq!(draw(&empty, true), draw(&noto, false));
    assert_ne!(draw(&noto, true), draw(&noto, false));
}

#[test]
fn fonts_are_shared_across_threads() {
    fn send_sync<T: Send + Sync>() {}
    send_sync::<Font>();
}
