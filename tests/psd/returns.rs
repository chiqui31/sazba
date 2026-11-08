//! Returns: hard and soft, from every convention, as Photoshop writes them, and the lines they
//! make.

use super::reader::{Engine, Value, engine_data, read, txt2, tysh};
use super::{noto, one, written};
use sazba::{CharStyle, Document, Layer, PointType, Warning};

/// A run array's lengths.
fn lengths(v: &Engine) -> Vec<i64> {
    let Engine::Array(items) = v else {
        panic!("not an array: {v:?}");
    };
    items
        .iter()
        .map(|i| match i {
            Engine::Int(n) => *n,
            Engine::Dict(_) => match i.at("1") {
                Engine::Int(n) => *n,
                v => panic!("{v:?}"),
            },
            v => panic!("{v:?}"),
        })
        .collect()
}

#[test]
fn every_return_is_written_as_photoshops_two_with_a_paragraph_run_per_line() {
    let style = CharStyle::new(&noto(), 20.0);
    let t = PointType::new(
        "a\r\nb\u{2028}c\nd\u{b}e\u{2029}f",
        style.clone(),
        (10.0, 40.0),
    )
    .then(
        "\rg",
        CharStyle {
            size: 30.0,
            ..style
        },
    );
    let mut doc = Document::new(200, 300).unwrap();
    doc.add(Layer::point_type(t)).unwrap();
    assert!(doc.warnings().is_empty());
    let psd = read(&doc.to_psd().unwrap());
    let text = "a\rb\u{3}c\rd\u{3}e\rf\rg\r";

    let e = match tysh(psd.layers[0].block("TySh").unwrap())
        .text
        .get("EngineData")
    {
        Some(Value::RawData(d)) => engine_data(d),
        v => panic!("{v:?}"),
    };
    assert_eq!(e.at("EngineDict/Editor/Text"), &Engine::String(text.into()));
    let paragraphs = lengths(e.at("EngineDict/ParagraphRun/RunLengthArray"));
    assert_eq!(paragraphs, [2, 2, 2, 2, 2, 2, 2]);
    assert_eq!(lengths(e.at("EngineDict/StyleRun/RunLengthArray")), [11, 3]);

    let t = txt2(psd.txt2.as_deref().unwrap());
    let model = t.at("1/1/0/0");
    assert_eq!(model.at("0"), &Engine::String(text.into()));
    assert_eq!(lengths(model.at("5/0")), paragraphs);
    assert_eq!(lengths(model.at("6/0")), [11, 3]);
}

#[test]
fn a_crlf_split_across_spans_is_one_return() {
    let style = CharStyle::new(&noto(), 20.0);
    let w = written(PointType::new("a\r", style.clone(), (10.0, 40.0)).then("\nb", style));
    assert_eq!(
        w.engine.at("EngineDict/Editor/Text"),
        &Engine::String("a\rb\r".into())
    );
    // The return stays with the first span; the second keeps its `b` and the final `\r`.
    assert_eq!(
        lengths(w.engine.at("EngineDict/StyleRun/RunLengthArray")),
        [2, 2]
    );
}

#[test]
fn lines_are_spaced_by_the_largest_size_on_them() {
    let at = |size: f32| CharStyle::new(&noto(), size);
    let x20 = one("x", at(20.0)).bounds;
    let x40 = one("x", at(40.0)).bounds;
    // Two lines at 20 px: the second baseline 24 px lower (auto leading, 120 %).
    let two = one("x\rx", at(20.0)).bounds;
    assert_eq!((two[0], two[1], two[2]), (x20[0], x20[1], x20[2]));
    assert!((two[3] - (x20[3] + 24.0)).abs() < 1e-3, "{two:?}");
    // A soft return spaces lines the same way.
    assert_eq!(one("x\u{2028}x", at(20.0)).bounds, two);
    // The second line has 40 px type: 48 px lower, its box bottom the 40 px one's.
    let mixed = written(PointType::new("x\r", at(20.0), (20.0, 100.0)).then("x", at(40.0)));
    assert!((mixed.bounds[1] - x20[1]).abs() < 1e-3);
    assert!(
        (mixed.bounds[3] - (x40[3] + 48.0)).abs() < 1e-3,
        "{:?}",
        mixed.bounds
    );
    // A text ending with a return ends with an empty line, at the return's size.
    assert_eq!(one("x\r", at(20.0)).bounds[3], two[3]);
}

#[test]
fn ambiguous_returns_are_hard_returns_with_a_warning() {
    let t = PointType::new(
        "a\u{c}b\u{85}c",
        CharStyle::new(&noto(), 20.0),
        (10.0, 40.0),
    );
    assert_eq!(t.ambiguous_returns(), [(1, '\u{c}'), (3, '\u{85}')]);
    let mut doc = Document::new(200, 200).unwrap();
    doc.add(Layer::point_type(t)).unwrap();
    let [Warning::AmbiguousReturns { layer, returns }] = doc.warnings() else {
        panic!("{:?}", doc.warnings());
    };
    assert_eq!(layer, "a b c");
    assert_eq!(returns, &[(1, '\u{c}'), (3, '\u{85}')]);
    let message = doc.warnings()[0].to_string();
    assert!(message.contains("U+000C at byte 1") && message.contains("U+0085 at byte 3"));
    let psd = read(&doc.to_psd().unwrap());
    let t = txt2(psd.txt2.as_deref().unwrap());
    assert_eq!(t.at("1/1/0/0/0"), &Engine::String("a\rb\rc\r".into()));
}

#[test]
fn a_type_layer_is_named_with_a_space_for_each_return() {
    let t = PointType::new(
        "one\r\ntwo\u{3}three",
        CharStyle::new(&noto(), 20.0),
        (0.0, 0.0),
    );
    assert_eq!(Layer::point_type(t).name, "one two three");
}
