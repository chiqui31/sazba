//! Type layers: their pixels, `TySh` block and EngineData.

use super::reader::{Engine, Psd, TySh, Value, engine_data, read, tysh};
use super::{layer_image, saved, solid};
use sazba::{
    AntiAlias, Canvas, CharacterAlignment, CharacterStyle, Document, Font, Instance, Layer,
    Orientation, Text, Unit, Warning, Warp, WarpStyle,
};

fn instance(name: &str) -> Instance {
    let path = format!("{}/tests/fonts/{name}", env!("CARGO_MANIFEST_DIR"));
    Instance::from(&Font::from_file(path).unwrap())
}

/// A document of `layers` on a 400 × 120 canvas, written and read back.
fn written(layers: Vec<Layer>) -> Psd {
    let mut doc = Document::new(Canvas::new(400, 120)).unwrap();
    for layer in layers {
        doc.add(layer).unwrap();
    }
    read(&saved(&doc, false).unwrap())
}

/// Layer `i`'s `TySh` block, and its EngineData.
fn type_of(psd: &Psd, i: usize) -> (TySh, Engine) {
    let t = tysh(psd.layers[i].block("TySh").expect("a TySh block"));
    let Some(Value::RawData(data)) = t.text.get("EngineData") else {
        panic!("no EngineData");
    };
    let engine = engine_data(data);
    (t, engine)
}

/// A `bounds` or `boundingBox` descriptor's left, top, right and bottom, in points.
fn rect(v: Option<&Value>) -> [f64; 4] {
    let Some(Value::Descriptor(d)) = v else {
        panic!("not a descriptor: {v:?}");
    };
    ["Left", "Top ", "Rght", "Btom"].map(|k| match d.get(k) {
        Some(Value::UnitFloat(unit, v)) if unit == "#Pnt" => *v,
        v => panic!("{k}: {v:?}"),
    })
}

/// `text` in `font` at `size`, in black.
fn point(text: &str, font: &Instance, size: f32) -> Text {
    Text::new(text, CharacterStyle::new(font, size))
}

fn noto() -> Instance {
    instance("NotoSans-Regular.ttf")
}

fn red_hamburg() -> Text {
    let style = CharacterStyle {
        color: [200, 30, 40],
        ..CharacterStyle::new(noto(), 48.0)
    };
    Text::new("Hamburg", style)
}

#[test]
fn point_type_is_its_rendered_pixels_and_a_tysh_block() {
    let t = red_hamburg();
    let psd = written(vec![Layer::text(t.clone(), (20.5, 70.0))]);
    let layer = &psd.layers[0];
    assert_eq!(layer.name, "Hamburg");
    let keys: Vec<&str> = layer.blocks.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(keys, ["luni", "lyid", "TySh"]);
    // The pixels are the type in its color, as opaque as it covers each pixel, around the
    // origin: from the H's stem to the g's tail.
    let (image, l, top) = layer_image(layer);
    assert!(image.pixels().chunks(4).all(|p| p[..3] == [200, 30, 40]));
    assert!(image.pixels().chunks(4).any(|p| p[3] == 255));
    assert!(l > 20 && top < 70 - 30 && top + image.height() as i32 > 70);

    let (tysh, _) = type_of(&psd, 0);
    // The transform moves text space to the origin.
    assert_eq!(tysh.transform, [1.0, 0.0, 0.0, 1.0, 20.5, 70.0]);
    let text = &tysh.text;
    assert_eq!(text.class, "TxLr");
    let keys: Vec<&str> = text.items.iter().map(|(k, _)| k.as_str()).collect();
    let expected = [
        "Txt ",
        "textGridding",
        "Ornt",
        "AntA",
        "bounds",
        "boundingBox",
        "TextIndex",
        "EngineData",
    ];
    assert_eq!(keys, expected);
    assert_eq!(text.get("Txt "), Some(&Value::Text("Hamburg\0".into())));
    let enumerated = |set: &str, v: &str| Some(Value::Enumerated(set.into(), v.into()));
    assert_eq!(text.get("Ornt").cloned(), enumerated("Ornt", "Hrzn"));
    assert_eq!(text.get("AntA").cloned(), enumerated("Annt", "AnSm"));
    assert_eq!(text.get("TextIndex"), Some(&Value::Integer(0)));
    // No warp: a descriptor named with a single NUL, and a zero box after it.
    assert_eq!(
        (tysh.warp_name.as_str(), tysh.warp.class.as_str()),
        ("\0", "warp")
    );
    assert_eq!(
        tysh.warp.get("warpStyle").cloned(),
        enumerated("warpStyle", "warpNone")
    );
    assert_eq!(tysh.warped_box, [0.0; 4]);
}

#[test]
fn the_text_box_runs_from_the_em_box_top_to_the_bounding_box_bottom() {
    let t = red_hamburg();
    let psd = written(vec![Layer::text(t, (20.5, 70.0))]);
    let (tysh, _) = type_of(&psd, 0);
    let metrics = noto().metrics();
    let advance = super::advance("Hamburg", 48.0);
    let [l, top, r, b] = rect(tysh.text.get("bounds"));
    let near = |a: f64, b: f64| (a - b).abs() < 1e-3;
    assert!(l == 0.0 && near(r, advance), "{l} {r} vs {advance}");
    let em = |v: f32| f64::from(v) * 48.0;
    assert!(near(top, -em(metrics.em_box_top)) && near(b, em(metrics.bbox_bottom)));
    // The ink is inside it, in text space: the layer's pixels moved back by the origin.
    let [il, it, ir, ib] = rect(tysh.text.get("boundingBox"));
    assert!(
        il > l && it > top && ir < r && ib <= b,
        "{il} {it} {ir} {ib}"
    );
    let [layer_top, layer_left, ..] = psd.layers[0].bounds;
    assert_eq!((il + 20.5).floor() as i32, layer_left);
    assert_eq!((it + 70.0).floor() as i32, layer_top);
}

#[test]
fn vertical_type_is_written_as_a_vertical_frame() {
    let upright = CharacterStyle::new(noto(), 32.0);
    let turned = CharacterStyle {
        standard_vertical_roman: false,
        ..upright.clone()
    };
    let block = CharacterStyle {
        tate_chu_yoko: true,
        ..upright.clone()
    };
    let t = Text {
        orientation: Orientation::Vertical,
        ..Text::new("ab", upright)
            .then("cd", turned)
            .then("12", block)
    };
    let psd = written(vec![Layer::text(t, (200.0, 10.0))]);
    let (tysh, e) = type_of(&psd, 0);
    assert_eq!(
        tysh.text.get("Ornt"),
        Some(&Value::Enumerated("Ornt".into(), "Vrtc".into()))
    );
    let shapes = e.at("EngineDict/Rendered/Shapes");
    assert_eq!(shapes.at("WritingDirection"), &Engine::Int(2));
    let frame = shapes.at("Children/0");
    assert_eq!(frame.at("Procession"), &Engine::Int(1));
    assert_eq!(frame.at("Lines/WritingDirection"), &Engine::Int(2));
    // Each run says whether Latin stands upright (1), turns (2) or is set across (3).
    for (run, direction) in [(0, 1), (1, 2), (2, 3)] {
        let sheet = format!("EngineDict/StyleRun/RunArray/{run}/StyleSheet/StyleSheetData");
        assert_eq!(
            e.at(&format!("{sheet}/BaselineDirection")),
            &Engine::Int(direction)
        );
    }
    // Txt2's frame: line orientation 2.
    let txt2 = super::reader::txt2(psd.txt2.as_ref().unwrap());
    assert_eq!(txt2.at("0/8/0/0/0/2/1"), &Engine::Int(2));
}

#[test]
fn tsume_and_character_alignment_are_written_in_both_places() {
    use CharacterAlignment::*;
    use Orientation::{Horizontal, Vertical};
    // The Roman baseline and the em box's center trade numbers in vertical type.
    for (orientation, alignment, number) in [
        (Horizontal, Default, 2),
        (Horizontal, RomanBaseline, 2),
        (Horizontal, EmBoxCenter, 3),
        (Vertical, Default, 2),
        (Vertical, EmBoxCenter, 2),
        (Vertical, RomanBaseline, 3),
        (Horizontal, EmBoxBottom, 0),
        (Horizontal, IcfBottom, 1),
        (Vertical, IcfTop, 4),
        (Vertical, EmBoxTop, 5),
    ] {
        let style = CharacterStyle {
            tsume: 0.5,
            alignment,
            ..CharacterStyle::new(noto(), 32.0)
        };
        let t = Text {
            orientation,
            ..Text::new("ab", style)
        };
        let psd = written(vec![Layer::text(t, (200.0, 10.0))]);
        let (_, e) = type_of(&psd, 0);
        let sheet = e.at("EngineDict/StyleRun/RunArray/0/StyleSheet/StyleSheetData");
        assert_eq!(sheet.at("Tsume"), &Engine::Real(0.5));
        assert_eq!(sheet.at("StyleRunAlignment"), &Engine::Int(number));
        let txt2 = super::reader::txt2(psd.txt2.as_ref().unwrap());
        let run = txt2.at("1/1/0/0/6/0/0/0/0/6");
        assert_eq!(run.at("36"), &Engine::Real(0.5));
        assert_eq!(run.at("37"), &Engine::Int(number), "{alignment:?}");
    }
}

#[test]
fn the_anti_aliasing_is_written_as_photoshop_names_it() {
    for (anti_alias, name, number) in [
        (AntiAlias::None, "Anno", 0),
        (AntiAlias::Crisp, "AnCr", 1),
        (AntiAlias::Strong, "AnSt", 2),
        (AntiAlias::Smooth, "AnSm", 3),
        (AntiAlias::Sharp, "antiAliasSharp", 4),
    ] {
        let t = Text {
            anti_alias,
            ..red_hamburg()
        };
        let (tysh, e) = type_of(&written(vec![Layer::text(t, (20.5, 70.0))]), 0);
        assert_eq!(
            tysh.text.get("AntA"),
            Some(&Value::Enumerated("Annt".into(), name.into()))
        );
        assert_eq!(e.at("EngineDict/AntiAlias"), &Engine::Int(number));
    }
}

#[test]
fn engine_data_holds_the_text_font_size_and_color() {
    let (_, e) = type_of(&written(vec![Layer::text(red_hamburg(), (20.5, 70.0))]), 0);
    assert_eq!(
        e.at("EngineDict/Editor/Text"),
        &Engine::String("Hamburg\r".into())
    );
    // One paragraph run and one style run over the text and its final \r.
    let lengths = Engine::Array(vec![Engine::Int(8)]);
    assert_eq!(e.at("EngineDict/ParagraphRun/RunLengthArray"), &lengths);
    assert_eq!(e.at("EngineDict/StyleRun/RunLengthArray"), &lengths);
    let style = e.at("EngineDict/StyleRun/RunArray/0/StyleSheet/StyleSheetData");
    assert_eq!(style.at("Font"), &Engine::Int(0));
    assert_eq!(style.at("FontSize"), &Engine::Real(48.0));
    let argb = [1.0, 200.0 / 255.0, 30.0 / 255.0, 40.0 / 255.0];
    let Engine::Array(values) = style.at("FillColor/Values") else {
        panic!("no color");
    };
    for (v, expected) in values.iter().zip(argb) {
        assert!(
            matches!(v, Engine::Real(v) if (v - expected).abs() < 1e-5),
            "{v:?}"
        );
    }
    // Font 0 is the layer's, TrueType; font 1 the default sheet's.
    let font = e.at("ResourceDict/FontSet/0");
    assert_eq!(font.at("Name"), &Engine::String("NotoSans-Regular".into()));
    assert_eq!(
        (font.at("FontType"), font.at("Script")),
        (&Engine::Int(1), &Engine::Int(0))
    );
    assert_eq!(
        e.at("ResourceDict/FontSet/1/Name"),
        &Engine::String("MyriadPro-Regular".into())
    );
    assert_eq!(e.at("EngineDict/AntiAlias"), &Engine::Int(3));
    assert_eq!(e.at("ResourceDict/SmallCapSize"), &Engine::Real(0.7));
    assert_eq!(e.at("ResourceDict"), e.at("DocumentResources"));
    let frame = e.at("EngineDict/Rendered/Shapes/Children/0");
    assert_eq!(frame.at("ShapeType"), &Engine::Int(0));
    assert_eq!(
        frame.at("Cookie/Photoshop/PointBase"),
        &Engine::Array(vec![Engine::Real(0.0); 2])
    );
}

#[test]
fn type_measured_in_points_is_written_in_pixels_at_the_resolution() {
    // 12 points at 300 ppi are 50 pixels, as Photoshop stores them; 1.5 points 6.25.
    let points = Canvas {
        ppi: 300.0,
        type_unit: Unit::Points,
        ..Canvas::new(400, 120)
    };
    let style = |size: f32, baseline_shift: f32| CharacterStyle {
        baseline_shift,
        ..CharacterStyle::new(noto(), size)
    };
    let write = |canvas: Canvas, style: CharacterStyle| {
        let mut doc = Document::new(canvas).unwrap();
        doc.add(Layer::text(Text::new("Hamburg", style), (20.0, 70.0)))
            .unwrap();
        read(&saved(&doc, false).unwrap())
    };
    let psd = write(points, style(12.0, 1.5));
    assert_eq!(psd.resources[0].1[..4], (300u32 << 16).to_be_bytes());
    let (_, e) = type_of(&psd, 0);
    let sheet = e.at("EngineDict/StyleRun/RunArray/0/StyleSheet/StyleSheetData");
    assert_eq!(sheet.at("FontSize"), &Engine::Real(50.0));
    assert_eq!(sheet.at("BaselineShift"), &Engine::Real(6.25));
    // Drawn as the same type given in pixels.
    let pixels = write(Canvas::new(400, 120), style(50.0, 6.25));
    assert_eq!(psd.layers[0].channels, pixels.layers[0].channels);

    // Photoshop's ranges are in points whatever the unit: 1296 points, 5400 pixels at 300 ppi.
    let size = |canvas: Canvas, size: f32| {
        let t = Text::new("a", CharacterStyle::new(noto(), size));
        Document::new(canvas)
            .unwrap()
            .add(Layer::text(t, (0.0, 0.0)))
    };
    let e = size(points, 1296.5).unwrap_err().to_string();
    assert!(e.contains("0.01 to 1296 points, not 1296.5"), "{e}");
    let e = size(Canvas::new(100, 100), 1296.5).unwrap_err().to_string();
    assert!(e.contains("0.01 to 1296 pixels, not 1296.5"), "{e}");
    let at_300 = Canvas {
        ppi: 300.0,
        ..Canvas::new(100, 100)
    };
    size(at_300, 1296.5).unwrap();
    let e = size(at_300, 5401.0).unwrap_err().to_string();
    assert!(
        e.contains("0.04 to 5400 pixels at 300 ppi, not 5401"),
        "{e}"
    );
}

#[test]
fn fonts_are_listed_with_their_outlines_and_script() {
    let font_of = |font: &str, text: &str| {
        let t = point(text, &instance(font), 30.0);
        let (_, e) = type_of(&written(vec![Layer::text(t, (10.0, 60.0))]), 0);
        e.at("ResourceDict/FontSet/0").clone()
    };
    let cff = font_of("CffSans-Subset.otf", "AV");
    assert_eq!(cff.at("FontType"), &Engine::Int(0));
    let japanese = font_of("NotoSansJP-Regular.ttf", "日本");
    assert_eq!(japanese.at("Script"), &Engine::Int(1));
}

#[test]
fn text_with_parentheses_and_backslashes_survives_engine_data() {
    let text = "a(b)c\\d \u{5C00}";
    let t = point(text, &instance("NotoSans-Regular.ttf"), 20.0);
    let (tysh, e) = type_of(&written(vec![Layer::text(t, (10.0, 60.0))]), 0);
    assert_eq!(
        e.at("EngineDict/Editor/Text"),
        &Engine::String(format!("{text}\r"))
    );
    assert_eq!(
        tysh.text.get("Txt "),
        Some(&Value::Text(format!("{text}\0")))
    );
}

#[test]
fn type_layers_are_numbered_and_mixed_with_raster_layers() {
    let font = instance("NotoSans-Regular.ttf");
    let psd = written(vec![
        Layer::text(point("one", &font, 20.0), (10.0, 40.0)),
        Layer::image(solid(400, 120, [255, 255, 255, 255]), (0.0, 0.0)),
        Layer::text(point("two", &font, 20.0), (10.0, 90.0)),
    ]);
    assert!(psd.layers[1].block("TySh").is_none());
    for (layer, index) in [(0, 0), (2, 1)] {
        let (tysh, _) = type_of(&psd, layer);
        assert_eq!(tysh.text.get("TextIndex"), Some(&Value::Integer(index)));
    }
}

#[test]
fn point_type_outside_photoshops_ranges_is_refused() {
    let font = instance("NotoSans-Regular.ttf");
    let bad = [
        (point("tiny", &font, 0.0), 0.0),
        (point("huge", &font, 1296.5), 0.0),
        (point("nan", &font, f32::NAN), 0.0),
        (point("nowhere", &font, 20.0), f32::INFINITY),
    ];
    let mut doc = Document::new(Canvas::new(100, 100)).unwrap();
    for (t, x) in bad {
        let text = t.text();
        let e = doc.add(Layer::text(t, (x, 0.0))).unwrap_err().to_string();
        assert!(e.contains(&format!("{text:?}")), "{e}");
    }
    assert!(doc.names().is_empty());
}

#[test]
fn type_is_merged_with_the_text_gamma() {
    // White type on black: its edges come out lighter than a plain mix would make them.
    let font = instance("NotoSans-Regular.ttf");
    let white = CharacterStyle {
        color: [255, 255, 255],
        ..CharacterStyle::new(&font, 40.0)
    };
    let t = Text::new("o", white);
    // The type's coverage: its layer's alpha.
    let alone = written(vec![Layer::text(t.clone(), (10.0, 60.0))]);
    let (coverage, left, top) = layer_image(&alone.layers[0]);
    let mut doc = Document::new(Canvas::new(60, 80)).unwrap();
    doc.add(Layer::image(solid(60, 80, [0, 0, 0, 255]), (0.0, 0.0)))
        .unwrap();
    doc.add(Layer::text(t, (10.0, 60.0))).unwrap();
    let merged = doc.composite().unwrap();
    let mut lighter = 0;
    for y in 0..coverage.height() as i32 {
        for x in 0..coverage.width() as i32 {
            let (cx, cy) = (left + x, top + y);
            let coverage = coverage.pixels()[((y * coverage.width() as i32 + x) * 4 + 3) as usize];
            let i = ((cy * 60 + cx) * 4) as usize;
            if coverage > 20 && coverage < 235 {
                assert!(
                    merged.pixels()[i] >= coverage,
                    "{} at {coverage}",
                    merged.pixels()[i]
                );
                lighter += usize::from(merged.pixels()[i] > coverage + 5);
            }
        }
    }
    assert!(lighter > 10, "{lighter}");
}

#[test]
fn a_first_baseline_is_written_in_txt2_unless_it_is_the_default() {
    use sazba::{FirstBaseline, FirstBaselineMode, Frame};
    let first = |first_baseline| {
        let mut t = point("Kiel", &noto(), 24.0).in_box(120.0, 30.0);
        t.frame = Frame::Box {
            width: 120.0,
            height: 30.0,
            first_baseline,
        };
        let mut doc = Document::new(Canvas::new(400, 120)).unwrap();
        doc.add(Layer::text(t, (0.0, 0.0))).unwrap();
        let psd = read(&saved(&doc, false).unwrap());
        let txt2 = super::reader::txt2(psd.txt2.as_ref().unwrap());
        let Engine::Dict(data) = txt2.at("0/8/0/0/0/2") else {
            panic!("no frame data");
        };
        data.iter().find(|(k, _)| k == "10").map(|(_, v)| v.clone())
    };
    assert_eq!(first(FirstBaseline::default()), None);
    let x_height = FirstBaseline {
        mode: FirstBaselineMode::XHeight,
        offset: 12.5,
    };
    let written = first(x_height).unwrap();
    assert_eq!(written.at("0"), &Engine::Int(4));
    assert_eq!(written.at("1"), &Engine::Real(12.5));
}

#[test]
fn area_type_is_written_with_its_shape() {
    use sazba::Shape;
    let corners = [(30.0, 10.0), (130.0, 10.0), (80.0, 90.0)];
    let shape = Shape::polygon(&corners).unwrap();
    let t = point("Kiel", &noto(), 24.0).in_shape(shape);
    let psd = written(vec![Layer::text(t, (50.0, 20.0))]);
    // The path from the top left corner of its bounds, each side a curve.
    let txt2 = super::reader::txt2(psd.txt2.as_ref().unwrap());
    let Engine::Array(path) = txt2.at("0/8/0/0/0/1/0") else {
        panic!("no path");
    };
    let side = |a: (f64, f64), b: (f64, f64)| [a.0, a.1, a.0, a.1, b.0, b.1, b.0, b.1];
    let expected = [
        side((0.0, 0.0), (100.0, 0.0)),
        side((100.0, 0.0), (50.0, 80.0)),
        side((50.0, 80.0), (0.0, 0.0)),
    ];
    let expected: Vec<Engine> = expected.into_iter().flatten().map(Engine::Real).collect();
    assert_eq!(path, &expected);
    let data = txt2.at("0/8/0/0/0/2");
    assert_eq!(data.at("0"), &Engine::Int(1));
    let range = Engine::Array(vec![Engine::Real(-3.0), Engine::Real(-3.0)]);
    assert_eq!(data.at("6"), &range);
    assert_eq!(data.at("11/4"), &Engine::Int(-3));
}

#[test]
fn type_on_a_path_is_written_with_its_path_and_range() {
    use sazba::{Frame, Path};
    let path = Path::polyline(&[(10.0, 30.0), (110.0, 30.0), (110.0, 80.0)], false).unwrap();
    for flip in [false, true] {
        let mut t = point("Kiel", &noto(), 24.0).on_path(path.clone());
        t.frame = Frame::Path {
            path: path.clone(),
            start: 50.0,
            end: None,
            flip,
        };
        let psd = written(vec![Layer::text(t, (10.0, 30.0))]);
        let txt2 = super::reader::txt2(psd.txt2.as_ref().unwrap());
        let Engine::Array(points) = txt2.at("0/8/0/0/0/1/0") else {
            panic!("no path");
        };
        let side = |a: (f64, f64), b: (f64, f64)| [a.0, a.1, a.0, a.1, b.0, b.1, b.0, b.1];
        let expected = [
            side((0.0, 0.0), (100.0, 0.0)),
            side((100.0, 0.0), (100.0, 50.0)),
        ];
        let expected: Vec<Engine> = expected.into_iter().flatten().map(Engine::Real).collect();
        assert_eq!(points, &expected);
        // A path (`/0` 2), the text from halfway along the first side to just short of the end.
        let data = txt2.at("0/8/0/0/0/2");
        assert_eq!(data.at("0"), &Engine::Int(2));
        let Engine::Array(range) = data.at("6") else {
            panic!("no range");
        };
        let range: Vec<f64> = (range.iter())
            .map(|v| match v {
                Engine::Real(v) => *v,
                _ => f64::NAN,
            })
            .collect();
        assert!(
            (range[0] - 0.5).abs() < 1e-3 && (range[1] - 1.999).abs() < 1e-6,
            "{range:?}"
        );
        let Engine::Dict(path_data) = data.at("11") else {
            panic!("no path data");
        };
        let flipped = path_data
            .iter()
            .any(|(k, v)| k == "0" && *v == Engine::Bool(true));
        assert_eq!(flipped, flip);
    }
}

#[test]
fn paragraph_type_is_written_with_its_box() {
    let t = point("Hamburg Bremen Kiel", &noto(), 24.0).in_box(120.0, 30.0);
    let mut doc = Document::new(Canvas::new(400, 120)).unwrap();
    doc.add(Layer::text(t, (10.5, 20.0))).unwrap();
    // Two lines wrap, the third is hidden.
    assert_eq!(
        doc.warnings(),
        [Warning::Overflow {
            layer: "Hamburg Bremen Kiel".into()
        }]
    );
    let psd = read(&saved(&doc, false).unwrap());
    let (tysh, e) = type_of(&psd, 0);
    // The box's top left corner is the origin of text space.
    assert_eq!(tysh.transform, [1.0, 0.0, 0.0, 1.0, 10.5, 20.0]);
    let bounds = rect(tysh.text.get("bounds"));
    assert!(bounds[0] <= 0.0 && bounds[1] <= 0.0 && bounds[2] >= 120.0 && bounds[3] >= 30.0);
    let frame = e.at("EngineDict/Rendered/Shapes/Children/0");
    assert_eq!(frame.at("ShapeType"), &Engine::Int(1));
    assert_eq!(frame.at("Cookie/Photoshop/ShapeType"), &Engine::Int(1));
    assert_eq!(frame.at("Cookie/Photoshop/Base/ShapeType"), &Engine::Int(1));
    assert_eq!(
        frame.at("Cookie/Photoshop/BoxBounds"),
        &Engine::Array([0.0, 0.0, 120.0, 30.0].map(Engine::Real).to_vec())
    );
    // Txt2's frame: a box (`/0` 1), its four sides as the path, path range and data -2.
    let txt2 = super::reader::txt2(psd.txt2.as_ref().unwrap());
    let frame = txt2.at("0/8/0/0/0");
    assert_eq!(frame.at("2/0"), &Engine::Int(1));
    assert_eq!(frame.at("2/6"), &Engine::Array(vec![Engine::Real(-2.0); 2]));
    assert_eq!(frame.at("2/11/4"), &Engine::Int(-2));
    let Engine::Array(path) = frame.at("1/0") else {
        panic!("no path");
    };
    let corners: Vec<f64> = path
        .chunks(8)
        .flat_map(|segment| segment[..2].to_vec())
        .map(|v| match v {
            Engine::Real(v) => v,
            v => panic!("{v:?}"),
        })
        .collect();
    assert_eq!(corners, [0.0, 0.0, 120.0, 0.0, 120.0, 30.0, 0.0, 30.0]);
}

#[test]
fn a_warp_is_written_with_the_text_box_it_bends() {
    let mut t = point("Kiel", &noto(), 24.0);
    t.warp = Some(Warp {
        horizontal_distortion: 20.0,
        vertical_distortion: -30.0,
        orientation: Orientation::Vertical,
        ..Warp::new(WarpStyle::ArcUpper, -45.5)
    });
    let psd = written(vec![
        Layer::text(t, (50.0, 50.0)),
        Layer::text(point("Kiel", &noto(), 24.0), (50.0, 90.0)),
    ]);
    let names = |style: &str, orientation: &str| {
        (
            Some(Value::Enumerated("warpStyle".into(), style.into())),
            Some(Value::Enumerated("Ornt".into(), orientation.into())),
        )
    };
    let read = |i| {
        let t = type_of(&psd, i).0;
        let percents = ["warpValue", "warpPerspective", "warpPerspectiveOther"]
            .map(|key| t.warp.get(key).cloned());
        let names = (
            t.warp.get("warpStyle").cloned(),
            t.warp.get("warpRotate").cloned(),
        );
        (names, percents, t)
    };
    let (warped, percents, t) = read(0);
    assert_eq!(warped, names("warpArcUpper", "Vrtc"));
    assert_eq!(
        percents,
        [-45.5, 20.0, -30.0].map(|v| Some(Value::Double(v)))
    );
    let bounds = rect(t.text.get("bounds"));
    assert_eq!(t.warped_box, bounds.map(|v| v as f32));
    // Without a warp: none, over an empty box.
    let (plain, percents, t) = read(1);
    assert_eq!(plain, names("warpNone", "Hrzn"));
    assert_eq!(percents, [0.0; 3].map(|v| Some(Value::Double(v))));
    assert_eq!(t.warped_box, [0.0; 4]);
}

/// The font `name` with the advance of `c`'s glyph in table `tag` (`hmtx` or `vmtx`) set to 0.
fn without_advance(name: &str, tag: &[u8; 4], c: char) -> Instance {
    use skrifa::MetadataProvider;
    let path = format!("{}/tests/fonts/{name}", env!("CARGO_MANIFEST_DIR"));
    let mut data = std::fs::read(path).unwrap();
    let (offset, id) = {
        let face = skrifa::FontRef::new(&data).unwrap();
        let record = (face.table_directory.table_records().iter())
            .find(|r| r.tag() == skrifa::Tag::new(tag))
            .unwrap();
        (
            record.offset() as usize,
            face.charmap().map(c).unwrap().to_u32() as usize,
        )
    };
    data[offset + 4 * id..offset + 4 * id + 2].fill(0);
    Instance::from(&Font::from_bytes(data).unwrap())
}

#[test]
fn characters_a_font_lacks_are_drawn_with_a_warning() {
    let mut doc = Document::new(Canvas::new(400, 120)).unwrap();
    // Japanese in a Latin font: drawn as its missing-glyph box, in a rasterized layer too.
    let text = point("Kiel 東京", &noto(), 30.0);
    doc.add(Layer::text(text.clone(), (10.0, 40.0))).unwrap();
    doc.add_rasterized(Layer::text(text, (10.0, 80.0))).unwrap();
    let missing = |layer: &str| Warning::MissingGlyphs {
        layer: layer.into(),
        characters: vec![(5, '東'), (8, '京')],
    };
    assert_eq!(doc.warnings(), [missing("Kiel 東京"), missing("Kiel 東京")]);
    let message = missing("x").to_string();
    assert!(message.ends_with(": '東' U+6771 at byte 5, '京' U+4EAC at byte 8"));
    assert_eq!(
        missing("x").headline() + " '東' U+6771 at byte 5, '京' U+4EAC at byte 8",
        message
    );
    assert_eq!(missing("x").characters(), [(5, '東'), (8, '京')]);
    // A letter without width.
    let broken = without_advance("NotoSans-Regular.ttf", b"hmtx", 'e');
    doc.add(Layer::text(point("Kiel", &broken, 30.0), (10.0, 40.0)))
        .unwrap();
    // Upright in a column, a kanji without height; turned, Latin is never checked.
    let broken = without_advance("NotoSansJP-Regular.ttf", b"vmtx", '本');
    let mut column = point("日本 Kiel", &broken, 30.0);
    column.orientation = Orientation::Vertical;
    doc.add(Layer::text(column.clone(), (200.0, 10.0))).unwrap();
    doc.add_rasterized(Layer::text(column, (300.0, 10.0)))
        .unwrap();
    assert_eq!(
        doc.warnings()[2..],
        [
            Warning::ZeroWidth {
                layer: "Kiel".into(),
                characters: vec![(2, 'e')],
            },
            Warning::ZeroVerticalAdvance {
                layer: "日本 Kiel".into(),
                characters: vec![(3, '本')],
            },
        ]
    );
}

#[test]
fn transformed_type_is_drawn_through_its_matrix_and_writes_it() {
    let t = point("Hamburg", &noto(), 40.0);
    let psd = written(vec![
        Layer::text(t.clone(), (100.0, 60.0)),
        Layer::text(t.clone().rotated(90.0), (300.0, 10.0)),
        Layer::text(
            Text {
                transform: [-1.0, 0.0, 0.0, 1.0],
                ..t.clone()
            },
            (250.0, 110.0),
        ),
    ]);
    let size = |i: usize| {
        let [top, left, bottom, right] = psd.layers[i].bounds;
        (right - left, bottom - top)
    };
    // A quarter turn clockwise: down the canvas from the point, the letters' tops to its right
    // and the descenders to its left.
    let ((w, h), (w90, h90)) = (size(0), size(1));
    assert!(
        (w90 - h).abs() <= 1 && (h90 - w).abs() <= 1,
        "{:?}",
        (w, h, w90, h90)
    );
    let [top, left, _, right] = psd.layers[1].bounds;
    assert!(
        top >= 10 && left < 300 && right - 300 > 300 - left,
        "{:?}",
        psd.layers[1].bounds
    );
    // Flipped: as wide, left of the point.
    assert!((size(2).0 - w).abs() <= 1 && psd.layers[2].bounds[3] <= 251);
    let (xx, xy) = (90f64.to_radians().cos(), 90f64.to_radians().sin());
    assert_eq!(type_of(&psd, 1).0.transform, [xx, xy, -xy, xx, 300.0, 10.0]);
    assert_eq!(
        type_of(&psd, 2).0.transform,
        [-1.0, 0.0, 0.0, 1.0, 250.0, 110.0]
    );
    // The text box stays in text space.
    assert_eq!(
        rect(type_of(&psd, 1).0.text.get("bounds")),
        rect(type_of(&psd, 0).0.text.get("bounds"))
    );
}

#[test]
fn transforms_that_flatten_the_text_or_blow_it_up_are_refused() {
    let mut doc = Document::new(Canvas::new(400, 120)).unwrap();
    let t = point("Kiel", &noto(), 30.0);
    for transform in [
        [1.0, 0.0, 0.0, 0.0],
        [1.0, 2.0, 0.5, 1.0],
        [101.0, 0.0, 0.0, 1.0],
        [f64::NAN, 0.0, 0.0, 1.0],
    ] {
        let layer = Layer::text(
            Text {
                transform,
                ..t.clone()
            },
            (10.0, 40.0),
        );
        let error = doc.add(layer).unwrap_err().to_string();
        assert!(error.contains("transform"), "{error}");
    }
}

#[test]
fn a_layer_refused_once_its_text_is_set_leaves_no_warning() {
    // Its shadow would be drawn over more than 64 megapixels.
    let mut layer = Layer::text(
        Text::new("\u{65e5}", CharacterStyle::new(noto(), 20.0)),
        (9.0, 40.0),
    );
    layer.effects = vec![sazba::Effect::DropShadow(sazba::DropShadow {
        distance: 30_000.0,
        ..Default::default()
    })];
    let mut doc = Document::new(Canvas::new(100, 100)).unwrap();
    assert!(doc.add_rasterized(layer.clone()).is_err());
    assert!(doc.names().is_empty() && doc.warnings().is_empty());
    layer.effects.clear();
    doc.add_rasterized(layer).unwrap();
    assert_eq!(doc.warnings().len(), 1);
}

#[test]
fn a_layout_gives_the_lines_of_a_layer() {
    let mut doc = Document::new(Canvas::new(400, 400)).unwrap();
    let style = CharacterStyle::new(noto(), 20.0);
    let set = |text: Text| doc.layout(&text).unwrap();
    // From a point, a line runs from it; the spaces it ends on don't count.
    let layout = set(Text::new("Kiel  \nUlm", style.clone()));
    assert!(!layout.overflow);
    let [kiel, ulm] = &layout.lines[..] else {
        panic!("{layout:?}");
    };
    assert_eq!((kiel.text.as_str(), kiel.start), ("Kiel  ", 0.0));
    let bare = set(Text::new("Kiel", style.clone()));
    assert!((kiel.end - bare.lines[0].end).abs() < 1e-9);
    assert!((ulm.baseline - kiel.baseline - 24.0).abs() < 1e-4);
    // Centered in a box, each line is as far from both sides.
    let centered = sazba::ParagraphStyle {
        alignment: sazba::Alignment::Center,
        ..Default::default()
    };
    let text = Text::new("Under the internationalization", style.clone()).paragraph(centered);
    let layout = set(text.clone().in_box(120.0, 300.0));
    assert!(layout.lines.iter().any(|l| l.hyphenated));
    assert!(layout.lines.iter().all(|l| !l.text.ends_with('-')));
    for l in &layout.lines {
        assert!((l.start + l.end - 120.0).abs() < 0.02, "{l:?}");
    }
    // Columns go left from the box's right edge, each down from its top.
    let mut columns = Text::new("Kiel\nUlm", style.clone()).in_box(100.0, 200.0);
    columns.orientation = sazba::Orientation::Vertical;
    let layout = set(columns);
    let (a, b) = (&layout.lines[0], &layout.lines[1]);
    assert!(b.baseline < a.baseline && a.baseline < 100.0 && a.start == 0.0);
    // Text past the end of its box or its path is hidden, as the layer warns.
    let path = sazba::Path::polyline(&[(0.0, 0.0), (60.0, 0.0)], false).unwrap();
    let long = Text::new("Under the bridge", style);
    for text in [long.clone().in_box(60.0, 30.0), long.on_path(path)] {
        assert!(doc.layout(&text).unwrap().overflow);
        doc.add(Layer::text(text, (5.0, 5.0))).unwrap();
    }
    assert_eq!(doc.warnings().len(), 2);
}
