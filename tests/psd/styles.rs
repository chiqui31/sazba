//! Character styles: spans, and the settings that change the layout (font, size, colour,
//! tracking, scales, baseline shift, ligatures).

use super::reader::{Engine, Value, engine_data, read, tysh};
use sazba::{CharStyle, Document, Font, Instance, Layer, PointType, Span, shape};

fn instance(name: &str) -> Instance {
    let path = format!("{}/tests/fonts/{name}", env!("CARGO_MANIFEST_DIR"));
    Font::from_file(path, 0).unwrap().default_instance()
}

fn noto() -> Instance {
    instance("NotoSans-Regular.ttf")
}

/// What the tests check of one type layer, written and read back.
struct Written {
    /// The text box and the ink box, left, top, right, bottom, in text space.
    bounds: [f64; 4],
    ink: [f64; 4],
    engine: Engine,
    /// The layer's box on the canvas and its pixels (RGBA).
    left: i32,
    top: i32,
    width: usize,
    pixels: Vec<[u8; 4]>,
}

fn written(t: PointType) -> Written {
    let mut doc = Document::new(600, 200).unwrap();
    doc.add(Layer::point_type(t)).unwrap();
    let psd = read(&doc.to_psd().unwrap());
    let layer = &psd.layers[0];
    let t = tysh(layer.block("TySh").unwrap());
    let rect = |key: &str| {
        let Some(Value::Descriptor(d)) = t.text.get(key) else {
            panic!("no {key}");
        };
        ["Left", "Top ", "Rght", "Btom"].map(|k| match d.get(k) {
            Some(Value::UnitFloat(_, v)) => *v,
            v => panic!("{k}: {v:?}"),
        })
    };
    let Some(Value::RawData(data)) = t.text.get("EngineData") else {
        panic!("no EngineData");
    };
    let [top, left, _, right] = layer.bounds;
    let planes: Vec<&Vec<u8>> = layer
        .channels
        .iter()
        .map(|c| c.1.as_ref().unwrap())
        .collect();
    let pixels = (0..planes[0].len())
        .map(|i| [planes[1][i], planes[2][i], planes[3][i], planes[0][i]])
        .collect();
    Written {
        bounds: rect("bounds"),
        ink: rect("boundingBox"),
        engine: engine_data(data),
        left,
        top,
        width: (right - left) as usize,
        pixels,
    }
}

/// `text` in `style`, from (20, 100).
fn one(text: &str, style: CharStyle) -> Written {
    written(PointType::new(text, style, (20.0, 100.0)))
}

/// The style runs: each one's length and style sheet.
fn runs(w: &Written) -> Vec<(i64, Engine)> {
    let Engine::Array(lengths) = w.engine.at("EngineDict/StyleRun/RunLengthArray") else {
        panic!("no lengths");
    };
    let Engine::Array(runs) = w.engine.at("EngineDict/StyleRun/RunArray") else {
        panic!("no runs");
    };
    lengths
        .iter()
        .zip(runs)
        .map(|(n, r)| {
            let Engine::Int(n) = n else { panic!("{n:?}") };
            (*n, r.at("StyleSheet/StyleSheetData").clone())
        })
        .collect()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-3
}

/// The width of `text` at `size` in Noto Sans, in pixels, kerned.
fn advance(text: &str, size: f64) -> f64 {
    let glyphs = shape(&noto(), text, &[] as &[(&str, u32)]).unwrap();
    glyphs.iter().map(|g| f64::from(g.advance)).sum::<f64>() * size
}

#[test]
fn each_span_is_a_style_run_and_is_drawn_in_its_colour() {
    let red = CharStyle {
        color: [220, 0, 0],
        ..CharStyle::new(&noto(), 48.0)
    };
    let blue = CharStyle {
        color: [0, 0, 220],
        ..CharStyle::new(&noto(), 30.0)
    };
    let w = written(PointType::new("Ham", red, (20.0, 100.0)).then("burg", blue));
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
        PointType::new("Sans ", CharStyle::new(&noto(), 40.0), (20.0, 100.0))
            .then(
                "CFF ",
                CharStyle::new(&instance("CffSans-Subset.otf"), 40.0),
            )
            .then("Sans", CharStyle::new(&noto(), 40.0)),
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
    let plain = one("Hamburg", CharStyle::new(&noto(), 40.0));
    let tracked = one(
        "Hamburg",
        CharStyle {
            tracking: 100,
            ..CharStyle::new(&noto(), 40.0)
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

#[test]
fn scales_widen_and_heighten_glyphs_from_the_baseline() {
    let plain = one("Hamburg", CharStyle::new(&noto(), 40.0));
    let wide = one(
        "Hamburg",
        CharStyle {
            horizontal_scale: 2.0,
            ..CharStyle::new(&noto(), 40.0)
        },
    );
    assert!(near(wide.bounds[2], 2.0 * plain.bounds[2]) && near(wide.ink[0], 2.0 * plain.ink[0]));
    assert!(near(wide.ink[1], plain.ink[1]) && near(wide.ink[3], plain.ink[3]));
    let tall = one(
        "Hamburg",
        CharStyle {
            vertical_scale: 2.0,
            ..CharStyle::new(&noto(), 40.0)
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
    let plain = one("Hamburg", CharStyle::new(&noto(), 40.0));
    let up = one(
        "Hamburg",
        CharStyle {
            baseline_shift: 10.0,
            ..CharStyle::new(&noto(), 40.0)
        },
    );
    assert!(near(up.ink[1], plain.ink[1] - 10.0) && near(up.ink[3], plain.ink[3] - 10.0));
    assert!(near(up.bounds[1], plain.bounds[1] - 10.0));
    assert_eq!(up.top, plain.top - 10);
    assert_eq!(runs(&up)[0].1.at("BaselineShift"), &Engine::Real(10.0));
}

#[test]
fn ligatures_off_draws_each_letter_and_ligatures_cross_colours() {
    let with = one("fi", CharStyle::new(&noto(), 40.0));
    let without = one(
        "fi",
        CharStyle {
            ligatures: false,
            ..CharStyle::new(&noto(), 40.0)
        },
    );
    assert!(near(with.bounds[2], advance("fi", 40.0)));
    // Noto Sans's f and i are 344 and 258 units, the ligature 602.
    assert!(near(without.bounds[2], (0.344 + 0.258) * 40.0) && with.ink != without.ink);
    assert_eq!(runs(&without)[0].1.at("Ligatures"), &Engine::Bool(false));
    // f and i in two colours, one font and the same features: shaped together, still a
    // ligature. (The same file loaded twice is two fonts, shaped apart.)
    let font = noto();
    let red = CharStyle {
        color: [255, 0, 0],
        ..CharStyle::new(&font, 40.0)
    };
    let split =
        written(PointType::new("f", red, (20.0, 100.0)).then("i", CharStyle::new(&font, 40.0)));
    assert_eq!(
        (split.ink, split.left, split.top),
        (with.ink, with.left, with.top)
    );
}

#[test]
fn empty_spans_are_left_out() {
    let w = written(
        PointType::new("", CharStyle::new(&noto(), 80.0), (20.0, 100.0))
            .then("Ham", CharStyle::new(&noto(), 40.0))
            .then("", CharStyle::new(&noto(), 10.0)),
    );
    assert_eq!(runs(&w).iter().map(|r| r.0).collect::<Vec<_>>(), [4]);
    let plain = one("Ham", CharStyle::new(&noto(), 40.0));
    assert_eq!(w.bounds, plain.bounds);
}

#[test]
fn styles_outside_photoshops_ranges_are_refused() {
    let base = CharStyle::new(&noto(), 20.0);
    let bad = [
        CharStyle {
            tracking: 10_001,
            ..base.clone()
        },
        CharStyle {
            tracking: -1001,
            ..base.clone()
        },
        CharStyle {
            horizontal_scale: -0.01,
            ..base.clone()
        },
        CharStyle {
            vertical_scale: 10.5,
            ..base.clone()
        },
        CharStyle {
            baseline_shift: f32::NAN,
            ..base.clone()
        },
        CharStyle {
            baseline_shift: 1300.0,
            ..base.clone()
        },
    ];
    let mut doc = Document::new(100, 100).unwrap();
    for style in bad {
        let t = PointType::new("a", base.clone(), (0.0, 50.0)).then("b", style);
        assert!(doc.add(Layer::point_type(t)).is_err());
    }
    let no_spans = PointType {
        spans: Vec::<Span>::new(),
        origin: (0.0, 0.0),
    };
    assert!(doc.add(Layer::point_type(no_spans)).is_err());
    assert!(doc.layers().is_empty());
    // Photoshop's limits themselves are fine, 0 % scales included.
    let big = CharStyle {
        tracking: 10_000,
        baseline_shift: -1296.0,
        horizontal_scale: 0.0,
        ..CharStyle::new(&noto(), 1296.0)
    };
    let tall = CharStyle {
        tracking: -1000,
        vertical_scale: 10.0,
        ..CharStyle::new(&noto(), 0.01)
    };
    let flat = CharStyle {
        vertical_scale: 0.0,
        ..CharStyle::new(&noto(), 20.0)
    };
    // A space: the limits are checked, without drawing a glyph 1296 points high.
    let t = PointType::new(" ", big, (0.0, 50.0))
        .then("b", tall)
        .then("c", flat);
    doc.add(Layer::point_type(t)).unwrap();
}
