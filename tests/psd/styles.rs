//! Character styles: spans, and the settings that change the layout (font, size, color, tracking,
//! scales, baseline shift, ligatures).

use super::reader::Engine;
use super::{advance, instance, near, noto, one, runs, written};
use sazba::{Canvas, CharacterStyle, Document, Kerning, Layer, Orientation, Span, Text};

#[test]
fn each_span_is_a_style_run_and_is_drawn_in_its_color() {
    let red = CharacterStyle {
        color: [220, 0, 0],
        ..CharacterStyle::new(noto(), 48.0)
    };
    let blue = CharacterStyle {
        color: [0, 0, 220],
        ..CharacterStyle::new(noto(), 30.0)
    };
    let w = written(Text::new("Ham", red).then("burg", blue));
    assert_eq!(
        w.engine.at("EngineDict/Editor/Text"),
        &Engine::String("Hamburg\r".into())
    );
    // The second run holds the final \r.
    let runs = runs(&w);
    assert_eq!(runs.iter().map(|r| r.0).collect::<Vec<_>>(), [3, 5]);
    assert_eq!(runs[0].1.at("FontSize"), &Engine::Real(48.0));
    assert_eq!(runs[1].1.at("FontSize"), &Engine::Real(30.0));
    // One font, listed once, then the default sheet's.
    assert_eq!(runs[1].1.at("Font"), &Engine::Int(0));
    assert_eq!(
        w.engine.at("ResourceDict/FontSet/1/Name"),
        &Engine::String("MyriadPro-Regular".into())
    );
    // Opaque pixels on the left are red, on the right blue.
    let opaque: Vec<(usize, [u8; 4])> = w
        .pixels
        .iter()
        .enumerate()
        .filter(|(_, p)| p[3] == 255)
        .map(|(i, p)| (i % w.width, *p))
        .collect();
    let leftmost = opaque.iter().min_by_key(|(x, _)| *x).unwrap().1;
    let rightmost = opaque.iter().max_by_key(|(x, _)| *x).unwrap().1;
    assert_eq!((leftmost, rightmost), ([220, 0, 0, 255], [0, 0, 220, 255]));
    // The box: the larger size's em box top, the line's whole advance.
    let m = noto().metrics();
    assert!(
        near(w.bounds[1], -f64::from(m.em_box_top) * 48.0),
        "{:?}",
        w.bounds
    );
    let width = advance("Ham", 48.0) + advance("burg", 30.0);
    assert!(
        (w.bounds[2] - width).abs() < 0.5,
        "{} vs {width}",
        w.bounds[2]
    );
}

#[test]
fn spans_in_different_fonts_list_each_font() {
    let w = written(
        Text::new("Sans ", CharacterStyle::new(noto(), 40.0))
            .then(
                "CFF ",
                CharacterStyle::new(instance("CffSans-Subset.otf"), 40.0),
            )
            .then("Sans", CharacterStyle::new(noto(), 40.0)),
    );
    let names: Vec<Engine> = (0..3)
        .map(|i| {
            w.engine
                .at(&format!("ResourceDict/FontSet/{i}/Name"))
                .clone()
        })
        .collect();
    let expected = [
        "NotoSans-Regular",
        "CFFSansTest-Regular",
        "MyriadPro-Regular",
    ];
    assert_eq!(names, expected.map(|n| Engine::String(n.into())));
    let fonts: Vec<Engine> = runs(&w).iter().map(|r| r.1.at("Font").clone()).collect();
    assert_eq!(fonts, [Engine::Int(0), Engine::Int(1), Engine::Int(0)]);
}

#[test]
fn tracking_is_added_after_each_character_but_the_last() {
    let plain = one("Hamburg", CharacterStyle::new(noto(), 40.0));
    let tracked = one(
        "Hamburg",
        CharacterStyle {
            tracking: 100,
            ..CharacterStyle::new(noto(), 40.0)
        },
    );
    // 100/1000 em of 40 px after six of the seven characters.
    assert!(
        near(tracked.bounds[2] - plain.bounds[2], 6.0 * 4.0),
        "{:?}",
        tracked.bounds
    );
    assert!(near(tracked.ink[2] - plain.ink[2], 6.0 * 4.0));
    assert_eq!(runs(&tracked)[0].1.at("Tracking"), &Engine::Int(100));
}

/// How long "HOHO" is in Noto Sans at 40 px, `scales` its horizontal and vertical scales, on a line
/// or down a column, its letters turned.
fn length(orientation: Orientation, scales: (f32, f32), tracking: i32, kerning: i32) -> f64 {
    let style = CharacterStyle {
        tracking,
        kerning: Kerning::Manual(kerning),
        horizontal_scale: scales.0,
        vertical_scale: scales.1,
        standard_vertical_roman: false,
        ..CharacterStyle::new(noto(), 40.0)
    };
    let text = Text {
        orientation,
        ..Text::new("HOHO", style)
    };
    let document = Document::new(Canvas::new(100, 100)).unwrap();
    let line = &document.layout(&text).unwrap().lines[0];
    line.end - line.start
}

#[test]
fn tracking_goes_by_the_horizontal_scale_and_kerning_by_the_scale_along_the_line() {
    let near = |a: f64, b: f64| (a - b).abs() < 0.01;
    for orientation in [Orientation::Horizontal, Orientation::Vertical] {
        let length = |scales, tracking, kerning| length(orientation, scales, tracking, kerning);
        let plain = length((1.0, 1.0), 0, 0);
        for (h, v) in [(0.6, 1.0), (1.0, 2.0), (0.6, 2.0)] {
            let along = match orientation {
                Orientation::Horizontal => f64::from(h),
                Orientation::Vertical => f64::from(v),
            };
            let scaled = length((h, v), 0, 0);
            assert!(near(scaled, plain * along), "{scaled}");
            // 100/1000 em of 40 px between four letters.
            assert!(near(length((h, v), 100, 0) - scaled, 12.0 * f64::from(h)));
            assert!(near(length((h, v), 0, 100) - scaled, 12.0 * along));
        }
    }
}

#[test]
fn upright_characters_have_their_scales_swapped_in_engine_data() {
    let style = CharacterStyle {
        horizontal_scale: 2.0,
        standard_vertical_roman: false,
        ..CharacterStyle::new(instance("NotoSansJP-Regular.ttf"), 40.0)
    };
    let w = written(Text {
        orientation: Orientation::Vertical,
        ..Text::new("港はHO", style.clone()).then(
            "12",
            CharacterStyle {
                tate_chu_yoko: true,
                ..style
            },
        )
    });
    let scales = |i: usize| {
        let (n, sheet) = &runs(&w)[i];
        (
            *n,
            sheet.at("HorizontalScale").clone(),
            sheet.at("VerticalScale").clone(),
        )
    };
    let (one, two) = (Engine::Real(1.0), Engine::Real(2.0));
    assert_eq!(scales(0), (2, one.clone(), two.clone()));
    assert_eq!(scales(1), (2, two.clone(), one.clone()));
    // A Tate-Chu-Yoko block is upright.
    assert_eq!(scales(2), (3, one, two));
}

#[test]
fn scales_widen_and_heighten_glyphs_from_the_baseline() {
    let plain = one("Hamburg", CharacterStyle::new(noto(), 40.0));
    let wide = one(
        "Hamburg",
        CharacterStyle {
            horizontal_scale: 2.0,
            ..CharacterStyle::new(noto(), 40.0)
        },
    );
    assert!(near(wide.bounds[2], 2.0 * plain.bounds[2]) && near(wide.ink[0], 2.0 * plain.ink[0]));
    assert!(near(wide.ink[1], plain.ink[1]) && near(wide.ink[3], plain.ink[3]));
    let tall = one(
        "Hamburg",
        CharacterStyle {
            vertical_scale: 2.0,
            ..CharacterStyle::new(noto(), 40.0)
        },
    );
    assert!(near(tall.ink[1], 2.0 * plain.ink[1]) && near(tall.ink[3], 2.0 * plain.ink[3]));
    assert!(near(tall.bounds[1], 2.0 * plain.bounds[1]) && near(tall.bounds[2], plain.bounds[2]));
    let style = &runs(&tall)[0].1;
    assert_eq!(
        (style.at("HorizontalScale"), style.at("VerticalScale")),
        (&Engine::Real(1.0), &Engine::Real(2.0))
    );
}

#[test]
fn a_baseline_shift_moves_the_span_up() {
    let plain = one("Hamburg", CharacterStyle::new(noto(), 40.0));
    let up = one(
        "Hamburg",
        CharacterStyle {
            baseline_shift: 10.0,
            ..CharacterStyle::new(noto(), 40.0)
        },
    );
    assert!(near(up.ink[1], plain.ink[1] - 10.0) && near(up.ink[3], plain.ink[3] - 10.0));
    assert!(near(up.bounds[1], plain.bounds[1] - 10.0));
    assert_eq!(up.top, plain.top - 10);
    assert_eq!(runs(&up)[0].1.at("BaselineShift"), &Engine::Real(10.0));
}

#[test]
fn ligatures_off_draws_each_letter_and_ligatures_cross_colors() {
    let with = one("fi", CharacterStyle::new(noto(), 40.0));
    let without = one(
        "fi",
        CharacterStyle {
            ligatures: false,
            ..CharacterStyle::new(noto(), 40.0)
        },
    );
    assert!(near(with.bounds[2], advance("fi", 40.0)));
    // Noto Sans's f and i are 344 and 258 units, the ligature 602.
    assert!(near(without.bounds[2], (0.344 + 0.258) * 40.0) && with.ink != without.ink);
    assert_eq!(runs(&without)[0].1.at("Ligatures"), &Engine::Bool(false));
    // f and i in two colors, one font and the same features: shaped together, still a ligature.
    // (The same file loaded twice is two fonts, shaped apart.)
    let font = noto();
    let red = CharacterStyle {
        color: [255, 0, 0],
        ..CharacterStyle::new(&font, 40.0)
    };
    let split = written(Text::new("f", red).then("i", CharacterStyle::new(&font, 40.0)));
    assert_eq!(
        (split.ink, split.left, split.top),
        (with.ink, with.left, with.top)
    );
}

#[test]
fn empty_spans_are_left_out() {
    let w = written(
        Text::new("", CharacterStyle::new(noto(), 80.0))
            .then("Ham", CharacterStyle::new(noto(), 40.0))
            .then("", CharacterStyle::new(noto(), 10.0)),
    );
    assert_eq!(runs(&w).iter().map(|r| r.0).collect::<Vec<_>>(), [4]);
    let plain = one("Ham", CharacterStyle::new(noto(), 40.0));
    assert_eq!(w.bounds, plain.bounds);
}

#[test]
fn styles_outside_photoshops_ranges_are_refused() {
    let base = CharacterStyle::new(noto(), 20.0);
    let bad = [
        CharacterStyle {
            tracking: 10_001,
            ..base.clone()
        },
        CharacterStyle {
            tracking: -1001,
            ..base.clone()
        },
        CharacterStyle {
            horizontal_scale: -0.01,
            ..base.clone()
        },
        CharacterStyle {
            vertical_scale: 10.5,
            ..base.clone()
        },
        CharacterStyle {
            baseline_shift: f32::NAN,
            ..base.clone()
        },
        CharacterStyle {
            baseline_shift: 1300.0,
            ..base.clone()
        },
    ];
    let mut doc = Document::new(Canvas::new(100, 100)).unwrap();
    for style in bad {
        let t = Text::new("a", base.clone()).then("b", style);
        assert!(doc.add(Layer::text(t, (0.0, 50.0))).is_err());
    }
    let no_spans = Text {
        spans: Vec::<Span>::new(),
        ..Text::new("", base.clone())
    };
    assert!(doc.add(Layer::text(no_spans, (0.0, 50.0))).is_err());
    assert!(doc.names().is_empty());
    // Photoshop's limits themselves are fine, 0 % scales included.
    let big = CharacterStyle {
        tracking: 10_000,
        baseline_shift: -1296.0,
        horizontal_scale: 0.0,
        ..CharacterStyle::new(noto(), 1296.0)
    };
    let tall = CharacterStyle {
        tracking: -1000,
        vertical_scale: 10.0,
        ..CharacterStyle::new(noto(), 0.01)
    };
    let flat = CharacterStyle {
        vertical_scale: 0.0,
        ..CharacterStyle::new(noto(), 20.0)
    };
    // A space: the limits are checked, without drawing a glyph 1296 points high.
    let t = Text::new(" ", big).then("b", tall).then("c", flat);
    doc.add(Layer::text(t, (0.0, 50.0))).unwrap();
}
