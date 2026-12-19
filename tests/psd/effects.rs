//! Layer effects: drawn in the merged image from the layer's alpha, and written for Photoshop in
//! the layer's `lfx2` block.

use super::reader::{Descriptor, Value, lfx2, read};
use super::{noto, saved, solid};
use sazba::{
    BlendMode, Canvas, CharacterStyle, Contour, ContourPoint, Document, DropShadow, Effect,
    GlobalLight, GlowTechnique, Layer, OuterGlow, Stroke, StrokePosition, Text,
};

/// A white canvas, 100 × 100, and on it a black square, 20 pixels a side at (40, 40), with
/// `effects`.
fn square(effects: Vec<Effect>) -> Document {
    square_on(Document::new(Canvas::new(100, 100)).unwrap(), effects)
}

/// [`square`] on `doc`, a 100 × 100 document without layers.
fn square_on(mut doc: Document, effects: Vec<Effect>) -> Document {
    doc.add(Layer {
        name: Some("White".into()),
        ..Layer::image(solid(100, 100, [255, 255, 255, 255]), (0.0, 0.0))
    })
    .unwrap();
    doc.add(Layer {
        name: Some("Square".into()),
        effects,
        ..Layer::image(solid(20, 20, [0, 0, 0, 255]), (40.0, 40.0))
    })
    .unwrap();
    doc
}

/// The red channel of the merged image at (`x`, `y`).
fn red(doc: &Document, x: usize, y: usize) -> u8 {
    doc.composite().unwrap().pixels()[(y * 100 + x) * 4]
}

/// The pixel of the merged image at (`x`, `y`).
fn pixel(doc: &Document, x: usize, y: usize) -> [u8; 4] {
    let p = doc.composite().unwrap().into_pixels();
    let i = (y * 100 + x) * 4;
    [p[i], p[i + 1], p[i + 2], p[i + 3]]
}

/// A black Multiply drop shadow at 75 % with no blur, `distance` pixels away, lit from `angle`.
fn hard_shadow(angle: f32, distance: f32) -> DropShadow {
    DropShadow {
        opacity: 0.75,
        angle,
        use_global_light: false,
        distance,
        size: 0.0,
        ..DropShadow::default()
    }
}

fn number(d: &Descriptor, key: &str) -> f64 {
    match d.get(key) {
        Some(Value::UnitFloat(_, v) | Value::Double(v)) => *v,
        v => panic!("{key}: {v:?}"),
    }
}

fn child<'a>(d: &'a Descriptor, key: &str) -> &'a Descriptor {
    match d.get(key) {
        Some(Value::Descriptor(d)) => d,
        v => panic!("{key}: {v:?}"),
    }
}

#[test]
fn a_drop_shadow_falls_away_from_the_light() {
    // Lit from above, the shadow falls 10 pixels down: black, Multiply at 75 % over white.
    let doc = square(vec![Effect::DropShadow(hard_shadow(90.0, 10.0))]);
    assert_eq!(red(&doc, 50, 65), 64);
    assert_eq!(red(&doc, 50, 35), 255);
    // The square itself covers the shadow beneath it.
    assert_eq!(red(&doc, 50, 55), 0);
    // A blurred shadow fades out past the shape's moved edge.
    let soft = square(vec![Effect::DropShadow(DropShadow {
        size: 8.0,
        ..hard_shadow(90.0, 10.0)
    })]);
    let fading = [66, 70, 74].map(|y| red(&soft, 50, y));
    assert!(fading[0] < fading[1] && fading[1] < fading[2], "{fading:?}");
    assert_eq!(red(&soft, 50, 80), 255);
}

#[test]
fn a_drop_shadow_keeps_its_shape_however_far_it_falls() {
    // A black square 20 pixels a side at (10, 40) on a white 1000 × 100 canvas, its shadow
    // blurred by 20 pixels and lit from the left.
    let merged = |distance: Option<f32>| {
        let mut doc = Document::new(Canvas::new(1000, 100)).unwrap();
        doc.add(Layer::image(solid(1000, 100, [255; 4]), (0.0, 0.0)))
            .unwrap();
        let shadow = distance.map(|d| {
            Effect::DropShadow(DropShadow {
                size: 20.0,
                ..hard_shadow(180.0, d)
            })
        });
        doc.add(Layer {
            effects: shadow.into_iter().collect(),
            ..Layer::image(solid(20, 20, [0, 0, 0, 255]), (10.0, 40.0))
        })
        .unwrap();
        doc.composite().unwrap().into_pixels()
    };
    // Its row through the square's middle, from 20 pixels before its left edge.
    let row = |p: &[u8], from: usize| -> Vec<u8> {
        (from..from + 60).map(|x| p[(50 * 1000 + x) * 4]).collect()
    };
    let (near, far) = (merged(Some(100.0)), merged(Some(800.0)));
    assert_eq!(row(&far, 10 + 800 - 20), row(&near, 10 + 100 - 20));
    // Thrown 30,000 pixels off the canvas, it leaves the canvas as it was without it.
    assert!(merged(Some(30_000.0)) == merged(None));
}

#[test]
fn shadows_using_the_global_light_take_its_angle() {
    // Lit from 0° (the right), the shadow falls to the left.
    let light = |altitude: f32| {
        Document::new(Canvas {
            global_light: GlobalLight {
                angle: 0.0,
                altitude,
            },
            ..Canvas::new(100, 100)
        })
    };
    let shadow = vec![Effect::DropShadow(DropShadow {
        use_global_light: true,
        ..hard_shadow(90.0, 10.0)
    })];
    let doc = square_on(light(30.0).unwrap(), shadow);
    assert_eq!(red(&doc, 35, 50), 64);
    assert_eq!(red(&doc, 50, 65), 255);
    assert!(light(91.0).is_err());
}

#[test]
fn a_stroke_lines_the_edge_where_it_is_placed() {
    let stroke = |position| {
        Effect::Stroke(Stroke {
            color: [255, 0, 0],
            size: 4.0,
            position,
            ..Stroke::default()
        })
    };
    // Outside: red 2 pixels out, the white canvas 6 pixels out, the square inside.
    let outside = square(vec![stroke(StrokePosition::Outside)]);
    assert_eq!(pixel(&outside, 37, 50), [255, 0, 0, 255]);
    assert_eq!(pixel(&outside, 33, 50), [255, 255, 255, 255]);
    assert_eq!(pixel(&outside, 42, 50), [0, 0, 0, 255]);
    // Inside: red 2 pixels in, the square 6 pixels in, white outside.
    let inside = square(vec![stroke(StrokePosition::Inside)]);
    assert_eq!(pixel(&inside, 41, 50), [255, 0, 0, 255]);
    assert_eq!(pixel(&inside, 46, 50), [0, 0, 0, 255]);
    assert_eq!(pixel(&inside, 38, 50), [255, 255, 255, 255]);
    // Center: half of it each side.
    let center = square(vec![stroke(StrokePosition::Center)]);
    assert_eq!(pixel(&center, 39, 50), [255, 0, 0, 255]);
    assert_eq!(pixel(&center, 40, 50), [255, 0, 0, 255]);
    assert_eq!(pixel(&center, 43, 50), [0, 0, 0, 255]);
}

#[test]
fn of_two_strokes_the_first_listed_is_on_top() {
    let stroke = |color, size| {
        Effect::Stroke(Stroke {
            color,
            size,
            position: StrokePosition::Outside,
            ..Stroke::default()
        })
    };
    let doc = square(vec![stroke([255, 0, 0], 2.0), stroke([0, 0, 255], 6.0)]);
    assert_eq!(pixel(&doc, 39, 50), [255, 0, 0, 255]);
    assert_eq!(pixel(&doc, 35, 50), [0, 0, 255, 255]);
}

#[test]
fn an_outer_glow_fades_out_from_the_shape() {
    // Red glowing Normal over white: fading to white with the distance.
    let glow = |technique| {
        Effect::OuterGlow(OuterGlow {
            blend: BlendMode::Normal,
            color: [255, 0, 0],
            opacity: 1.0,
            size: 10.0,
            technique,
            ..OuterGlow::default()
        })
    };
    for technique in [GlowTechnique::Softer, GlowTechnique::Precise] {
        let doc = square(vec![glow(technique)]);
        let green = |x| pixel(&doc, x, 50)[1];
        let (near, far) = (green(38), green(33));
        assert!(near < far && far < 255, "{technique:?}: {near} {far}");
        assert_eq!(pixel(&doc, 25, 50), [255, 255, 255, 255]);
    }
}

#[test]
fn layer_opacity_fades_the_effects_with_the_layer() {
    let mut doc = Document::new(Canvas::new(100, 100)).unwrap();
    doc.add(Layer {
        name: Some("White".into()),
        ..Layer::image(solid(100, 100, [255; 4]), (0.0, 0.0))
    })
    .unwrap();
    doc.add(Layer {
        opacity: 0.5,
        effects: vec![Effect::DropShadow(hard_shadow(90.0, 10.0))],
        ..Layer::image(solid(20, 20, [0, 0, 0, 255]), (40.0, 40.0))
    })
    .unwrap();
    // Halfway between the shadow's 63.75 and white.
    assert_eq!(red(&doc, 50, 65), 159);
    assert_eq!(red(&doc, 50, 50), 128);
}

#[test]
fn a_knocked_out_shadow_stays_out_of_the_strokes_blending() {
    // A white Overlay stroke, 4 pixels outside the square, over a shadow 10 pixels below it.
    let stroked = |knocks_out: bool| {
        square(vec![
            Effect::Stroke(Stroke {
                size: 4.0,
                color: [255, 255, 255],
                blend: BlendMode::Overlay,
                position: StrokePosition::Outside,
                ..Stroke::default()
            }),
            Effect::DropShadow(DropShadow {
                knocks_out,
                ..hard_shadow(90.0, 10.0)
            }),
        ])
    };
    // Knocked out, the stroke lightens the white backdrop: white.
    assert_eq!(red(&stroked(true), 50, 62), 255);
    // Otherwise it lightens the shadow, 63.75, to twice that.
    assert_eq!(red(&stroked(false), 50, 62), 128);
    // Past the stroke, the shadow is there either way.
    assert_eq!(red(&stroked(true), 50, 66), 64);
}

#[test]
fn a_disabled_effect_is_written_but_not_drawn() {
    let doc = square(vec![Effect::DropShadow(DropShadow {
        enabled: false,
        ..hard_shadow(90.0, 10.0)
    })]);
    assert_eq!(red(&doc, 50, 65), 255);
    let psd = read(&saved(&doc, false).unwrap());
    let fx = lfx2(psd.layers[1].block("lfx2").unwrap());
    assert_eq!(child(&fx, "DrSh").get("enab"), Some(&Value::Boolean(false)));
}

#[test]
fn the_layers_own_pixels_are_written_without_its_effects() {
    let doc = square(vec![Effect::Stroke(Stroke::default())]);
    let psd = read(&saved(&doc, false).unwrap());
    assert_eq!(psd.layers[1].bounds, [40, 40, 60, 60]);
    assert!(psd.layers[0].block("lfx2").is_none());
}

#[test]
fn effects_are_written_as_the_layer_style_dialog_sets_them() {
    let contour = Contour::Custom {
        name: "Ring".into(),
        points: vec![
            ContourPoint {
                input: 0.0,
                output: 0.0,
                corner: false,
            },
            ContourPoint {
                input: 0.5,
                output: 1.0,
                corner: true,
            },
            ContourPoint {
                input: 1.0,
                output: 0.0,
                corner: false,
            },
        ],
    };
    let doc = square(vec![
        Effect::DropShadow(DropShadow {
            angle: 200.0,
            use_global_light: false,
            spread: 0.25,
            contour,
            ..DropShadow::default()
        }),
        Effect::OuterGlow(OuterGlow::default()),
        Effect::Stroke(Stroke::default()),
        Effect::Stroke(Stroke {
            position: StrokePosition::Center,
            ..Stroke::default()
        }),
    ]);
    let psd = read(&saved(&doc, false).unwrap());
    let fx = lfx2(psd.layers[1].block("lfx2").unwrap());
    assert_eq!(fx.get("masterFXSwitch"), Some(&Value::Boolean(true)));

    let shadow = child(&fx, "DrSh");
    assert_eq!(
        shadow.get("Md  "),
        Some(&Value::Enumerated("BlnM".into(), "multiply".into()))
    );
    assert_eq!(number(shadow, "Opct"), 35.0);
    // Photoshop's angles are -180° to 180°.
    assert_eq!(number(shadow, "lagl"), -160.0);
    assert_eq!(number(shadow, "Ckmt"), 25.0);
    assert_eq!(number(child(shadow, "Clr "), "Rd  "), 0.0);
    let curve = child(shadow, "TrnS");
    assert_eq!(curve.get("Nm  "), Some(&Value::Text("Ring\0".into())));
    let Some(Value::List(points)) = curve.get("Crv ") else {
        panic!("no curve");
    };
    let point = |i: usize| match &points[i] {
        Value::Descriptor(d) => d.clone(),
        v => panic!("{v:?}"),
    };
    assert_eq!(
        (number(&point(1), "Hrzn"), number(&point(1), "Vrtc")),
        (128.0, 255.0)
    );
    assert_eq!(point(1).get("Cnty"), Some(&Value::Boolean(false)));
    assert_eq!(point(0).get("Cnty"), None);

    let glow = child(&fx, "OrGl");
    assert_eq!(
        glow.get("Md  "),
        Some(&Value::Enumerated("BlnM".into(), "screen".into()))
    );
    assert_eq!(number(glow, "Inpr"), 50.0);
    assert_eq!(number(child(glow, "Clr "), "Bl  "), 255.0);

    // Two strokes: a list, in order.
    let Some(Value::List(strokes)) = fx.get("frameFXMulti") else {
        panic!("no strokes");
    };
    let styles: Vec<&Value> = strokes
        .iter()
        .map(|s| match s {
            Value::Descriptor(d) => d.get("Styl").unwrap(),
            v => panic!("{v:?}"),
        })
        .collect();
    assert_eq!(
        styles,
        [
            &Value::Enumerated("FStl".into(), "InsF".into()),
            &Value::Enumerated("FStl".into(), "CtrF".into())
        ]
    );
    assert!(fx.get("FrFX").is_none());
}

#[test]
fn effects_work_on_type() {
    let mut doc = Document::new(Canvas::new(400, 120)).unwrap();
    doc.add(Layer {
        name: Some("White".into()),
        ..Layer::image(solid(400, 120, [255; 4]), (0.0, 0.0))
    })
    .unwrap();
    let plain = doc.composite().unwrap();
    let text = Text::new("Ham", CharacterStyle::new(noto(), 60.0));
    doc.add(Layer {
        effects: vec![Effect::Stroke(Stroke {
            color: [255, 0, 0],
            size: 3.0,
            position: StrokePosition::Outside,
            ..Stroke::default()
        })],
        ..Layer::text(text, (20.0, 80.0))
    })
    .unwrap();
    let stroked = doc.composite().unwrap();
    let reds = stroked
        .pixels()
        .chunks(4)
        .zip(plain.pixels().chunks(4))
        .filter(|(s, p)| s != p && s[0] == 255 && s[1] == 0)
        .count();
    assert!(reds > 100, "{reds}");
}

#[test]
fn effects_outside_photoshops_ranges_are_refused() {
    let refused = |effects: Vec<Effect>| {
        let mut doc = Document::new(Canvas::new(100, 100)).unwrap();
        doc.add(Layer {
            effects,
            ..Layer::image(solid(20, 20, [0, 0, 0, 255]), (40.0, 40.0))
        })
        .is_err()
    };
    let shadow = |s: DropShadow| Effect::DropShadow(s);
    assert!(refused(vec![shadow(DropShadow {
        size: 251.0,
        ..DropShadow::default()
    })]));
    assert!(refused(vec![shadow(DropShadow {
        opacity: 1.5,
        ..DropShadow::default()
    })]));
    assert!(refused(vec![shadow(DropShadow {
        distance: 30_001.0,
        ..DropShadow::default()
    })]));
    assert!(refused(vec![shadow(DropShadow {
        angle: f32::NAN,
        ..DropShadow::default()
    })]));
    assert!(refused(vec![Effect::OuterGlow(OuterGlow {
        range: 0.0,
        ..OuterGlow::default()
    })]));
    assert!(refused(vec![Effect::Stroke(Stroke {
        size: 0.0,
        ..Stroke::default()
    })]));
    // One outer glow, ten strokes at most.
    assert!(refused(vec![Effect::OuterGlow(OuterGlow::default()); 2]));
    assert!(refused(vec![Effect::Stroke(Stroke::default()); 11]));
    // Contours: 2 to 16 points, at least 1/255 apart.
    let contour = |inputs: &[f32]| {
        shadow(DropShadow {
            contour: Contour::Custom {
                name: "C".into(),
                points: inputs
                    .iter()
                    .map(|&input| ContourPoint {
                        input,
                        output: input,
                        corner: false,
                    })
                    .collect(),
            },
            ..DropShadow::default()
        })
    };
    assert!(refused(vec![contour(&[0.5])]));
    assert!(refused(vec![contour(&[0.0, 0.5, 0.501, 1.0])]));
    let seventeen: Vec<f32> = (0..17).map(|i| i as f32 / 16.0).collect();
    assert!(refused(vec![contour(&seventeen)]));
    assert!(refused(vec![contour(&[0.0, 1.5])]));
    // Photoshop's limits themselves are fine.
    assert!(!refused(vec![
        shadow(DropShadow {
            size: 250.0,
            distance: 30_000.0,
            ..DropShadow::default()
        }),
        Effect::Stroke(Stroke {
            size: 250.0,
            ..Stroke::default()
        }),
        contour(&[0.0, 0.5, 1.0]),
    ]));
}

#[test]
fn a_layers_pixels_copied_into_an_empty_canvas_make_its_composite() {
    let style = CharacterStyle {
        color: [30, 90, 200],
        ..CharacterStyle::new(noto(), 36.0)
    };
    let shadow = Effect::DropShadow(DropShadow {
        distance: 6.0,
        size: 4.0,
        ..DropShadow::default()
    });
    let stroke = Effect::Stroke(Stroke {
        color: [255, 0, 0],
        size: 3.0,
        position: StrokePosition::Outside,
        ..Stroke::default()
    });
    let layers = [
        // Plain type, half faded.
        Layer {
            opacity: 0.5,
            ..Layer::text(Text::new("Hamburg", style.clone()), (10.5, 50.0))
        },
        // Turned, with effects, partly off the canvas.
        Layer {
            effects: vec![shadow, stroke],
            ..Layer::text(
                Text::new("Bremen Kiel", style.clone()).rotated(-20.0),
                (-20.0, 90.0),
            )
        },
        // Pixels.
        Layer {
            opacity: 0.8,
            ..Layer::image(solid(30, 20, [10, 200, 60, 128]), (150.0, 70.0))
        },
    ];
    for layer in layers {
        let mut doc = Document::new(Canvas::new(200, 120)).unwrap();
        doc.add(layer).unwrap();
        let composite = doc.composite().unwrap();
        let drawn = doc.layer_pixels(0).unwrap();
        assert!(drawn.left() >= 0 && drawn.top() >= 0 && drawn.width() > 0);
        let mut pasted = vec![0; 200 * 120 * 4];
        let (left, top, width) = (
            drawn.left() as usize,
            drawn.top() as usize,
            drawn.width() as usize,
        );
        for (y, row) in drawn.pixels().chunks_exact(width * 4).enumerate() {
            let at = ((top + y) * 200 + left) * 4;
            pasted[at..at + row.len()].copy_from_slice(row);
        }
        assert!(pasted == composite.pixels(), "layer at ({left}, {top})");
    }
    let doc = Document::new(Canvas::new(200, 120)).unwrap();
    assert!(doc.layer_pixels(0).is_err());
}
