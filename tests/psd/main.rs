//! PSD files: written, then read back by a small reader of the format, here. One test program,
//! a module per kind of layer.

// A failing test panics, as tests should.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod effects;
mod features;
mod groups;
mod kerning;
mod paragraphs;
mod raster;
mod reader;
mod returns;
mod save;
mod styles;
mod synthetic;
mod text;
mod txt2;

use reader::{Engine, Value, engine_data, read, txt2, tysh};
use sazba::{Canvas, CharacterStyle, Document, Font, Image, Instance, Layer, Text};

/// An image filled with one RGBA color.
pub fn solid(width: u32, height: u32, rgba: [u8; 4]) -> Image {
    Image::new(width, height, rgba.repeat((width * height) as usize)).unwrap()
}

/// The PSD file of `doc`, minified or not: saved to a temporary file, then read.
pub(crate) fn saved(doc: &Document, minify: bool) -> sazba::Result<Vec<u8>> {
    static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("sazba-test-{}-{n}.psd", std::process::id()));
    let result = if minify {
        doc.save_minified(&path)
    } else {
        doc.save(&path)
    };
    let bytes = result.map(|()| std::fs::read(&path).unwrap());
    let _ = std::fs::remove_file(&path);
    bytes
}

/// The pixels of a written layer, rebuilt from its record, and its left and top edges.
pub(crate) fn layer_image(record: &reader::Record) -> (Image, i32, i32) {
    let [top, left, bottom, right] = record.bounds;
    let plane = |id: i16| {
        record
            .channels
            .iter()
            .find(|c| c.0 == id)
            .and_then(|c| c.1.clone())
            .unwrap()
    };
    let [a, r, g, b] = [plane(-1), plane(0), plane(1), plane(2)];
    let pixels = (0..a.len())
        .flat_map(|i| [r[i], g[i], b[i], a[i]])
        .collect();
    let (width, height) = ((right - left) as u32, (bottom - top) as u32);
    (Image::new(width, height, pixels).unwrap(), left, top)
}

/// Channel `c` of an image's pixels.
pub fn plane(image: &Image, c: usize) -> Vec<u8> {
    image.pixels().iter().skip(c).step_by(4).copied().collect()
}

pub(crate) fn instance(name: &str) -> Instance {
    let path = format!("{}/tests/fonts/{name}", env!("CARGO_MANIFEST_DIR"));
    Instance::from(&Font::from_file(path).unwrap())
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

/// `t` from (20, 100), written and read back.
pub(crate) fn written(t: Text) -> Written {
    written_at(t, (20.0, 100.0))
}

/// `t` from `origin`, written and read back.
pub(crate) fn written_at(t: Text, origin: (f32, f32)) -> Written {
    let mut doc = Document::new(Canvas::new(600, 200)).unwrap();
    doc.add(Layer::text(t, (origin.0, origin.1))).unwrap();
    let psd = read(&saved(&doc, false).unwrap());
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
pub(crate) fn one(text: &str, style: CharacterStyle) -> Written {
    written(Text::new(text, style))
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
    shaped_width(text, &[]) * size
}

/// The width of `text` in Noto Sans, in em: its advances as HarfRust shapes it, with `features`
/// on (1) or off (0). An independent measure of what layout should give.
pub(crate) fn shaped_width(text: &str, features: &[(&[u8; 4], u32)]) -> f64 {
    let path = format!(
        "{}/tests/fonts/NotoSans-Regular.ttf",
        env!("CARGO_MANIFEST_DIR")
    );
    let data: std::sync::Arc<dyn AsRef<[u8]> + Send + Sync> =
        std::sync::Arc::new(std::fs::read(path).unwrap());
    let font = harfrust::Font::new(harfrust::font::Blob::Shared(data), 0).unwrap();
    let mut buffer = harfrust::Buffer::new();
    buffer.push_str(text);
    buffer.guess_segment_properties();
    let features: Vec<harfrust::Feature> = features
        .iter()
        .map(|(tag, value)| harfrust::Feature::new(harfrust::Tag::new(tag), *value, ..))
        .collect();
    let options = harfrust::ShapeOptions::new().features(&features);
    harfrust::shape(&harfrust::ShaperFont::new(&font), &mut buffer, options).unwrap();
    let units: i32 = buffer.glyph_positions().iter().map(|p| p.x_advance).sum();
    // Noto Sans has 1000 units per em.
    f64::from(units) / 1000.0
}
