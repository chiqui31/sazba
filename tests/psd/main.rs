//! PSD files: written, then read back by a small reader of the format, here. One test program,
//! a module per kind of layer.

// A failing test panics, as tests should.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod effects;
mod features;
mod kerning;
mod paragraphs;
mod raster;
mod reader;
mod returns;
mod styles;
mod synthetic;
mod text;
mod txt2;

use reader::{Engine, Value, engine_data, read, txt2, tysh};
use sazba::{CharStyle, Document, Font, Image, Instance, Language, Layer, PointType, shape};

/// An image filled with one RGBA color.
pub fn solid(left: i32, top: i32, width: u32, height: u32, rgba: [u8; 4]) -> Image {
    Image {
        left,
        top,
        width,
        height,
        pixels: rgba.repeat((width * height) as usize),
    }
}

/// Channel `c` of an image's pixels.
pub fn plane(image: &Image, c: usize) -> Vec<u8> {
    image.pixels.iter().skip(c).step_by(4).copied().collect()
}

pub(crate) fn instance(name: &str) -> Instance {
    let path = format!("{}/tests/fonts/{name}", env!("CARGO_MANIFEST_DIR"));
    Font::from_file(path, 0).unwrap().default_instance()
}

pub(crate) fn noto() -> Instance {
    instance("NotoSans-Regular.ttf")
}

/// What the tests check of one type layer, written and read back.
pub(crate) struct Written {
    /// The text box and the ink box, left, top, right, bottom, in text space.
    pub(crate) bounds: [f64; 4],
    pub(crate) ink: [f64; 4],
    pub(crate) engine: Engine,
    /// The layer's text object in `Txt2`: its text and runs.
    pub(crate) model: Engine,
    /// The layer's box on the canvas and its pixels (RGBA).
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) width: usize,
    pub(crate) pixels: Vec<[u8; 4]>,
}

pub(crate) fn written(t: PointType) -> Written {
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
        model: txt2(psd.txt2.as_deref().unwrap()).at("1/1/0/0").clone(),
        left,
        top,
        width: (right - left) as usize,
        pixels,
    }
}

/// `text` in `style`, from (20, 100).
pub(crate) fn one(text: &str, style: CharStyle) -> Written {
    written(PointType::new(text, style, (20.0, 100.0)))
}

/// The style runs: each one's length and style sheet.
pub(crate) fn runs(w: &Written) -> Vec<(i64, Engine)> {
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

/// The values of `key` in each run of a run array: EngineData's (`RunArray` of `ParagraphRun` or
/// `StyleRun`, `key` under the run) or `Txt2`'s (`/0` of a run list, `key` under each run's
/// properties).
pub(crate) fn each<'a>(runs: &'a Engine, key: &str) -> Vec<&'a Engine> {
    let Engine::Array(items) = runs else {
        panic!("not an array: {runs:?}");
    };
    items.iter().map(|r| r.at(key)).collect()
}

/// The lengths of a run array: EngineData's `RunLengthArray`, or a `Txt2` run list's `/0`.
pub(crate) fn lengths(v: &Engine) -> Vec<i64> {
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

pub(crate) fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-3
}

/// The width of `text` at `size` in Noto Sans, in pixels, kerned.
pub(crate) fn advance(text: &str, size: f64) -> f64 {
    let glyphs = shape(&noto(), text, &[] as &[(&str, u32)], Language::EnglishUsa).unwrap();
    glyphs.iter().map(|g| f64::from(g.advance)).sum::<f64>() * size
}
