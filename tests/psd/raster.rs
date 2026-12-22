//! Raster layers and the merged image.

use super::reader::read;
use super::{layer_image, noto, saved};
use super::{plane, solid};
use sazba::{Canvas, CharacterStyle, Document, Image, Layer, Lock, Text};

#[test]
fn rendered_type_round_trips_as_a_raster_layer() {
    // Type's pixels, drawn as a type layer, then added as a raster layer.
    let style = CharacterStyle {
        color: [200, 30, 40],
        ..CharacterStyle::new(noto(), 48.0)
    };
    let mut typed = Document::new(Canvas::new(300, 100)).unwrap();
    typed
        .add(Layer::text(Text::new("Hamburg", style), (20.0, 70.0)))
        .unwrap();
    let (image, l, t) = layer_image(&read(&saved(&typed, false).unwrap()).layers[0]);
    let mut doc = Document::new(Canvas::new(300, 100)).unwrap();
    let position = (l as f32, t as f32);
    doc.add(Layer {
        name: Some("Hamburg".into()),
        ..Layer::image(image.clone(), position)
    })
    .unwrap();
    let psd = read(&saved(&doc, false).unwrap());

    // The merged image on white: three channels, whatever the transparency.
    assert_eq!(
        (psd.width, psd.height, psd.channels, psd.layer_count),
        (300, 100, 3, 1)
    );
    let ids: Vec<u16> = psd.resources.iter().map(|r| r.0).collect();
    assert_eq!(ids, [1005, 1037, 1049, 1057]);
    // 72 pixels per inch, in 16.16 fixed point.
    assert_eq!(psd.resources[0].1[..4], (72u32 << 16).to_be_bytes());
    // The global light: 120° and 30° by default.
    assert_eq!(psd.resources[1].1, 120i32.to_be_bytes());
    assert_eq!(psd.resources[2].1, 30i32.to_be_bytes());

    let layer = &psd.layers[0];
    let (w, h) = (image.width() as i32, image.height() as i32);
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

    // The merged image: the type's color on white.
    let merged = doc.composite().unwrap();
    let inked = merged.pixels().chunks(4).position(|p| p[3] == 255).unwrap();
    let blank = merged.pixels().chunks(4).position(|p| p[3] == 0).unwrap();
    let rgb = |i: usize| [psd.merged[0][i], psd.merged[1][i], psd.merged[2][i]];
    assert_eq!((rgb(inked), rgb(blank)), ([200, 30, 40], [255, 255, 255]));
}

#[test]
fn layers_are_composited_bottom_to_top() {
    let mut doc = Document::new(Canvas::new(4, 2)).unwrap();
    doc.add(Layer {
        name: Some("blue".into()),
        ..Layer::image(solid(4, 2, [0, 0, 255, 255]), (0.0, 0.0))
    })
    .unwrap();
    doc.add(Layer {
        opacity: 0.5,
        ..Layer::image(solid(2, 2, [255, 0, 0, 255]), (2.0, 0.0))
    })
    .unwrap();
    // A hidden layer is kept, but not merged.
    doc.add(Layer {
        visible: false,
        ..Layer::image(solid(4, 2, [0, 255, 0, 255]), (0.0, 0.0))
    })
    .unwrap();
    let psd = read(&saved(&doc, false).unwrap());
    // Opaque all over: three channels, a positive count.
    assert_eq!((psd.channels, psd.layer_count), (3, 3));
    assert_eq!(psd.layers[1].opacity, 128);
    assert_eq!(psd.layers[2].flags, 0x02);
    assert_eq!(psd.merged[0], [0, 0, 128, 128, 0, 0, 128, 128]);
    assert_eq!(psd.merged[2], [255, 255, 128, 128, 255, 255, 128, 128]);
}

#[test]
fn locks_are_kept_as_protection_flags() {
    let mut doc = Document::new(Canvas::new(2, 2)).unwrap();
    let locks = [
        Lock::default(),
        Lock {
            transparent_pixels: true,
            position: true,
            ..Lock::default()
        },
        Lock {
            transparent_pixels: true,
            image_pixels: true,
            artboards: true,
            ..Lock::default()
        },
        Lock {
            position: true,
            all: true,
            ..Lock::default()
        },
    ];
    for lock in locks {
        doc.add(Layer {
            lock,
            ..Layer::image(solid(2, 2, [9, 9, 9, 255]), (0.0, 0.0))
        })
        .unwrap();
    }
    let psd = read(&saved(&doc, false).unwrap());
    let flags: Vec<Option<&[u8]>> = psd.layers.iter().map(|l| l.block("lspf")).collect();
    let expected: [Option<&[u8]>; 4] = [
        None,
        Some(&[0, 0, 0, 0x05]),
        Some(&[0, 0, 0, 0x0a]),
        Some(&[0x80, 0, 0, 0x04]),
    ];
    assert_eq!(flags, expected);
}

#[test]
fn type_locks_its_pixels_only_rasterized() {
    let mut doc = Document::new(Canvas::new(200, 100)).unwrap();
    let layer = Layer {
        lock: Lock {
            transparent_pixels: true,
            ..Lock::default()
        },
        ..Layer::text(
            Text::new("Locked", CharacterStyle::new(noto(), 24.0)),
            (10.0, 50.0),
        )
    };
    let err = doc.add(layer.clone()).unwrap_err().to_string();
    assert!(err.contains("transparent or image pixels"), "{err}");
    doc.add_rasterized(layer).unwrap();
    let psd = read(&saved(&doc, false).unwrap());
    assert_eq!(psd.layers[0].block("lspf"), Some(&[0, 0, 0, 0x01][..]));
}

#[test]
fn a_layer_past_the_canvas_is_kept_whole() {
    let mut doc = Document::new(Canvas::new(2, 2)).unwrap();
    doc.add(Layer {
        name: Some("big".into()),
        ..Layer::image(solid(4, 4, [9, 9, 9, 255]), (-1.0, -1.0))
    })
    .unwrap();
    let psd = read(&saved(&doc, false).unwrap());
    assert_eq!(psd.layers[0].bounds, [-1, -1, 3, 3]);
    assert_eq!(psd.layers[0].channels[1].1.as_ref().map(Vec::len), Some(16));
    assert_eq!((psd.channels, &psd.merged[0]), (3, &vec![9; 4]));
}

#[test]
fn names_are_kept_whole_in_unicode() {
    let mut doc = Document::new(Canvas::new(2, 2)).unwrap();
    doc.add(Layer {
        name: Some("Título 日本".into()),
        ..Layer::image(Image::default(), (0.0, 0.0))
    })
    .unwrap();
    let psd = read(&saved(&doc, false).unwrap());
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
fn names_hold_255_utf16_units_and_their_ascii_start_31_characters() {
    let long = "a".repeat(255);
    let mut doc = Document::new(Canvas::new(2, 2)).unwrap();
    let mut add = |name: &str| {
        doc.add(Layer {
            name: Some(name.into()),
            ..Layer::image(Image::default(), (0.0, 0.0))
        })
    };
    add(&long).unwrap();
    // 127 emoji and a letter: 255 units. One emoji more is 256.
    let emoji = format!("{}a", "😀".repeat(127));
    add(&emoji).unwrap();
    assert!(add(&"😀".repeat(128)).is_err());
    assert!(add(&format!("{long}a")).is_err());
    let psd = read(&saved(&doc, false).unwrap());
    assert_eq!(psd.layers[0].name, long);
    assert_eq!(psd.layers[0].ascii_name, "a".repeat(31));
    assert_eq!(psd.layers[1].name, emoji);
    assert_eq!(psd.layers[1].ascii_name, "?".repeat(31));
}

#[test]
fn a_document_without_layers_is_refused() {
    let doc = Document::new(Canvas::new(3, 1)).unwrap();
    assert!(saved(&doc, false).is_err());
    assert!(saved(&doc, true).is_err());
}

#[test]
fn unnamed_layers_are_named_by_their_number_or_their_text() {
    let mut doc = Document::new(Canvas::new(2, 2)).unwrap();
    for _ in 0..2 {
        doc.add(Layer::image(solid(1, 1, [0; 4]), (0.0, 0.0)))
            .unwrap();
    }
    doc.add(Layer {
        name: Some("Paper".into()),
        ..Layer::image(Image::default(), (0.0, 0.0))
    })
    .unwrap();
    doc.add(Layer::image(Image::default(), (0.0, 0.0))).unwrap();
    assert_eq!(doc.names(), ["Layer 1", "Layer 2", "Paper", "Layer 4"]);
}

#[test]
fn bad_canvases_and_layers_are_refused() {
    for (w, h) in [(0, 10), (10, 0), (30_001, 10), (20_000, 20_000)] {
        assert!(Document::new(Canvas::new(w, h)).is_err(), "{w} × {h}");
    }
    // A resolution a PSD can't store; its limits are fine.
    let at = |ppi: f32| {
        Document::new(Canvas {
            ppi,
            ..Canvas::new(10, 10)
        })
    };
    for ppi in [0.0, -72.0, 65536.0, f32::NAN, f32::INFINITY] {
        assert!(at(ppi).is_err(), "{ppi}");
    }
    for ppi in [1.0 / 65536.0, 65535.5] {
        assert!(at(ppi).is_ok(), "{ppi}");
    }
    assert!(Image::new(2, 2, vec![0; 15]).is_err());
    let mut doc = Document::new(Canvas::new(10, 10)).unwrap();
    let image = solid(2, 2, [0; 4]);
    let at = (0.0, 0.0);
    let bad = [
        ("wide", Layer::image(solid(30_001, 1, [0; 4]), at)),
        (
            "far",
            Layer::image(solid(200, 1, [0; 4]), (2_147_483_520.0, 0.0)),
        ),
        ("beyond", Layer::image(image.clone(), (3e9, 0.0))),
        ("between", Layer::image(image.clone(), (0.5, 0.0))),
        ("nowhere", Layer::image(image.clone(), (f32::NAN, 0.0))),
        (
            "opaque",
            Layer {
                opacity: 1.5,
                ..Layer::image(image.clone(), at)
            },
        ),
        (
            "nan",
            Layer {
                opacity: f32::NAN,
                ..Layer::image(image.clone(), at)
            },
        ),
        (
            "long",
            Layer {
                name: Some("n".repeat(256)),
                ..Layer::image(image.clone(), at)
            },
        ),
    ];
    for (what, layer) in bad {
        assert!(doc.add(layer).is_err(), "{what}");
    }
    assert!(doc.names().is_empty());
}

#[test]
fn transparent_borders_are_not_stored() {
    // Two opaque pixels in a 5 × 4 image, at (1, 1) and (3, 2), placed partly off the canvas.
    let mut pixels = vec![0; 5 * 4 * 4];
    for (x, y) in [(1, 1), (3, 2)] {
        pixels[(y * 5 + x) * 4..][..4].copy_from_slice(&[200, 0, 0, 255]);
    }
    let mut doc = Document::new(Canvas::new(4, 4)).unwrap();
    let image = Image::new(5, 4, pixels).unwrap();
    doc.add(Layer::image(image, (-2.0, 0.0))).unwrap();
    doc.add(Layer::image(solid(2, 2, [9, 9, 9, 0]), (1.0, 1.0)))
        .unwrap();
    let psd = read(&saved(&doc, false).unwrap());
    // Their box, the pixel off the canvas included; nothing for a layer without a visible pixel.
    assert_eq!(psd.layers[0].bounds, [1, -1, 3, 2]);
    assert_eq!(psd.layers[1].bounds, [0; 4]);
    let (image, left, top) = layer_image(&psd.layers[0]);
    assert_eq!((left, top), (-1, 1));
    assert_eq!(plane(&image, 3), [255, 0, 0, 0, 0, 255]);
    // The composite is unchanged: the second pixel, at (1, 2).
    let alpha = plane(&doc.composite().unwrap(), 3);
    assert_eq!(alpha.iter().position(|&a| a > 0), Some(2 * 4 + 1));
}
