//! Leading and paragraph styles: the distance between lines, the space between paragraphs, each
//! line's alignment on the origin, and the Justification dialog's desired spacing.

use super::reader::Engine;
use super::{advance, each, lengths, near, noto, one, runs, written};
use sazba::{
    Alignment, Burasagari, Canvas, CharacterStyle, Direction, Document, Hyphenation,
    HyphenationPatterns, KashidaWidth, Kinsoku, KinsokuOrder, Language, Layer, LeadingType,
    Mojikumi, ParagraphStyle, Text, Warning,
};

/// `text` at 20 px in Noto Sans from (20, 100), its paragraphs in `styles`.
fn set(text: &str, styles: Vec<ParagraphStyle>) -> super::Written {
    let t = Text::new(text, CharacterStyle::new(noto(), 20.0));
    written(Text {
        paragraphs: styles,
        ..t
    })
}

fn aligned(alignment: Alignment, start_indent: f32, first_line_indent: f32) -> ParagraphStyle {
    ParagraphStyle {
        alignment,
        start_indent,
        first_line_indent,
        ..ParagraphStyle::default()
    }
}

/// The value of paragraph property `name` (EngineData) and `key` (`Txt2`) in each paragraph run,
/// checked to be the same in both.
fn paragraph_property(w: &super::Written, name: &str, key: &str) -> Vec<Engine> {
    let engine = each(
        w.engine.at("EngineDict/ParagraphRun/RunArray"),
        &format!("ParagraphSheet/Properties/{name}"),
    );
    let txt2 = each(w.model.at("5/0"), &format!("0/0/5/{key}"));
    assert_eq!(engine, txt2, "{name}");
    engine.into_iter().cloned().collect()
}

#[test]
fn a_line_is_as_far_below_the_one_before_as_its_largest_leading() {
    let at = |leading: Option<f32>| CharacterStyle {
        leading,
        ..CharacterStyle::new(noto(), 20.0)
    };
    let x = one("x", at(None)).bounds;
    let two = one("x\rx", at(Some(50.0))).bounds;
    assert!(near(two[1], x[1]) && near(two[3], x[3] + 50.0), "{two:?}");
    // 30 px against the automatic 24 px of the other span on the line.
    let mixed = written(Text::new("x\rx", at(None)).then("x", at(Some(30.0))));
    assert!(near(mixed.bounds[3], x[3] + 30.0), "{:?}", mixed.bounds);
    // Written as a leading, not automatic, in both places.
    let w = one("x", at(Some(50.0)));
    let style = &runs(&w)[0].1;
    assert_eq!(style.at("AutoLeading"), &Engine::Bool(false));
    assert_eq!(style.at("Leading"), &Engine::Real(50.0));
    assert_eq!(w.model.at("6/0/0/0/0/6/4"), &Engine::Bool(false));
    assert_eq!(w.model.at("6/0/0/0/0/6/5"), &Engine::Real(50.0));
}

#[test]
fn automatic_leading_is_the_paragraphs() {
    let x = one("x", CharacterStyle::new(noto(), 20.0)).bounds;
    let style = ParagraphStyle {
        auto_leading: 2.0,
        ..ParagraphStyle::default()
    };
    let w = set("x\rx", vec![style]);
    assert!(near(w.bounds[3], x[3] + 40.0), "{:?}", w.bounds);
    assert_eq!(
        paragraph_property(&w, "AutoLeading", "7"),
        [Engine::Real(2.0), Engine::Real(2.0)]
    );
}

#[test]
fn space_before_and_after_separate_paragraphs_only() {
    let x = one("x", CharacterStyle::new(noto(), 20.0)).bounds;
    // The first paragraph's space before isn't added: it has no paragraph above it. The soft
    // return's line is in the same paragraph: no space.
    let first = ParagraphStyle {
        space_before: 100.0,
        space_after: 10.0,
        ..ParagraphStyle::default()
    };
    let second = ParagraphStyle {
        space_before: 5.0,
        ..ParagraphStyle::default()
    };
    let w = set("x\rx\u{2028}x", vec![first, second]);
    assert!(near(w.bounds[1], x[1]), "{:?}", w.bounds);
    assert!(
        near(w.bounds[3], x[3] + 24.0 + 15.0 + 24.0),
        "{:?}",
        w.bounds
    );
    assert_eq!(
        paragraph_property(&w, "SpaceBefore", "4"),
        [100.0, 5.0, 5.0].map(Engine::Real)
    );
    assert_eq!(
        paragraph_property(&w, "SpaceAfter", "5"),
        [10.0, 0.0, 0.0].map(Engine::Real)
    );
}

#[test]
fn lines_are_aligned_on_the_origin() {
    let plain = set("Ham", vec![]);
    let (plain, plain_ink) = (plain.bounds, plain.ink);
    assert_eq!(plain[0], 0.0);
    let width = plain[2];
    // The first-line indent moves a paragraph's first line whatever the alignment; the start
    // indent doesn't move centered lines, and a line after a soft return isn't a first line.
    let center = set("Ham", vec![aligned(Alignment::Center, 30.0, 5.0)]);
    assert!(near(center.bounds[0], 5.0 - width / 2.0) && near(center.bounds[2], 5.0 + width / 2.0));
    let two = set(
        "Ham\u{2028}Ham",
        vec![aligned(Alignment::Center, 30.0, 5.0)],
    )
    .bounds;
    assert!(
        near(two[0], -width / 2.0) && near(two[2], 5.0 + width / 2.0),
        "{two:?}"
    );
    // The end indent moves right-aligned lines left; the start indent doesn't move them.
    let right = set(
        "Ham",
        vec![ParagraphStyle {
            end_indent: 20.0,
            ..aligned(Alignment::Right, 30.0, 5.0)
        }],
    );
    assert!(near(right.bounds[0], -width - 15.0) && near(right.bounds[2], -15.0));
    // The start indent moves left-aligned lines, and the first-line indent a paragraph's first
    // line.
    let indented = set("Ham\u{2028}Ham", vec![aligned(Alignment::Left, 30.0, 5.0)]).bounds;
    assert!(
        near(indented[0], 30.0) && near(indented[2], 35.0 + width),
        "{indented:?}"
    );
    // The ink moves with the lines.
    assert!(near(center.ink[0], plain_ink[0] + 5.0 - width / 2.0));
    assert_eq!(
        paragraph_property(&center, "Justification", "0"),
        [Engine::Int(2)]
    );
    assert_eq!(
        paragraph_property(&right, "Justification", "0"),
        [Engine::Int(1)]
    );
    assert_eq!(
        paragraph_property(&center, "StartIndent", "2"),
        [Engine::Real(30.0)]
    );
    assert_eq!(
        paragraph_property(&center, "FirstLineIndent", "1"),
        [Engine::Real(5.0)]
    );
}

#[test]
fn each_paragraph_takes_its_style_and_the_last_style_the_rest() {
    let styles = vec![
        aligned(Alignment::Center, 0.0, 0.0),
        aligned(Alignment::Right, 0.0, 0.0),
    ];
    let w = set("a\rb\u{2028}c\rd", styles);
    assert_eq!(
        lengths(w.engine.at("EngineDict/ParagraphRun/RunLengthArray")),
        [2, 2, 2, 2]
    );
    assert_eq!(
        paragraph_property(&w, "Justification", "0"),
        [2, 1, 1, 1].map(Engine::Int)
    );
}

#[test]
fn desired_spacing_widens_spaces_letters_and_glyphs() {
    let space = advance(" ", 20.0);
    let width = |w: &super::Written| w.bounds[2] - w.bounds[0];
    let spacing = |words: f32, letters: f32, glyphs: f32| ParagraphStyle {
        word_spacing: [0.0, words, 10.0],
        letter_spacing: [-1.0, letters, 5.0],
        glyph_scaling: [0.5, glyphs, 2.0],
        ..ParagraphStyle::default()
    };
    // Twice the space.
    let base = width(&set("a b", vec![]));
    let words = width(&set("a b", vec![spacing(2.0, 0.0, 1.0)]));
    assert!(near(words, base + space), "{words} {base}");
    // Half a space after each character, the last one included.
    let base = width(&set("ab", vec![]));
    let letters = width(&set("ab", vec![spacing(1.0, 0.5, 1.0)]));
    assert!(near(letters, base + space), "{letters} {base}");
    // Glyphs one and a half times as wide, ink and advance, spaces included.
    let base = width(&set("a b", vec![]));
    let scaled = width(&set("a b", vec![spacing(1.0, 0.0, 1.5)]));
    assert!(near(scaled, base * 1.5), "{scaled} {base}");
    let base = set("H", vec![]);
    let wide = set("H", vec![spacing(1.0, 0.0, 1.5)]);
    assert!(near(width(&wide), width(&base) * 1.5));
    assert!(near(
        wide.ink[2] - wide.ink[0],
        (base.ink[2] - base.ink[0]) * 1.5
    ));
    assert_eq!(
        paragraph_property(&wide, "GlyphSpacing", "19"),
        [Engine::Array([0.5, 1.5, 2.0].map(Engine::Real).into())]
    );
}

#[test]
fn paragraph_styles_outside_photoshops_ranges_are_refused() {
    let base = ParagraphStyle::default();
    let bad = [
        ParagraphStyle {
            start_indent: 1300.0,
            ..base.clone()
        },
        ParagraphStyle {
            space_after: f32::NAN,
            ..base.clone()
        },
        ParagraphStyle {
            auto_leading: 5.5,
            ..base.clone()
        },
        // Out of order.
        ParagraphStyle {
            word_spacing: [1.0, 0.9, 1.2],
            ..base.clone()
        },
        ParagraphStyle {
            letter_spacing: [-1.5, 0.0, 0.0],
            ..base.clone()
        },
        ParagraphStyle {
            glyph_scaling: [0.4, 1.0, 1.0],
            ..base.clone()
        },
    ];
    let mut doc = Document::new(Canvas::new(100, 100)).unwrap();
    let t = |paragraphs: Vec<ParagraphStyle>| Text {
        paragraphs,
        ..Text::new("a\rb", CharacterStyle::new(noto(), 20.0))
    };
    for style in bad {
        let e = doc.add(Layer::text(t(vec![style]), (0.0, 50.0)));
        assert!(e.is_err());
    }
    // More styles than paragraphs.
    let three = vec![base.clone(), base.clone(), base.clone()];
    assert!(doc.add(Layer::text(t(three), (0.0, 50.0))).is_err());
    let leading = CharacterStyle {
        leading: Some(0.0),
        ..CharacterStyle::new(noto(), 20.0)
    };
    assert!(
        doc.add(Layer::text(Text::new("a", leading), (0.0, 50.0)))
            .is_err()
    );
    assert!(doc.names().is_empty());
    // Photoshop's limits themselves are fine.
    let edge = ParagraphStyle {
        start_indent: -1296.0,
        space_before: 1296.0,
        auto_leading: 0.0,
        word_spacing: [0.0, 0.0, 10.0],
        letter_spacing: [-1.0, 5.0, 5.0],
        glyph_scaling: [0.5, 2.0, 2.0],
        ..base.clone()
    };
    doc.add(Layer::text(t(vec![base, edge]), (0.0, 50.0)))
        .unwrap();
}

#[test]
fn a_mojikumi_set_is_written_as_its_place_among_the_documents_sets() {
    // Txt2's sets run from Set 4 to Set 1; no set, no key.
    for (mojikumi, place) in [
        (Mojikumi::YakumonoZenkaku, Some(0)),
        (Mojikumi::GyomatsuYakumonoZenkaku, Some(1)),
        (Mojikumi::GyomatsuYakumonoHankaku, Some(2)),
        (Mojikumi::YakumonoHankaku, Some(3)),
        (Mojikumi::None, None),
    ] {
        let w = set(
            "x",
            vec![ParagraphStyle {
                mojikumi,
                ..ParagraphStyle::default()
            }],
        );
        let properties = w.model.at("5/0/0/0/0/5");
        let Engine::Dict(keys) = properties else {
            panic!("{properties:?}");
        };
        let written = keys.iter().find(|(k, _)| k == "28").map(|(_, v)| v);
        assert_eq!(written, place.map(Engine::Int).as_ref(), "{mojikumi:?}");
    }
}

#[test]
fn a_kinsoku_set_and_order_are_written_as_the_paragraph_panel_writes_them() {
    // The set is its place among the document's sets in Txt2 only, Hard and Soft as the panel
    // picks them; no set, no key. The order is a number in both.
    for (kinsoku, place) in [
        (Kinsoku::Hard, Some(3)),
        (Kinsoku::Soft, Some(4)),
        (Kinsoku::None, None),
    ] {
        for (kinsoku_order, number) in [
            (KinsokuOrder::PushInFirst, 0),
            (KinsokuOrder::PushOutFirst, 1),
            (KinsokuOrder::PushOutOnly, 2),
        ] {
            let w = set(
                "x",
                vec![ParagraphStyle {
                    kinsoku,
                    kinsoku_order,
                    ..ParagraphStyle::default()
                }],
            );
            let order = paragraph_property(&w, "KinsokuOrder", "25");
            assert_eq!(order, [Engine::Int(number)], "{kinsoku_order:?}");
            let properties = w.model.at("5/0/0/0/0/5");
            let Engine::Dict(keys) = properties else {
                panic!("{properties:?}");
            };
            let written = keys.iter().find(|(k, _)| k == "27").map(|(_, v)| v);
            assert_eq!(written, place.map(Engine::Int).as_ref(), "{kinsoku:?}");
        }
    }
}

#[test]
fn burasagari_is_a_flag_in_engine_data_and_its_mode_in_txt2() {
    for (burasagari, mode) in [
        (Burasagari::None, 0),
        (Burasagari::Regular, 1),
        (Burasagari::Force, 2),
    ] {
        let w = set(
            "x",
            vec![ParagraphStyle {
                burasagari,
                ..ParagraphStyle::default()
            }],
        );
        let engine = each(
            w.engine.at("EngineDict/ParagraphRun/RunArray"),
            "ParagraphSheet/Properties/Burasagari",
        );
        assert_eq!(engine, [&Engine::Bool(mode != 0)], "{burasagari:?}");
        assert_eq!(
            w.model.at("5/0/0/0/0/5/24"),
            &Engine::Int(mode),
            "{burasagari:?}"
        );
    }
}

#[test]
fn roman_hanging_punctuation_is_written_in_engine_data_and_txt2() {
    for roman_hanging in [false, true] {
        let w = set(
            "x",
            vec![ParagraphStyle {
                roman_hanging,
                ..ParagraphStyle::default()
            }],
        );
        let engine = each(
            w.engine.at("EngineDict/ParagraphRun/RunArray"),
            "ParagraphSheet/Properties/Hanging",
        );
        assert_eq!(engine, [&Engine::Bool(roman_hanging)]);
        assert_eq!(w.model.at("5/0/0/0/0/5/21"), &Engine::Bool(roman_hanging));
    }
}

#[test]
fn the_kashida_width_is_written_in_txt2() {
    for (kashida_width, value) in [
        (KashidaWidth::None, 0),
        (KashidaWidth::Short, 1),
        (KashidaWidth::Medium, 2),
        (KashidaWidth::Long, 3),
        (KashidaWidth::Stylistic, 4),
    ] {
        let w = set(
            "x",
            vec![ParagraphStyle {
                kashida_width,
                ..ParagraphStyle::default()
            }],
        );
        assert_eq!(
            w.model.at("5/0/0/0/0/5/40"),
            &Engine::Int(value),
            "{kashida_width:?}"
        );
    }
}

#[test]
fn the_leading_type_is_written_in_engine_data_and_txt2() {
    for (leading_type, value) in [(LeadingType::BottomToBottom, 0), (LeadingType::TopToTop, 1)] {
        let w = set(
            "x",
            vec![ParagraphStyle {
                leading_type,
                ..ParagraphStyle::default()
            }],
        );
        let engine = each(
            w.engine.at("EngineDict/ParagraphRun/RunArray"),
            "ParagraphSheet/Properties/LeadingType",
        );
        assert_eq!(engine, [&Engine::Int(value)], "{leading_type:?}");
        assert_eq!(
            w.model.at("5/0/0/0/0/5/8"),
            &Engine::Int(value),
            "{leading_type:?}"
        );
    }
}

#[test]
fn a_right_to_left_paragraphs_alignment_is_written_from_its_start() {
    // Photoshop's alignment numbers are logical: 0 the start, 1 the end.
    for (direction, alignment, number) in [
        (Direction::LeftToRight, Alignment::Left, 0),
        (Direction::LeftToRight, Alignment::Right, 1),
        (Direction::RightToLeft, Alignment::Left, 1),
        (Direction::RightToLeft, Alignment::Right, 0),
        (Direction::RightToLeft, Alignment::Center, 2),
        // Justified: the last line at the start, the end, centered, or justified.
        (Direction::LeftToRight, Alignment::JustifyLeft, 3),
        (Direction::LeftToRight, Alignment::JustifyRight, 4),
        (Direction::RightToLeft, Alignment::JustifyLeft, 4),
        (Direction::RightToLeft, Alignment::JustifyRight, 3),
        (Direction::RightToLeft, Alignment::JustifyCenter, 5),
        (Direction::LeftToRight, Alignment::JustifyAll, 6),
    ] {
        let style = ParagraphStyle {
            alignment,
            direction,
            ..ParagraphStyle::default()
        };
        let t = Text::new("x", CharacterStyle::new(noto(), 20.0)).in_box(100.0, 100.0);
        let w = written(t.paragraph(style));
        let justification = paragraph_property(&w, "Justification", "0");
        assert_eq!(
            justification,
            [Engine::Int(number)],
            "{direction:?} {alignment:?}"
        );
        let rtl = i64::from(direction == Direction::RightToLeft);
        assert_eq!(w.model.at("5/0/0/0/0/5/33"), &Engine::Int(rtl));
    }
}

#[test]
fn hyphenation_settings_are_written_in_both_places() {
    let hyphenation = Hyphenation {
        enabled: false,
        words_longer_than: 8,
        after_first: 3,
        before_last: 4,
        limit: 2,
        zone: 18.0,
        capitalized: false,
    };
    let w = set(
        "x",
        vec![ParagraphStyle {
            hyphenation,
            ..ParagraphStyle::default()
        }],
    );
    for (name, key, value) in [
        ("AutoHyphenate", "9", Engine::Bool(false)),
        ("HyphenatedWordSize", "10", Engine::Int(8)),
        ("PreHyphen", "11", Engine::Int(3)),
        ("PostHyphen", "12", Engine::Int(4)),
        ("ConsecutiveHyphens", "13", Engine::Int(2)),
        ("Zone", "14", Engine::Real(18.0)),
    ] {
        assert_eq!(paragraph_property(&w, name, key), [value], "{name}");
    }
    // Hyphenate Capitalized Words is in `Txt2` only.
    let capitalized = each(w.model.at("5/0"), "0/0/5/15");
    assert_eq!(capitalized, [&Engine::Bool(false)]);
}

#[test]
fn words_in_a_language_without_patterns_arent_hyphenated_with_a_warning() {
    let style = CharacterStyle {
        language: Language::French,
        ..CharacterStyle::new(noto(), 20.0)
    };
    let text = Text::new("Une représentation magnifique.", style).in_box(90.0, 200.0);
    let mut doc = Document::new(Canvas::new(200, 200)).unwrap();
    doc.add(Layer::text(text.clone(), (0.0, 0.0))).unwrap();
    assert!(doc.warnings().contains(&Warning::Unhyphenated {
        layer: "Une représentation magnifique.".into(),
        language: Language::French,
    }));
    // With patterns for French, no warning.
    let mut doc = Document::new(Canvas::new(200, 200)).unwrap();
    let patterns = HyphenationPatterns::parse("UTF-8\n1ta\n1ni\n").unwrap();
    doc.set_hyphenation(Language::French, patterns);
    doc.add(Layer::text(text, (0.0, 0.0))).unwrap();
    assert!(doc.warnings().is_empty(), "{:?}", doc.warnings());
}
