//! Raster layers and the merged image.

use super::reader::read;
use super::{plane, solid};
use sazba::{Document, Font, Image, Language, Layer, render, shape};

#[test]
fn rendered_type_round_trips_as_a_raster_layer() {
    let path = format!(
        "{}/tests/fonts/NotoSans-Regular.ttf",
        env!("CARGO_MANIFEST_DIR")
    );
    let font = Font::from_file(path, 0).unwrap().default_instance();
    let glyphs = shape(
        &font,
        "Hamburg",
        &[] as &[(&str, u32)],
        Language::EnglishUsa,
    )
    .unwrap();
    let image = render(&font, &glyphs, 48.0, (20.0, 70.0))
        .unwrap()
        .filled([200, 30, 40]);
    let mut doc = Document::new(300, 100).unwrap();
    doc.add(Layer::new("Hamburg", image.clone())).unwrap();
    let psd = read(&doc.to_psd().unwrap());

    // Transparent around the type: four channels, the fourth the transparency.
    assert_eq!(
        (psd.width, psd.height, psd.channels, psd.layer_count),
        (300, 100, 4, -1)
    );
    let ids: Vec<u16> = psd.resources.iter().map(|r| r.0).collect();
    assert_eq!(ids, [1005, 1037, 1049, 1057]);
    // 72 pixels per inch, in 16.16 fixed point.
    assert_eq!(psd.resources[0].1[..4], (72u32 << 16).to_be_bytes());
    // The global light: 120° and 30° by default.
    assert_eq!(psd.resources[1].1, 120i32.to_be_bytes());
    assert_eq!(psd.resources[2].1, 30i32.to_be_bytes());

    let layer = &psd.layers[0];
    let (l, t) = (image.left, image.top);
    let (w, h) = (image.width as i32, image.height as i32);
    assert_eq!(layer.bounds, [t, l, t + h, l + w]);
    assert_eq!((layer.opacity, layer.flags), (255, 0));
    assert_eq!(
        (layer.ascii_name.as_str(), layer.name.as_str()),
        ("Hamburg", "Hamburg")
    );
    for ((id, pixels), c) in layer.channels.iter().zip([3, 0, 1, 2]) {
        assert_eq!(pixels.as_ref(), Some(&plane(&image, c)), "channel {id}");
    }
    assert_eq!(
        layer.channels.iter().map(|c| c.0).collect::<Vec<_>>(),
        [-1, 0, 1, 2]
    );

    // The merged image: the type's color against white, and its transparency.
    let merged = doc.composite().unwrap();
    assert_eq!(psd.merged[3], plane(&merged, 3));
    let inked = merged.pixels.chunks(4).position(|p| p[3] == 255).unwrap();
    let blank = merged.pixels.chunks(4).position(|p| p[3] == 0).unwrap();
    let rgb = |i: usize| [psd.merged[0][i], psd.merged[1][i], psd.merged[2][i]];
    assert_eq!((rgb(inked), rgb(blank)), ([200, 30, 40], [255, 255, 255]));
}

#[test]
fn layers_are_composited_bottom_to_top() {
    let mut doc = Document::new(4, 2).unwrap();
    doc.add(Layer::new("blue", solid(0, 0, 4, 2, [0, 0, 255, 255])))
        .unwrap();
    let red = Layer {
        opacity: 0.5,
        ..Layer::new("red", solid(2, 0, 2, 2, [255, 0, 0, 255]))
    };
    doc.add(red).unwrap();
    // A hidden layer is kept, but not merged.
    let green = Layer {
        visible: false,
        ..Layer::new("green", solid(0, 0, 4, 2, [0, 255, 0, 255]))
    };
    doc.add(green).unwrap();
    let psd = read(&doc.to_psd().unwrap());
    // Opaque all over: three channels, a positive count.
    assert_eq!((psd.channels, psd.layer_count), (3, 3));
    assert_eq!(psd.layers[1].opacity, 128);
    assert_eq!(psd.layers[2].flags, 0x02);
    assert_eq!(psd.merged[0], [0, 0, 128, 128, 0, 0, 128, 128]);
    assert_eq!(psd.merged[2], [255, 255, 128, 128, 255, 255, 128, 128]);
}

#[test]
fn a_layer_past_the_canvas_is_kept_whole() {
    let mut doc = Document::new(2, 2).unwrap();
    doc.add(Layer::new("big", solid(-1, -1, 4, 4, [9, 9, 9, 255])))
        .unwrap();
    let psd = read(&doc.to_psd().unwrap());
    assert_eq!(psd.layers[0].bounds, [-1, -1, 3, 3]);
    assert_eq!(psd.layers[0].channels[1].1.as_ref().map(Vec::len), Some(16));
    assert_eq!((psd.channels, &psd.merged[0]), (3, &vec![9; 4]));
}

#[test]
fn names_are_kept_whole_in_unicode() {
    let mut doc = Document::new(2, 2).unwrap();
    doc.add(Layer::new("Título 日本", Image::default()))
        .unwrap();
    let psd = read(&doc.to_psd().unwrap());
    let layer = &psd.layers[0];
    assert_eq!(
        (layer.ascii_name.as_str(), layer.name.as_str()),
        ("T?tulo ??", "Título 日本")
    );
    // An empty image: a record without pixels.
    assert_eq!(layer.bounds, [0; 4]);
    assert!(layer.channels.iter().all(|c| c.1.is_none()));
}

#[test]
fn an_empty_document_is_white() {
    let psd = read(&Document::new(3, 1).unwrap().to_psd().unwrap());
    assert_eq!((psd.channels, psd.layer_count, psd.layers.len()), (3, 0, 0));
    assert!(psd.merged.iter().all(|c| c == &[255; 3]));
}

#[test]
fn bad_canvases_and_layers_are_refused() {
    for (w, h) in [(0, 10), (10, 0), (30_001, 10), (20_000, 20_000)] {
        assert!(Document::new(w, h).is_err(), "{w} × {h}");
    }
    let mut doc = Document::new(10, 10).unwrap();
    let image = solid(0, 0, 2, 2, [0; 4]);
    let bad = [
        Layer::new(
            "short",
            Image {
                pixels: vec![0; 15],
                ..image.clone()
            },
        ),
        Layer::new("wide", solid(0, 0, 30_001, 1, [0; 4])),
        Layer::new("far", solid(i32::MAX, 0, 2, 2, [0; 4])),
        Layer {
            opacity: 1.5,
            ..Layer::new("opaque", image.clone())
        },
        Layer {
            opacity: f32::NAN,
            ..Layer::new("nan", image.clone())
        },
        Layer::new("n".repeat(256), image.clone()),
    ];
    for layer in bad {
        let name = layer.name.chars().take(10).collect::<String>();
        assert!(doc.add(layer).is_err(), "{name}");
    }
    assert!(doc.layers().is_empty());
}
