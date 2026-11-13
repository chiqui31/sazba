//! Kerning: the font's pairs, pairs measured from the outlines, and fixed amounts, each set on the
//! first character of its pair, and how EngineData and `Txt2` keep them.

use super::reader::Engine;
use super::{each, instance, lengths, near, noto, one, runs, written};
use sazba::{CharStyle, Kerning, Language, PointType, shape};

fn kerned(kerning: Kerning) -> CharStyle {
    CharStyle {
        kerning,
        ..CharStyle::new(&noto(), 20.0)
    }
}

/// The width of a layer's text box.
fn width(w: &super::Written) -> f64 {
    w.bounds[2] - w.bounds[0]
}

/// The width of `text` at 20 px in Noto Sans, each glyph at its own advance.
fn unkerned(text: &str) -> f64 {
    let glyphs = shape(&noto(), text, &[("kern", 0)], Language::EnglishUsa).unwrap();
    glyphs.iter().map(|g| f64::from(g.advance)).sum::<f64>() * 20.0
}

#[test]
fn manual_kerning_sets_each_pair_its_characters_start() {
    // 0 sets each glyph at its advance; the font's own pairs pull `AV` together.
    let zero = width(&one("AVA", kerned(Kerning::Manual(0))));
    assert!(near(zero, unkerned("AVA")), "{zero}");
    assert!(width(&one("AVA", kerned(Kerning::Metrics))) < zero - 1.0);
    // 100/1000 em is 2 px at 20 px, after each character but the last.
    let wide = width(&one("AVA", kerned(Kerning::Manual(100))));
    assert!(near(wide, zero + 4.0), "{wide}");
    // A pair is kerned as its first character says: `A`'s pair with `V` (2 px) and `V`'s with
    // the next span's `A` (2 px); that `A` ends the line, with no pair.
    let t = PointType::new("AV", kerned(Kerning::Manual(100)), (20.0, 100.0))
        .then("A", kerned(Kerning::Metrics));
    assert!(near(width(&written(t)), zero + 4.0));
    // No pair crosses a return.
    let lines = one("AV\rA", kerned(Kerning::Manual(100)));
    assert!(near(width(&lines), unkerned("AV") + 2.0));
}

#[test]
fn optical_kerning_spaces_pairs_by_their_shapes() {
    let optical = width(&one("AVATAR", kerned(Kerning::Optical)));
    let metrics = width(&one("AVATAR", kerned(Kerning::Metrics)));
    let zero = width(&one("AVATAR", kerned(Kerning::Manual(0))));
    assert!(optical < zero - 2.0, "{optical} {zero}");
    assert!((optical - metrics).abs() > 0.1, "{optical} {metrics}");
    // A pair with a space isn't measured: `A V` is set as with kerning 0 around the space.
    let spaced = width(&one("A V", kerned(Kerning::Optical)));
    assert!(near(spaced, unkerned("A V")), "{spaced}");
}

#[test]
fn the_fonts_pairs_stop_where_metrics_kerning_does() {
    // `AV` in metrics, then `A` optical: `VA` is set at its advances, as `AV` alone then `A`.
    let t = PointType::new("AV", kerned(Kerning::Metrics), (20.0, 100.0))
        .then("A", kerned(Kerning::Optical));
    let mixed = width(&written(t));
    let av = width(&one("AV", kerned(Kerning::Metrics)));
    let a = unkerned("A");
    assert!(near(mixed, av + a), "{mixed} {av} {a}");
}

#[test]
fn metrics_kerning_uses_the_fonts_proportional_widths() {
    // Noto Sans JP narrows its brackets and kana with `palt`; kerning 0 leaves them full width.
    let jp = |kerning| CharStyle {
        kerning,
        ..CharStyle::new(&instance("NotoSansJP-Regular.ttf"), 20.0)
    };
    let metrics = width(&one("「あ」", jp(Kerning::Metrics)));
    let zero = width(&one("「あ」", jp(Kerning::Manual(0))));
    assert!(near(zero, 60.0), "{zero}");
    assert!(metrics < zero - 5.0, "{metrics}");
}

#[test]
fn kerning_is_written_on_the_pair_as_each_place_reads_it() {
    let t = PointType::new("abc", kerned(Kerning::Manual(50)), (20.0, 100.0))
        .then("d", kerned(Kerning::Metrics))
        .then("e", kerned(Kerning::Optical));
    let w = written(t);
    // EngineData: the kern on the pair's second character, each in a run of its own. `e` ends
    // the pair `de`, kerned automatically.
    let r = runs(&w);
    let lengths: Vec<i64> = r.iter().map(|(n, _)| *n).collect();
    assert_eq!(lengths, [1, 1, 1, 1, 2]);
    let auto: Vec<&Engine> = r.iter().map(|(_, s)| s.at("AutoKerning")).collect();
    assert_eq!(
        auto,
        [true, false, false, false, true]
            .map(Engine::Bool)
            .iter()
            .collect::<Vec<_>>()
    );
    let kerns: Vec<&Engine> = r.iter().map(|(_, s)| s.at("Kerning")).collect();
    assert_eq!(
        kerns,
        [0, 50, 50, 50, 0]
            .map(Engine::Int)
            .iter()
            .collect::<Vec<_>>()
    );
    // `Txt2`: the mode on each character (0 manual, 1 metrics, 2 optical), and the kern on the
    // pair's first character, in a run of its own.
    assert_eq!(lengths_of(&w.model, "6/0"), [3, 1, 2]);
    assert_eq!(
        each(w.model.at("6/0"), "0/0/6/11"),
        [0, 1, 2].map(Engine::Int).iter().collect::<Vec<_>>()
    );
    assert_eq!(lengths_of(&w.model, "8/0"), [1, 1, 1, 3]);
    let values: Vec<Engine> = each(w.model.at("8/0"), "0").into_iter().cloned().collect();
    let kern = |k: i64| Engine::Dict(vec![("0".into(), Engine::Int(k))]);
    assert_eq!(values, [kern(50), kern(50), kern(50), Engine::Dict(vec![])]);
}

#[test]
fn text_without_manual_kerns_has_no_kerning_runs() {
    let w = one("AV", kerned(Kerning::Manual(0)));
    let Engine::Dict(model) = &w.model else {
        panic!("{:?}", w.model);
    };
    assert!(model.iter().all(|(k, _)| k != "8"));
    assert_eq!(w.model.at("6/0/0/0/0/6/11"), &Engine::Int(0));
}

#[test]
fn kerning_outside_photoshops_range_is_refused() {
    let mut doc = sazba::Document::new(100, 100).unwrap();
    for k in [-1001, 10_001] {
        let t = PointType::new("ab", kerned(Kerning::Manual(k)), (0.0, 50.0));
        assert!(doc.add(sazba::Layer::point_type(t)).is_err());
    }
    for k in [-1000, 10_000] {
        let t = PointType::new("ab", kerned(Kerning::Manual(k)), (0.0, 50.0));
        doc.add(sazba::Layer::point_type(t)).unwrap();
    }
}

fn lengths_of(model: &Engine, path: &str) -> Vec<i64> {
    lengths(model.at(path))
}
