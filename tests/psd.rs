//! PSD files: written, then read back by a small reader of the format, here.

// A failing test panics, as tests should.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sazba::{Document, Font, Image, Layer, render, shape};

/// Reads big-endian values from a file.
struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn bytes(&mut self, n: usize) -> &[u8] {
        self.at += n;
        &self.data[self.at - n..self.at]
    }
    fn u8(&mut self) -> u8 {
        self.bytes(1)[0]
    }
    fn u16(&mut self) -> u16 {
        u16::from_be_bytes(self.bytes(2).try_into().unwrap())
    }
    fn i16(&mut self) -> i16 {
        self.u16() as i16
    }
    fn u32(&mut self) -> u32 {
        u32::from_be_bytes(self.bytes(4).try_into().unwrap())
    }
    fn i32(&mut self) -> i32 {
        self.u32() as i32
    }
    /// `n` RLE rows of PackBits, after their byte counts.
    fn rows(&mut self, counts: &[u16]) -> Vec<u8> {
        let mut out = Vec::new();
        for &n in counts {
            let mut row = self.bytes(usize::from(n));
            while let [head, rest @ ..] = row {
                let n = *head as i8;
                if n >= 0 {
                    out.extend_from_slice(&rest[..n as usize + 1]);
                    row = &rest[n as usize + 1..];
                } else {
                    out.extend(std::iter::repeat_n(rest[0], (1 - i16::from(n)) as usize));
                    row = &rest[1..];
                }
            }
        }
        out
    }
}

/// What the tests check of a layer record.
#[derive(Debug)]
struct Record {
    /// Top, left, bottom, right.
    bounds: [i32; 4],
    opacity: u8,
    flags: u8,
    ascii_name: String,
    name: String,
    /// Each channel's id and pixels; `None` for a channel without data.
    channels: Vec<(i16, Option<Vec<u8>>)>,
}

/// What the tests check of a file.
#[derive(Debug)]
struct Psd {
    channels: u16,
    width: u32,
    height: u32,
    /// Each resource's id and data.
    resources: Vec<(u16, Vec<u8>)>,
    /// The layer count as stored: negative when the merged image's fourth channel is its
    /// transparency.
    layer_count: i16,
    layers: Vec<Record>,
    /// The merged image's channels.
    merged: Vec<Vec<u8>>,
}

fn read(data: &[u8]) -> Psd {
    let mut r = Reader { data, at: 0 };
    assert_eq!(r.bytes(4), b"8BPS");
    assert_eq!(r.u16(), 1, "version");
    r.bytes(6);
    let channels = r.u16();
    let (height, width) = (r.u32(), r.u32());
    assert_eq!((r.u16(), r.u16()), (8, 3), "8 bits, RGB");
    assert_eq!(r.u32(), 0, "colour mode data");

    let end = r.u32() as usize + r.at;
    let mut resources = Vec::new();
    while r.at < end {
        assert_eq!(r.bytes(4), b"8BIM");
        let id = r.u16();
        assert_eq!(r.u16(), 0, "an empty name");
        let len = r.u32() as usize;
        resources.push((id, r.bytes(len).to_vec()));
        r.bytes(len % 2);
    }
    assert_eq!(r.at, end);

    let section_end = r.u32() as usize + r.at;
    let (mut layer_count, mut layers) = (0, Vec::new());
    let info_len = r.u32() as usize;
    let info_end = info_len + r.at;
    if info_len > 0 {
        assert_eq!(info_len % 4, 0);
        layer_count = r.i16();
        let mut lengths = Vec::new();
        for _ in 0..layer_count.unsigned_abs() {
            let bounds = [r.i32(), r.i32(), r.i32(), r.i32()];
            let ids: Vec<(i16, u32)> = (0..r.u16()).map(|_| (r.i16(), r.u32())).collect();
            assert_eq!(r.bytes(4), b"8BIM");
            assert_eq!(r.bytes(4), b"norm");
            let (opacity, clipping, flags, _) = (r.u8(), r.u8(), r.u8(), r.u8());
            assert_eq!(clipping, 0);
            let extra_end = r.u32() as usize + r.at;
            assert_eq!(r.u32(), 0, "no layer mask");
            let ranges = r.u32() as usize;
            r.bytes(ranges);
            let start = r.at;
            let n = usize::from(r.u8());
            let ascii_name = String::from_utf8(r.bytes(n).to_vec()).unwrap();
            r.bytes((4 - (r.at - start) % 4) % 4);
            let mut name = String::new();
            while r.at < extra_end {
                assert_eq!(r.bytes(4), b"8BIM");
                let key = r.bytes(4).to_vec();
                let len = r.u32() as usize;
                assert_eq!(len % 4, 0, "blocks padded to 4 bytes");
                let mut block = Reader {
                    data: r.bytes(len),
                    at: 0,
                };
                if key == b"luni" {
                    let units: Vec<u16> = (0..block.u32()).map(|_| block.u16()).collect();
                    name = String::from_utf16(&units).unwrap();
                }
            }
            assert_eq!(r.at, extra_end);
            lengths.push(ids);
            layers.push(Record {
                bounds,
                opacity,
                flags,
                ascii_name,
                name,
                channels: Vec::new(),
            });
        }
        for (layer, ids) in layers.iter_mut().zip(lengths) {
            let [top, left, bottom, right] = layer.bounds;
            let (w, h) = ((right - left) as usize, (bottom - top) as usize);
            for (id, len) in ids {
                let start = r.at;
                let pixels = match r.u16() {
                    0 => None,
                    1 => {
                        let counts: Vec<u16> = (0..h).map(|_| r.u16()).collect();
                        Some(r.rows(&counts))
                    }
                    c => panic!("compression {c}"),
                };
                assert_eq!(r.at - start, len as usize, "channel {id}'s length");
                if let Some(p) = &pixels {
                    assert_eq!(p.len(), w * h);
                }
                layer.channels.push((id, pixels));
            }
        }
        r.at = info_end;
    }
    assert_eq!(r.u32(), 0, "no global layer mask");
    assert_eq!(r.at, section_end);

    assert_eq!(r.u16(), 1, "the merged image in RLE");
    let counts: Vec<u16> = (0..usize::from(channels) * height as usize)
        .map(|_| r.u16())
        .collect();
    let merged = counts.chunks(height as usize).map(|c| r.rows(c)).collect();
    assert_eq!(r.at, data.len(), "nothing after the merged image");
    Psd {
        channels,
        width,
        height,
        resources,
        layer_count,
        layers,
        merged,
    }
}

/// An image filled with one RGBA colour.
fn solid(left: i32, top: i32, width: u32, height: u32, rgba: [u8; 4]) -> Image {
    Image {
        left,
        top,
        width,
        height,
        pixels: rgba.repeat((width * height) as usize),
    }
}

/// Channel `c` of an image's pixels.
fn plane(image: &Image, c: usize) -> Vec<u8> {
    image.pixels.iter().skip(c).step_by(4).copied().collect()
}

#[test]
fn a_type_layer_round_trips() {
    let path = format!(
        "{}/tests/fonts/NotoSans-Regular.ttf",
        env!("CARGO_MANIFEST_DIR")
    );
    let font = Font::from_file(path, 0).unwrap().default_instance();
    let glyphs = shape(&font, "Hamburg", &[] as &[(&str, u32)]).unwrap();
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
    assert_eq!(ids, [1005, 1057]);
    // 72 pixels per inch, in 16.16 fixed point.
    assert_eq!(psd.resources[0].1[..4], (72u32 << 16).to_be_bytes());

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

    // The merged image: the type's colour against white, and its transparency.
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
