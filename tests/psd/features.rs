//! Ligatures, alternates and figures: the OpenType features each setting draws, and how both
//! places keep the settings.

use super::reader::Engine;
use super::{noto, one, runs};
use sazba::{
    Canvas, CharacterStyle, Digits, Document, JapaneseForms, Kerning, Language, Layer, Text,
};

#[test]
fn every_ligature_and_alternate_setting_is_written() {
    let all = CharacterStyle {
        discretionary_ligatures: true,
        swash: true,
        stylistic_alternates: true,
        titling_alternates: true,
        ordinals: true,
        fractions: true,
        oldstyle_figures: true,
        stylistic_sets: 1 << 3 | 1 << 19,
        ..CharacterStyle::new(noto(), 20.0)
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
    for key in ["18", "19", "20", "22", "23", "24", "25", "26", "27", "28"] {
        assert_eq!(txt2.at(key), &Engine::Bool(true), "{key}");
    }
    // Oldstyle figures come with the figure style that draws them proportionally.
    assert_eq!(txt2.at("30"), &Engine::Int(2));
    assert_eq!(txt2.at("85"), &Engine::Int(0x80008));
    // Photoshop's own defaults: standard ligatures and contextual alternates only.
    let plain = one("fifl", CharacterStyle::new(noto(), 20.0));
    let txt2 = plain.model.at("6/0/0/0/0/6");
    let on: Vec<&str> = ["18", "19", "20", "22", "23", "24", "25", "26", "27", "28"]
        .into_iter()
        .filter(|k| txt2.at(k) == &Engine::Bool(true))
        .collect();
    assert_eq!(on, ["18", "20", "27"]);
    assert_eq!(txt2.at("30"), &Engine::Int(0));
    assert_eq!(txt2.at("85"), &Engine::Int(0));
}

#[test]
fn contextual_ligatures_need_both_ligatures_and_contextual_alternates() {
    let at = |ligatures: bool, contextual_alternates: bool| {
        let w = one(
            "fi",
            CharacterStyle {
                ligatures,
                contextual_alternates,
                ..CharacterStyle::new(noto(), 20.0)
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
    let plain = one("I", CharacterStyle::new(noto(), 40.0));
    let alternate = one(
        "I",
        CharacterStyle {
            stylistic_alternates: true,
            ..CharacterStyle::new(noto(), 40.0)
        },
    );
    let ink = |w: &super::Written| w.ink[2] - w.ink[0];
    assert!(ink(&alternate) < ink(&plain) - 5.0);
    // Without ligatures, `fi` is two glyphs: the ink of the dot of the `i` shows.
    let ligature = one("fi", CharacterStyle::new(noto(), 40.0));
    let apart = one(
        "fi",
        CharacterStyle {
            ligatures: false,
            ..CharacterStyle::new(noto(), 40.0)
        },
    );
    assert_ne!(ligature.pixels, apart.pixels);
}

#[test]
fn ordinals_fractions_and_oldstyle_figures_draw_the_fonts_forms() {
    let ink = |text: &str, set: fn(&mut CharacterStyle)| {
        let mut style = CharacterStyle::new(noto(), 40.0);
        set(&mut style);
        one(text, style).ink
    };
    let width = |i: [f64; 4]| i[2] - i[0];
    let height = |i: [f64; 4]| i[3] - i[1];
    // An ordinal `o` is a small raised one: narrower.
    let plain = ink("2o", |_| {});
    assert!(width(ink("2o", |s| s.ordinals = true)) < width(plain) - 5.0);
    // A fraction sets small figures on either side of a fraction slash: narrower.
    let plain = ink("1/2", |_| {});
    assert!(width(ink("1/2", |s| s.fractions = true)) < width(plain) - 5.0);
    // Oldstyle 1, 2 and 0 are as tall as lowercase letters, below the lining figures' height.
    let plain = ink("120", |_| {});
    assert!(height(ink("120", |s| s.oldstyle_figures = true)) < height(plain) - 5.0);
}

#[test]
fn the_language_is_written_as_photoshops_number() {
    let written = |language: Language| {
        let w = one(
            "a",
            CharacterStyle {
                language,
                ..CharacterStyle::new(noto(), 20.0)
            },
        );
        let engine = runs(&w)[0].1.at("Language").clone();
        (engine, w.model.at("6/0/0/0/0/6").at("38").clone())
    };
    assert_eq!(
        written(Language::EnglishUsa),
        (Engine::Int(0), Engine::Int(0))
    );
    assert_eq!(written(Language::French), (Engine::Int(2), Engine::Int(2)));
    assert_eq!(
        written(Language::German),
        (Engine::Int(42), Engine::Int(42))
    );
    // EngineData keeps 0 for Korean and Japanese; `Txt2` has the language.
    assert_eq!(written(Language::Korean), (Engine::Int(0), Engine::Int(63)));
    assert_eq!(
        written(Language::Japanese),
        (Engine::Int(0), Engine::Int(30))
    );
}

#[test]
fn stylistic_sets_past_ss20_are_refused() {
    let mut doc = Document::new(Canvas::new(100, 100)).unwrap();
    let style = |sets: u32| CharacterStyle {
        stylistic_sets: sets,
        ..CharacterStyle::new(noto(), 20.0)
    };
    let t = Text::new("a", style(1 << 20));
    assert!(doc.add(Layer::text(t, (0.0, 50.0))).is_err());
    let t = Text::new("a", style((1 << 20) - 1));
    doc.add(Layer::text(t, (0.0, 50.0))).unwrap();
}

#[test]
fn the_japanese_options_are_written_in_txt2() {
    let w = one(
        "x",
        CharacterStyle {
            proportional_metrics: true,
            kana: true,
            japanese_forms: JapaneseForms::Jis78,
            kerning: Kerning::Manual(0),
            ..CharacterStyle::new(noto(), 20.0)
        },
    );
    let txt2 = w.model.at("6/0/0/0/0/6");
    assert_eq!(txt2.at("31"), &Engine::Bool(true));
    assert_eq!(txt2.at("32"), &Engine::Bool(true));
    assert_eq!(txt2.at("39"), &Engine::Int(3));
    let plain = one("x", CharacterStyle::new(noto(), 20.0));
    let txt2 = plain.model.at("6/0/0/0/0/6");
    assert_eq!(txt2.at("31"), &Engine::Bool(false));
    assert_eq!(txt2.at("39"), &Engine::Int(0));
}

#[test]
fn digits_and_diacritics_are_written_in_txt2() {
    for (digits, value) in [
        (Digits::Default, 0),
        (Digits::LeftToRightArabic, 1),
        (Digits::Hindi, 2),
        (Digits::Farsi, 3),
        (Digits::RightToLeftArabic, 4),
    ] {
        let style = CharacterStyle {
            digits,
            diacritics: (50, -20),
            ..CharacterStyle::new(noto(), 20.0)
        };
        let w = one("12", style);
        let txt2 = w.model.at("6/0/0/0/0/6");
        assert_eq!(txt2.at("70"), &Engine::Int(value), "{digits:?}");
        assert_eq!(txt2.at("72"), &Engine::Real(50.0));
        assert_eq!(txt2.at("87"), &Engine::Real(-20.0));
        assert_eq!(txt2.at("88"), &Engine::Bool(false));
    }
}

#[test]
fn no_break_is_written_in_both_places() {
    for no_break in [false, true] {
        let style = CharacterStyle {
            no_break,
            ..CharacterStyle::new(noto(), 20.0)
        };
        let w = one("New York", style);
        let set = &Engine::Bool(no_break);
        assert_eq!(runs(&w)[0].1.at("NoBreak"), set);
        assert_eq!(w.model.at("6/0/0/0/0/6").at("52"), set);
    }
}
