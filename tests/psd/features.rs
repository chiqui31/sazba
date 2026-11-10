//! Ligatures and alternates: the OpenType features each setting draws, and how both places keep
//! the settings.

use super::reader::Engine;
use super::{noto, one, runs};
use sazba::{CharStyle, Document, Layer, PointType};

#[test]
fn every_ligature_and_alternate_setting_is_written() {
    let all = CharStyle {
        discretionary_ligatures: true,
        swash: true,
        stylistic_alternates: true,
        titling_alternates: true,
        stylistic_sets: 1 << 3 | 1 << 19,
        ..CharStyle::new(&noto(), 20.0)
    };
    let w = one("fifl", all);
    let style = &runs(&w)[0].1;
    for name in [
        "Ligatures",
        "DLigatures",
        "ContextualLigatures",
        "Swash",
        "Titling",
        "StylisticAlternates",
    ] {
        assert_eq!(style.at(name), &Engine::Bool(true), "{name}");
    }
    let txt2 = w.model.at("6/0/0/0/0/6");
    for key in ["18", "19", "20", "25", "26", "27", "28"] {
        assert_eq!(txt2.at(key), &Engine::Bool(true), "{key}");
    }
    assert_eq!(txt2.at("85"), &Engine::Int(0x80008));
    // Photoshop's own defaults: standard ligatures and contextual alternates only.
    let plain = one("fifl", CharStyle::new(&noto(), 20.0));
    let txt2 = plain.model.at("6/0/0/0/0/6");
    let on: Vec<&str> = ["18", "19", "20", "25", "26", "27", "28"]
        .into_iter()
        .filter(|k| txt2.at(k) == &Engine::Bool(true))
        .collect();
    assert_eq!(on, ["18", "20", "27"]);
    assert_eq!(txt2.at("85"), &Engine::Int(0));
}

#[test]
fn contextual_ligatures_need_both_ligatures_and_contextual_alternates() {
    let at = |ligatures: bool, contextual_alternates: bool| {
        let w = one(
            "fi",
            CharStyle {
                ligatures,
                contextual_alternates,
                ..CharStyle::new(&noto(), 20.0)
            },
        );
        let txt2 = w.model.at("6/0/0/0/0/6");
        [txt2.at("18"), txt2.at("20"), txt2.at("27")].map(|v| v == &Engine::Bool(true))
    };
    assert_eq!(at(true, true), [true, true, true]);
    assert_eq!(at(false, true), [false, false, true]);
    assert_eq!(at(true, false), [true, false, false]);
}

#[test]
fn alternates_draw_the_fonts_other_glyphs() {
    // Noto Sans has a stylistic alternate `I`, without serifs: narrower ink.
    let plain = one("I", CharStyle::new(&noto(), 40.0));
    let alternate = one(
        "I",
        CharStyle {
            stylistic_alternates: true,
            ..CharStyle::new(&noto(), 40.0)
        },
    );
    let ink = |w: &super::Written| w.ink[2] - w.ink[0];
    assert!(ink(&alternate) < ink(&plain) - 5.0);
    // Without ligatures, `fi` is two glyphs: the ink of the dot of the `i` shows.
    let ligature = one("fi", CharStyle::new(&noto(), 40.0));
    let apart = one(
        "fi",
        CharStyle {
            ligatures: false,
            ..CharStyle::new(&noto(), 40.0)
        },
    );
    assert_ne!(ligature.pixels, apart.pixels);
}

#[test]
fn stylistic_sets_past_ss20_are_refused() {
    let mut doc = Document::new(100, 100).unwrap();
    let style = |sets: u32| CharStyle {
        stylistic_sets: sets,
        ..CharStyle::new(&noto(), 20.0)
    };
    let t = PointType::new("a", style(1 << 20), (0.0, 50.0));
    assert!(doc.add(Layer::point_type(t)).is_err());
    let t = PointType::new("a", style((1 << 20) - 1), (0.0, 50.0));
    doc.add(Layer::point_type(t)).unwrap();
}
