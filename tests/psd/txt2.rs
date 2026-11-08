//! The document's `Txt2` block: the text engine document of every type layer.

use super::reader::{Engine, Value, engine_data, read, txt2, tysh};
use super::{instance, noto, solid};
use sazba::{CharStyle, Document, Layer, PointType};

/// The `Txt2` block of a document of `layers`, parsed, and each type layer's EngineData.
fn written(layers: Vec<Layer>) -> (Option<Engine>, Vec<Engine>) {
    let mut doc = Document::new(400, 200).unwrap();
    for layer in layers {
        doc.add(layer).unwrap();
    }
    let psd = read(&doc.to_psd().unwrap());
    let engines = psd
        .layers
        .iter()
        .filter_map(|l| l.block("TySh"))
        .map(|b| match tysh(b).text.get("EngineData") {
            Some(Value::RawData(d)) => engine_data(d),
            v => panic!("{v:?}"),
        })
        .collect();
    (psd.txt2.as_deref().map(txt2), engines)
}

fn array(v: &Engine) -> &[Engine] {
    match v {
        Engine::Array(items) => items,
        v => panic!("not an array: {v:?}"),
    }
}

#[test]
fn a_document_without_type_has_no_txt2() {
    let (txt2, _) = written(vec![Layer::new("paper", solid(0, 0, 4, 4, [255; 4]))]);
    assert!(txt2.is_none());
}

#[test]
fn each_type_layer_has_a_text_object_in_the_order_of_its_text_index() {
    let font = noto();
    let (txt2, _) = written(vec![
        Layer::point_type(PointType::new(
            "one",
            CharStyle::new(&font, 20.0),
            (10.0, 40.0),
        )),
        Layer::new("paper", solid(0, 0, 4, 4, [255; 4])),
        Layer::point_type(PointType::new(
            "two",
            CharStyle::new(&font, 20.0),
            (10.0, 90.0),
        )),
    ]);
    let t = txt2.unwrap();
    assert_eq!(t.at("98/0"), &Engine::Int(14));
    let objects = array(t.at("1/1"));
    let texts: Vec<&Engine> = objects.iter().map(|o| o.at("0/0")).collect();
    assert_eq!(
        texts,
        [
            &Engine::String("one\r".into()),
            &Engine::String("two\r".into())
        ]
    );
    // Each points at its own point frame: no path, the point type's range.
    for (i, o) in objects.iter().enumerate() {
        assert_eq!(o.at("1/0/0/0"), &Engine::Int(i as i64));
    }
    let frames = array(t.at("0/8/0"));
    assert_eq!(frames.len(), 2);
    let range = Engine::Array(vec![Engine::Real(-1.0); 2]);
    assert!(frames.iter().all(|f| f.at("0/2/6") == &range));
}

#[test]
fn runs_carry_the_same_values_as_engine_data() {
    let red = CharStyle {
        color: [255, 0, 0],
        tracking: 50,
        ..CharStyle::new(&noto(), 30.0)
    };
    let cff = CharStyle {
        underline: true,
        faux_bold: true,
        ..CharStyle::new(&instance("CffSans-Subset.otf"), 20.0)
    };
    let t = PointType::new("Ham", red, (10.0, 60.0)).then("burg", cff);
    let (txt2, engines) = written(vec![Layer::point_type(t)]);
    let (t, e) = (txt2.unwrap(), &engines[0]);
    let model = t.at("1/1/0/0");
    let runs = array(model.at("6/0"));
    let lengths: Vec<&Engine> = runs.iter().map(|r| r.at("1")).collect();
    assert_eq!(lengths, [&Engine::Int(3), &Engine::Int(5)]);
    let paragraph = array(model.at("5/0"));
    assert_eq!(paragraph.len(), 1);
    assert_eq!(paragraph[0].at("1"), &Engine::Int(8));
    // Key by key, the values EngineData holds under names.
    for (run, i) in runs.iter().zip(0..) {
        let txt2 = run.at("0/0/6");
        let engine = e.at(&format!(
            "EngineDict/StyleRun/RunArray/{i}/StyleSheet/StyleSheetData"
        ));
        for (key, name) in [("1", "FontSize"), ("2", "FauxBold"), ("8", "Tracking")] {
            assert_eq!(txt2.at(key), engine.at(name), "run {i}: {name}");
        }
        let flag = |name: &str| engine.at(name) == &Engine::Bool(true);
        assert_eq!(txt2.at("16"), &Engine::Int(i64::from(flag("Underline"))));
        assert_eq!(txt2.at("53/0/1"), engine.at("FillColor/Values"));
        assert_eq!(txt2.at("53/99"), &Engine::Name("SimplePaint".into()));
    }
    // A run's font is its entry in the document's list: CFF Sans' in faux bold.
    let font = |run: &Engine| match run.at("0/0/6/0") {
        Engine::Int(i) => t.at(&format!("0/1/0/{i}/0")).clone(),
        v => panic!("{v:?}"),
    };
    let cff = font(&runs[1]);
    assert_eq!(cff.at("99"), &Engine::Name("CoolTypeFont".into()));
    assert_eq!(cff.at("0/0"), &Engine::String("CFFSansTest-Regular".into()));
    assert_eq!(
        (cff.at("0/2"), cff.at("0/3")),
        (&Engine::Int(0), &Engine::Int(2))
    );
    assert_eq!(
        font(&runs[0]).at("0/0"),
        &Engine::String("NotoSans-Regular".into())
    );
}

#[test]
fn the_document_has_its_default_styles_sets_and_settings() {
    let t = PointType::new("a", CharStyle::new(&noto(), 20.0), (10.0, 60.0));
    let (txt2, _) = written(vec![Layer::point_type(t)]);
    let t = txt2.unwrap();
    // The normal sheets hold the default styles.
    for (sheets, properties, defaults) in [("0/5", "6", "1/2"), ("0/6", "5", "1/3")] {
        let sheet = &array(t.at(&format!("{sheets}/0")))[0];
        assert_eq!(sheet.at("0/0"), &Engine::String("Normal RGB".into()));
        assert_eq!(sheet.at(&format!("0/{properties}")), t.at(defaults));
    }
    // After the layer's font, the hidden characters' and the default styles'.
    let fonts = array(t.at("0/1/0"));
    let names: Vec<&Engine> = fonts.iter().map(|f| f.at("0/0/0")).collect();
    let name = |n: &str| Engine::String(n.into());
    assert_eq!(
        names,
        [
            &name("NotoSans-Regular"),
            &name("AdobeInvisFont"),
            &name("MyriadPro-Regular")
        ]
    );
    assert!(matches!(fonts[0].at("0/0/5"), Engine::String(v) if v.starts_with("Version")));
    assert_eq!(t.at("1/0/0/0"), &Engine::Int(1));
    assert_eq!(
        (t.at("1/2/0"), t.at("1/2/91")),
        (&Engine::Int(2), &Engine::Int(2))
    );
    // The sets runs refer to by index.
    for (set, n) in [("0/2", 1), ("0/3", 9), ("0/4", 6), ("0/9", 11)] {
        assert_eq!(array(t.at(&format!("{set}/0"))).len(), n, "{set}");
        assert_eq!(array(t.at(&format!("{set}/1"))).len(), n, "{set}");
    }
    assert_eq!(t.at("1/0/3"), &Engine::Real(0.583));
    assert_eq!(t.at("1/0/7"), &Engine::Real(0.7));
    assert_eq!(array(t.at("1/0/9")).len(), 46);
    // The engine's version, in the document and in each text object.
    assert_eq!(t.at("1/4/3"), &Engine::String("Photoshop".into()));
    assert_eq!(t.at("1/1/0/1/4"), t.at("1/4"));
}
