//! Layer groups: their records, their place in the stack and how they are composited.

use super::reader::{Value, read, tysh};
use super::{noto, saved, solid};
use sazba::{Canvas, CharacterStyle, Document, Group, GroupId, Layer, Lock, Text};

/// A 2 × 1 layer of `rgba`, in `group`.
fn dot(name: &str, rgba: [u8; 4], group: Option<GroupId>) -> Layer {
    Layer {
        name: Some(name.into()),
        group,
        ..Layer::image(solid(2, 1, rgba), (0.0, 0.0))
    }
}

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];

fn document() -> Document {
    Document::new(Canvas::new(2, 1)).unwrap()
}

#[test]
fn a_group_is_a_marker_its_layers_and_its_own_record() {
    let mut doc = document();
    doc.add(dot("below", BLUE, None)).unwrap();
    let outer = doc
        .add_group(Group {
            opacity: 0.5,
            lock: Lock {
                all: true,
                ..Lock::default()
            },
            ..Group::new("outer")
        })
        .unwrap();
    doc.add(dot("above", BLUE, None)).unwrap();
    doc.add(dot("first", RED, Some(outer))).unwrap();
    let inner = Group {
        open: false,
        visible: false,
        group: Some(outer),
        ..Group::default()
    };
    let inner = doc.add_group(inner).unwrap();
    doc.add(dot("last", RED, Some(outer))).unwrap();
    doc.add(dot("deep", RED, Some(inner))).unwrap();
    assert_eq!(doc.names(), ["below", "above", "first", "last", "deep"]);

    let psd = read(&saved(&doc, false).unwrap());
    let end = "</Layer group>";
    let found: Vec<_> = (psd.layers.iter())
        .map(|l| {
            let section = l.block("lsct").map(|d| d.to_vec());
            (l.name.as_str(), l.opacity, l.flags, section)
        })
        .collect();
    let own = |kind: u8| Some([&[0, 0, 0, kind], b"8BIMpass".as_slice()].concat());
    let marker = Some(vec![0, 0, 0, 3]);
    assert_eq!(
        found,
        [
            ("below", 255, 0, None),
            (end, 255, 0x18, marker.clone()),
            ("first", 255, 0, None),
            (end, 255, 0x18, marker),
            ("deep", 255, 0, None),
            ("Group 2", 255, 0x1A, own(2)),
            ("last", 255, 0, None),
            ("outer", 128, 0x18, own(1)),
            ("above", 255, 0, None),
        ]
    );
    let outer = &psd.layers[7];
    assert_eq!(outer.block("lspf"), Some([0x80, 0, 0, 0].as_slice()));
    assert_eq!(outer.bounds, [0; 4]);
    assert!(outer.channels.iter().all(|c| c.1.is_none()));
    // Each record has a number of its own.
    let ids = (psd.layers.iter()).map(|l| l.block("lyid").unwrap()[3]);
    assert_eq!(ids.collect::<Vec<_>>(), (1..=9).collect::<Vec<_>>());
}

#[test]
fn a_group_fades_and_hides_its_layers_together() {
    let build = |opacity: f32, visible: bool| {
        let mut doc = document();
        doc.add(dot("below", BLUE, None)).unwrap();
        let group = Group {
            opacity,
            visible,
            ..Group::new("group")
        };
        let group = doc.add_group(group).unwrap();
        // Outside of a group, green over red over blue at 50 % each lets the red through.
        doc.add(dot("red", RED, Some(group))).unwrap();
        doc.add(dot("green", GREEN, Some(group))).unwrap();
        doc
    };
    let first = |doc: &Document| doc.composite().unwrap().pixels()[..4].to_vec();
    assert_eq!(first(&build(1.0, true)), GREEN);
    assert_eq!(first(&build(0.5, true)), [0, 128, 128, 255]);
    assert_eq!(first(&build(0.0, true)), BLUE);
    assert_eq!(first(&build(1.0, false)), BLUE);
    // A layer's own pixels are faded by its group, hidden or not.
    let doc = build(0.5, false);
    assert_eq!(doc.layer_pixels(2).unwrap().pixels()[..4], [0, 255, 0, 128]);
    assert_eq!(doc.layer_pixels(0).unwrap().pixels()[..4], BLUE);
}

#[test]
fn type_in_a_group_below_later_type_keeps_its_own_text() {
    let mut doc = Document::new(Canvas::new(300, 100)).unwrap();
    let group = doc.add_group(Group::new("group")).unwrap();
    let text = |t: &str| Layer::text(Text::new(t, CharacterStyle::new(noto(), 30.0)), (9.0, 50.0));
    doc.add(text("above")).unwrap();
    doc.add(Layer {
        group: Some(group),
        ..text("inside")
    })
    .unwrap();
    let psd = read(&saved(&doc, false).unwrap());
    let names: Vec<&str> = psd.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["</Layer group>", "inside", "group", "above"]);
    // Each layer's text is found by its place among the document's, the order they were added in.
    for (layer, index) in [(1, 1), (3, 0)] {
        let tysh = tysh(psd.layers[layer].block("TySh").unwrap());
        assert_eq!(tysh.text.get("TextIndex"), Some(&Value::Integer(index)));
    }
}

#[test]
fn bad_groups_are_refused() {
    let refused = |doc: &mut Document, group: Group, why: &str| {
        let e = doc.add_group(group).unwrap_err().to_string();
        assert!(e.contains(why), "{e}");
    };
    let mut doc = document();
    let opacity = 1.5;
    refused(
        &mut doc,
        Group {
            opacity,
            ..Group::new("g")
        },
        "opacity",
    );
    refused(&mut doc, Group::new("é".repeat(256)), "255 UTF-16 units");
    let off = Lock::default();
    let locks = [
        Lock {
            transparent_pixels: true,
            ..off
        },
        Lock {
            image_pixels: true,
            ..off
        },
        Lock {
            position: true,
            ..off
        },
    ];
    for lock in locks {
        let group = Group {
            lock,
            ..Group::new("g")
        };
        refused(&mut doc, group, "can't lock");
    }
    // A group of another document.
    let group = Some(document().add_group(Group::new("other")).unwrap());
    refused(
        &mut doc,
        Group {
            group,
            ..Group::new("g")
        },
        "this document",
    );
    assert!(doc.add(dot("red", RED, group)).is_err());
    // An eleventh level.
    let mut group = None;
    for _ in 0..10 {
        group = Some(
            doc.add_group(Group {
                group,
                ..Group::default()
            })
            .unwrap(),
        );
    }
    refused(
        &mut doc,
        Group {
            group,
            ..Group::new("g")
        },
        "at most 10",
    );
    // Groups alone aren't a document.
    assert!(saved(&doc, false).is_err());
}
