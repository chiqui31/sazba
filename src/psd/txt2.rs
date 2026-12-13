//! The document's `Txt2` block: Photoshop's text engine document, every type layer's text,
//! styles and frame in one block at the end of the layer and mask information.
//!
//! Its keys are numbers. It holds:
//!
//! * `/98`, the version;
//! * `/0`, the document resources: the font list (`/1`), the composite fonts (`/2`),
//!   the mojikumi and kinsoku sets (`/3`, `/4`), the character and paragraph style sheets (`/5`,
//!   `/6`) that runs inherit from, a frame per type layer (`/8`) and the list styles (`/9`);
//! * `/1`, the document objects: the version of the text engine (`/4`), the settings (`/0`),
//!   a text object per type layer (`/1`), in the order of their layers' `TextIndex`, and the
//!   default character and paragraph styles (`/2`, `/3`).
//!
//! The fonts and runs are the document's, from the same tables as EngineData (`props.rs`);
//! the rest is Photoshop's defaults (`txt2/defaults.rs`).

mod defaults;

use super::engine_data::{Value as E, dict, real, reals, write_compact};
use super::fonts::FontList;
use super::props::{character, paragraph, txt2_dict};
use super::runs::{manual_kerns, paragraph_runs, style_runs, written_text};
use crate::layout::paragraph_style;
use crate::text::Text;
use crate::{FirstBaseline, FirstBaselineMode, Frame, Orientation, Result};

/// The `Txt2` version written: Photoshop 2026's.
const VERSION: i64 = 14;

/// The name of the default style sheets.
const NORMAL: &str = "Normal RGB";

/// A closed path through `corners` as `Txt2` writes it: a cubic segment from each corner to the
/// next, its handles on its ends, 8 numbers each (start, two handles, end).
fn polygon(corners: &[(f64, f64)]) -> Vec<f64> {
    let mut out = Vec::with_capacity(corners.len() * 8);
    for (i, &a) in corners.iter().enumerate() {
        let b = corners[(i + 1) % corners.len()];
        for (x, y) in [a, a, b, b] {
            out.extend([x, y]);
        }
    }
    out
}

/// The `Txt2` block of a document's type layers, in the order of their `TextIndex`, padded with
/// spaces to a multiple of 4 bytes. `None` without type layers.
pub(super) fn txt2(texts: &[&Text]) -> Result<Option<Vec<u8>>> {
    if texts.is_empty() {
        return Ok(None);
    }
    // The fonts of every type layer, each once, then the hidden characters' and the default
    // styles'.
    let mut fonts = FontList::default();
    let mut objects = Vec::with_capacity(texts.len());
    for (i, t) in texts.iter().enumerate() {
        objects.push(text_object(t, i, &mut fonts)?);
    }
    let hidden_font = fonts.hidden_font();
    let default_font = fonts.default_font();
    let font_list = fonts
        .entries
        .iter()
        .map(|f| {
            let mut entry = vec![("0", E::String(f.name.clone()))];
            if f.script != 0 {
                entry.push(("1", E::Int(f.script)));
            }
            entry.push(("2", E::Int(i64::from(f.truetype))));
            if f.synthetic != 0 {
                entry.push(("3", E::Int(f.synthetic)));
            }
            if !f.axes.is_empty() {
                entry.push(("4", E::Array(f.axes.iter().map(|&v| E::Int(v)).collect())));
            }
            if let Some(version) = &f.version {
                entry.push(("5", E::String(version.clone())));
            }
            dict([(
                "0",
                dict([("99", E::Name("CoolTypeFont")), ("0", E::Dict(entry))]),
            )])
        })
        .collect();
    // A frame: a point's has no path; a box's is marked `/0` 1, and its path is the box from
    // (0, 0); a shape's is the same with its own path, moved so its bounds start at (0, 0), and a
    // path's is marked `/0` 2. Then the orientation (`/1` 2 for vertical type, absent for
    // horizontal), the path range, the frame's first baseline unless it is the default (`/10`: the
    // mode, 1 Ascent, 2 Cap Height, 3 Leading, 4 x Height, and the offset) and the path data. The
    // range and the path data are -1 for a point, -2 for a box and -3 for a shape. On a path, the
    // range is where the text runs (see `Path::range`), and the path data says whether it is
    // flipped (`/0`, only when it is).
    let frame = |t: &Text| {
        let mut out = Vec::new();
        let mut data = Vec::new();
        let moved = |curves: &[[(f32, f32); 4]], (left, top): (f32, f32)| -> Vec<f64> {
            (curves.iter().flatten())
                .flat_map(|&(x, y)| [x - left, y - top].map(f64::from))
                .collect()
        };
        let marked = |kind: i64| {
            let path_data = dict([
                ("4", E::Int(kind)),
                ("18", real(kind as f64)),
                ("22", real(0.025)),
            ]);
            (reals(&[kind as f64, kind as f64]), path_data)
        };
        let (shape_type, path, (range, path_data), first_baseline) = match &t.frame {
            Frame::Point => (None, None, marked(-1), FirstBaseline::default()),
            Frame::Box {
                width,
                height,
                first_baseline,
            } => {
                let (w, h) = (f64::from(*width), f64::from(*height));
                let path = polygon(&[(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)]);
                (Some(1), Some(path), marked(-2), *first_baseline)
            }
            Frame::Shape {
                shape,
                first_baseline,
            } => {
                let path = moved(shape.curves(), shape.corner());
                (Some(1), Some(path), marked(-3), *first_baseline)
            }
            Frame::Path {
                path,
                start,
                end,
                flip,
            } => {
                let (from, to) = path.range(f64::from(*start), end.map(f64::from));
                let mut path_data = Vec::new();
                if *flip {
                    path_data.push(("0", E::Bool(true)));
                }
                path_data.extend([("3", E::Int(0)), ("5", real(0.0)), ("22", real(0.025))]);
                let points = moved(path.curves(), path.corner());
                let found = (reals(&[from, to]), E::Dict(path_data));
                (Some(2), Some(points), found, FirstBaseline::default())
            }
        };
        if let (Some(path), Some(shape_type)) = (path, shape_type) {
            out.push(("1", dict([("0", reals(&path))])));
            data.push(("0", E::Int(shape_type)));
        }
        if t.orientation == Orientation::Vertical {
            data.push(("1", E::Int(2)));
        }
        data.push(("6", range));
        if first_baseline != FirstBaseline::default() {
            let mode = match first_baseline.mode {
                FirstBaselineMode::Ascent => 1,
                FirstBaselineMode::CapHeight => 2,
                FirstBaselineMode::Leading => 3,
                FirstBaselineMode::XHeight => 4,
            };
            let offset = real(f64::from(first_baseline.offset));
            data.push(("10", dict([("0", E::Int(mode)), ("1", offset)])));
        }
        data.push(("11", path_data));
        out.push(("2", E::Dict(data)));
        dict([("0", E::Dict(out))])
    };
    // One style sheet, the normal one.
    let sheets = |key: &'static str, properties: E| {
        dict([
            (
                "0",
                E::Array(vec![dict([(
                    "0",
                    dict([("0", E::String(NORMAL.into())), (key, properties)]),
                )])]),
            ),
            ("1", E::Array(vec![dict([("0", E::Int(0))])])),
        ])
    };
    let root = dict([
        ("98", dict([("0", E::Int(VERSION))])),
        (
            "0",
            dict([
                ("1", dict([("0", E::Array(font_list))])),
                ("2", defaults::composite_fonts()),
                ("3", defaults::mojikumi_sets()),
                ("4", defaults::kinsoku_sets()),
                ("5", sheets("6", defaults::character(default_font))),
                ("9", defaults::list_styles()),
                ("6", sheets("5", defaults::paragraph())),
                (
                    "8",
                    dict([("0", E::Array(texts.iter().map(|t| frame(t)).collect()))]),
                ),
            ]),
        ),
        (
            "1",
            dict([
                ("4", defaults::version()),
                ("0", defaults::settings(hidden_font)),
                ("1", E::Array(objects)),
                ("2", defaults::character(default_font)),
                ("3", defaults::paragraph()),
            ]),
        ),
    ]);
    let mut block = write_compact(&root);
    while block.len() % 4 != 0 {
        block.push(b' ');
    }
    Ok(Some(block))
}

/// The text object of `t`, whose frame is number `frame`: the model (the text, and the paragraph,
/// style and kerning runs over it) and the view (the engine's version and the frame). Its fonts
/// are added to `fonts`.
fn text_object(t: &Text, frame: usize, fonts: &mut FontList) -> Result<E> {
    // Runs count UTF-16 units; a paragraph run per line, as Photoshop writes them.
    let text = written_text(t);
    let run = |properties: E, length: usize| {
        dict([
            ("0", dict([("0", properties)])),
            ("1", E::Int(length as i64)),
        ])
    };
    let paragraph_runs: Vec<E> = paragraph_runs(&text)
        .into_iter()
        .map(|(p, n)| {
            let style = paragraph_style(&t.paragraphs, p);
            run(
                dict([
                    ("0", E::String(String::new())),
                    ("5", txt2_dict(paragraph(&style))),
                    ("6", E::Int(0)),
                ]),
                n,
            )
        })
        .collect();
    // The manual kerns, each on the first character of its pair, in a run of its own.
    let mut kerning_runs: Vec<(Option<i64>, usize)> = Vec::new();
    let kerns = manual_kerns(t).into_iter().chain([None]);
    for (c, kern) in text.chars().zip(kerns) {
        let kern = kern.filter(|&k| k != 0);
        match kerning_runs.last_mut() {
            Some(last) if kern.is_none() && last.0.is_none() => last.1 += c.len_utf16(),
            _ => kerning_runs.push((kern, c.len_utf16())),
        }
    }
    let kerning_runs = kerning_runs.iter().any(|(k, _)| k.is_some()).then(|| {
        let runs = kerning_runs
            .iter()
            .map(|&(kern, n)| {
                let kern = kern.map_or(dict([]), |k| dict([("0", E::Int(k))]));
                dict([("0", kern), ("1", E::Int(n as i64))])
            })
            .collect();
        dict([("0", E::Array(runs))])
    });
    let style_runs = style_runs(t)
        .into_iter()
        .map(|(span, n)| {
            let style = &t.spans[span].style;
            let font = fonts.index(style)?;
            Ok(run(
                dict([
                    ("0", E::String(String::new())),
                    ("5", E::Int(0)),
                    (
                        "6",
                        txt2_dict(character(
                            font,
                            style,
                            None,
                            t.orientation == Orientation::Vertical,
                        )),
                    ),
                ]),
                n,
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    let mut model = vec![
        ("0", E::String(text)),
        ("5", dict([("0", E::Array(paragraph_runs))])),
        ("6", dict([("0", E::Array(style_runs))])),
    ];
    model.extend(kerning_runs.map(|runs| ("8", runs)));
    Ok(dict([
        ("0", E::Dict(model)),
        (
            "1",
            dict([
                ("4", defaults::version()),
                ("5", E::Int(0)),
                ("0", E::Array(vec![dict([("0", E::Int(frame as i64))])])),
            ]),
        ),
    ]))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::CharacterStyle;

    /// The items of a dictionary.
    fn items(v: E) -> Vec<(&'static str, E)> {
        match v {
            E::Dict(items) => items,
            _ => vec![],
        }
    }

    #[test]
    fn sazbas_normal_style_is_photoshops_default() {
        let font = crate::Font::from_file(format!(
            "{}/tests/fonts/NotoSans-Regular.ttf",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        let normal = CharacterStyle {
            color: [0, 0, 0],
            ..CharacterStyle::new(font.default_instance(), 12.0)
        };
        let mut differ = vec![];
        for (ours, defaults) in [
            (
                txt2_dict(character(3, &normal, None, false)),
                defaults::character(3),
            ),
            (
                txt2_dict(paragraph(&crate::ParagraphStyle::default())),
                defaults::paragraph(),
            ),
        ] {
            let defaults = items(defaults);
            for (key, value) in items(ours) {
                let default = defaults.iter().find(|(k, _)| *k == key).map(|(_, v)| v);
                if default != Some(&value) {
                    differ.push(key);
                }
            }
        }
        // Photoshop's own type turns contextual alternates on (keys 20 and 27) and stands Latin
        // upright in vertical type (key 35 at 1), and its default style turns them off (35 at
        // 2). Diacritics stay where the font puts them (87 at 0, 88 off), and the default style
        // moves them by 100. Its own paragraphs allow 8 consecutive hyphenated lines and use the
        // every-line composer, and its default style allows none and uses the single-line
        // composer.
        assert_eq!(differ, ["20", "27", "35", "87", "88", "13", "29"]);
    }
}
