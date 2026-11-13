//! Type layers: their pixels, `TySh` block and EngineData.

use super::reader::{Engine, Psd, TySh, Value, engine_data, read, tysh};
use super::{plane, solid};
use sazba::{CharStyle, Document, Font, Instance, Language, Layer, PointType, render, shape};

fn instance(name: &str) -> Instance {
    let path = format!("{}/tests/fonts/{name}", env!("CARGO_MANIFEST_DIR"));
    Font::from_file(path, 0).unwrap().default_instance()
}

/// A document of `layers` on a 400 × 120 canvas, written and read back.
fn written(layers: Vec<Layer>) -> Psd {
    let mut doc = Document::new(400, 120).unwrap();
    for layer in layers {
        doc.add(layer).unwrap();
    }
    read(&doc.to_psd().unwrap())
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

/// Point type of `text` in `font` at `size`, from `origin`, in black.
fn point(text: &str, font: &Instance, size: f32, origin: (f32, f32)) -> PointType {
    PointType::new(text, CharStyle::new(font, size), origin)
}

fn noto() -> Instance {
    instance("NotoSans-Regular.ttf")
}

fn red_hamburg() -> PointType {
    let style = CharStyle {
        color: [200, 30, 40],
        ..CharStyle::new(&noto(), 48.0)
    };
    PointType::new("Hamburg", style, (20.5, 70.0))
}

#[test]
fn point_type_is_its_rendered_pixels_and_a_tysh_block() {
    let t = red_hamburg();
    let psd = written(vec![Layer::point_type(t.clone())]);
    let layer = &psd.layers[0];
    assert_eq!(layer.name, "Hamburg");
    let keys: Vec<&str> = layer.blocks.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(keys, ["luni", "lyid", "TySh"]);
    // The pixels are the type rendered at its origin, in its color.
    let glyphs = shape(
        &noto(),
        "Hamburg",
        &[] as &[(&str, u32)],
        Language::EnglishUsa,
    )
    .unwrap();
    let image = render(&noto(), &glyphs, 48.0, (20.5, 70.0))
        .unwrap()
        .filled([200, 30, 40]);
    let (l, top) = (image.left, image.top);
    assert_eq!(
        layer.bounds,
        [top, l, top + image.height as i32, l + image.width as i32]
    );
    for ((id, pixels), c) in layer.channels.iter().zip([3, 0, 1, 2]) {
        assert_eq!(pixels.as_ref(), Some(&plane(&image, c)), "channel {id}");
    }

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
    let (tysh, _) = type_of(&written(vec![Layer::point_type(t.clone())]), 0);
    let metrics = noto().metrics();
    let glyphs = shape(
        &noto(),
        "Hamburg",
        &[] as &[(&str, u32)],
        Language::EnglishUsa,
    )
    .unwrap();
    let advance: f32 = glyphs.iter().map(|g| g.advance).sum::<f32>() * 48.0;
    let [l, top, r, b] = rect(tysh.text.get("bounds"));
    let near = |a: f64, b: f32| (a - f64::from(b)).abs() < 1e-3;
    assert!(l == 0.0 && near(r, advance), "{l} {r} vs {advance}");
    assert!(near(top, -metrics.em_box_top * 48.0) && near(b, metrics.bbox_bottom * 48.0));
    // The ink is inside it, in text space: the mask's box moved back by the origin.
    let [il, it, ir, ib] = rect(tysh.text.get("boundingBox"));
    assert!(
        il > l && it > top && ir < r && ib <= b,
        "{il} {it} {ir} {ib}"
    );
    let mask = render(&noto(), &glyphs, 48.0, (20.5, 70.0)).unwrap();
    assert_eq!((il + 20.5).floor() as i32, mask.left);
    assert_eq!((it + 70.0).floor() as i32, mask.top);
}

#[test]
fn engine_data_holds_the_text_font_size_and_color() {
    let (_, e) = type_of(&written(vec![Layer::point_type(red_hamburg())]), 0);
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
fn fonts_are_listed_with_their_outlines_and_script() {
    let font_of = |font: &str, text: &str| {
        let t = point(text, &instance(font), 30.0, (10.0, 60.0));
        let (_, e) = type_of(&written(vec![Layer::point_type(t)]), 0);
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
    let t = point(text, &instance("NotoSans-Regular.ttf"), 20.0, (10.0, 60.0));
    let (tysh, e) = type_of(&written(vec![Layer::point_type(t)]), 0);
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
        Layer::point_type(point("one", &font, 20.0, (10.0, 40.0))),
        Layer::new("paper", solid(0, 0, 400, 120, [255, 255, 255, 255])),
        Layer::point_type(point("two", &font, 20.0, (10.0, 90.0))),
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
    let variable = Font::from_file(
        format!(
            "{}/tests/fonts/NotoSans-Variable.ttf",
            env!("CARGO_MANIFEST_DIR")
        ),
        0,
    )
    .unwrap();
    let bold = variable.instance(&[("wght", 700.0)]);
    let bad = [
        point("tiny", &font, 0.0, (0.0, 0.0)),
        point("huge", &font, 1296.5, (0.0, 0.0)),
        point("nan", &font, f32::NAN, (0.0, 0.0)),
        point("nowhere", &font, 20.0, (f32::INFINITY, 0.0)),
        point("bold", &bold, 20.0, (0.0, 0.0)),
    ];
    let mut doc = Document::new(100, 100).unwrap();
    for t in bad {
        let text = t.text();
        let e = doc.add(Layer::point_type(t)).unwrap_err().to_string();
        assert!(e.contains(&format!("{text:?}")), "{e}");
    }
    assert!(doc.layers().is_empty());
    // A variable font at its default location is fine.
    let regular = point("regular", &variable.default_instance(), 20.0, (0.0, 50.0));
    doc.add(Layer::point_type(regular)).unwrap();
}

#[test]
fn type_is_merged_with_the_text_gamma() {
    // White type on black: its edges come out lighter than a plain mix would make them.
    let font = instance("NotoSans-Regular.ttf");
    let white = CharStyle {
        color: [255, 255, 255],
        ..CharStyle::new(&font, 40.0)
    };
    let t = PointType::new("o", white, (10.0, 60.0));
    let mut doc = Document::new(60, 80).unwrap();
    doc.add(Layer::new("black", solid(0, 0, 60, 80, [0, 0, 0, 255])))
        .unwrap();
    doc.add(Layer::point_type(t.clone())).unwrap();
    let merged = doc.composite().unwrap();
    let glyphs = shape(&font, "o", &[] as &[(&str, u32)], Language::EnglishUsa).unwrap();
    let mask = render(&font, &glyphs, 40.0, (10.0, 60.0)).unwrap();
    let mut lighter = 0;
    for y in 0..mask.height as i32 {
        for x in 0..mask.width as i32 {
            let (cx, cy) = (mask.left + x, mask.top + y);
            let coverage = mask.at(cx, cy);
            let i = ((cy * 60 + cx) * 4) as usize;
            if coverage > 20 && coverage < 235 {
                assert!(
                    merged.pixels[i] >= coverage,
                    "{} at {coverage}",
                    merged.pixels[i]
                );
                lighter += usize::from(merged.pixels[i] > coverage + 5);
            }
        }
    }
    assert!(lighter > 10, "{lighter}");
}
