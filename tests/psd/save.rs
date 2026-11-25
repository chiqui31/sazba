//! Rasterized layers, and minified files.

use super::reader::read;
use super::{noto, saved, solid};
use sazba::{Canvas, CharacterStyle, Document, Effect, Layer, Stroke, StrokePosition, Text};

/// A black canvas under white type at 80 % with `effects`, the type's layer second, kept or
/// rasterized.
fn white_on_black(effects: Vec<Effect>, rasterize: bool) -> Document {
    let mut doc = Document::new(Canvas::new(240, 80)).unwrap();
    doc.add(Layer::image(solid(240, 80, [0, 0, 0, 255]), (0.0, 0.0)))
        .unwrap();
    let style = CharacterStyle {
        color: [255, 255, 255],
        ..CharacterStyle::new(noto(), 40.0)
    };
    let layer = Layer {
        opacity: 0.8,
        effects,
        ..Layer::text(Text::new("Hamburg", style), (10.0, 55.0))
    };
    if rasterize {
        doc.add_rasterized(layer).unwrap();
    } else {
        doc.add(layer).unwrap();
    }
    doc
}

#[test]
fn rasterized_type_is_written_as_its_pixels_without_its_text() {
    let editable = read(&saved(&white_on_black(vec![], false), false).unwrap());
    let rasterized = read(&saved(&white_on_black(vec![], true), false).unwrap());

    let (typed, raster) = (&editable.layers[1], &rasterized.layers[1]);
    assert!(typed.block("TySh").is_some() && editable.txt2.is_some());
    assert!(raster.block("TySh").is_none() && rasterized.txt2.is_none());
    // The same pixels, box, name and opacity.
    assert_eq!(raster.channels, typed.channels);
    assert_eq!(
        (raster.bounds, raster.opacity, raster.name.as_str()),
        (typed.bounds, typed.opacity, "Hamburg")
    );

    // The merged image: the edges blend as a raster layer of the same pixels does, darker over
    // black than with the text gamma.
    let mut pixels = Document::new(Canvas::new(240, 80)).unwrap();
    pixels
        .add(Layer::image(solid(240, 80, [0, 0, 0, 255]), (0.0, 0.0)))
        .unwrap();
    let (image, left, top) = super::layer_image(typed);
    pixels
        .add(Layer {
            opacity: 0.8,
            ..Layer::image(image, (left as f32, top as f32))
        })
        .unwrap();
    let plain = pixels.composite().unwrap();
    let red: Vec<u8> = plain.pixels().iter().step_by(4).copied().collect();
    assert_eq!(rasterized.merged[0], red);
    let sum = |plane: &[u8]| plane.iter().map(|&v| u64::from(v)).sum::<u64>();
    assert!(sum(&rasterized.merged[0]) < sum(&editable.merged[0]));
}

#[test]
fn rasterized_effects_are_drawn_into_the_layer_with_its_opacity() {
    let effects = vec![
        Effect::Stroke(Stroke {
            color: [40, 120, 220],
            size: 2.0,
            position: StrokePosition::Outside,
            ..Stroke::default()
        }),
        // A disabled 20-pixel stroke: not drawn (the box below grows by 2 pixels), and dropped.
        Effect::Stroke(Stroke {
            enabled: false,
            size: 20.0,
            ..Stroke::default()
        }),
    ];
    let editable = read(&saved(&white_on_black(effects.clone(), false), false).unwrap());
    let rasterized = read(&saved(&white_on_black(effects, true), false).unwrap());

    let (typed, raster) = (&editable.layers[1], &rasterized.layers[1]);
    assert!(typed.block("lfx2").is_some());
    assert!(raster.block("lfx2").is_none() && raster.block("TySh").is_none());
    // The box grows by the stroke on every side, cropped to what isn't transparent.
    let [t, l, b, r] = typed.bounds;
    assert_eq!(raster.bounds, [t - 2, l - 2, b + 2, r + 2]);
    // The opacity is in the pixels: the layer is at 100 %, its most opaque pixels at 80 %.
    assert_eq!((typed.opacity, raster.opacity), (204, 255));
    let alpha = raster.channels[0].1.as_ref().unwrap();
    assert_eq!(alpha.iter().max(), Some(&204));
    // The stroke's blue, at 80 %, over the black.
    let blue = &rasterized.merged[2];
    assert!(blue.iter().any(|&v| v == (220.0f32 * 0.8).round() as u8));
}

#[test]
fn a_minified_file_holds_a_white_placeholder_marked_as_not_real() {
    // Type alone, transparent around it.
    let mut doc = Document::new(Canvas::new(240, 80)).unwrap();
    let style = CharacterStyle::new(noto(), 40.0);
    doc.add(Layer::text(Text::new("Hamburg", style), (10.0, 55.0)))
        .unwrap();
    let full = read(&saved(&doc, false).unwrap());
    let bytes = saved(&doc, true).unwrap();
    let mini = read(&bytes);

    // Resource 1057's fifth byte says whether the merged image is real.
    let version =
        |psd: &super::reader::Psd| psd.resources.iter().find(|r| r.0 == 1057).unwrap().1[4];
    assert_eq!((version(&full), version(&mini)), (1, 0));
    // Three white planes; the layers and their text unchanged.
    assert_eq!((full.channels, full.layer_count), (3, 1));
    assert_eq!((mini.channels, mini.layer_count), (3, 1));
    assert!(
        mini.merged
            .iter()
            .all(|p| p.len() == 240 * 80 && p.iter().all(|&v| v == 255))
    );
    for (a, b) in mini.layers.iter().zip(&full.layers) {
        assert_eq!((&a.channels, &a.blocks), (&b.channels, &b.blocks));
    }
    assert_eq!(mini.txt2, full.txt2);
    assert!(bytes.len() < saved(&doc, false).unwrap().len());

    // A rasterized layer, minified.
    let both = read(&saved(&white_on_black(vec![], true), true).unwrap());
    assert_eq!(version(&both), 0);
    assert!(both.layers[1].block("TySh").is_none() && both.txt2.is_none());
}
