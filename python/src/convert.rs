//! The package's Python classes (see `sazba/_model.py`) read into the library's types: each
//! attribute by its name, which is the field's in Rust.

use pyo3::conversion::FromPyObjectOwned;
use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::prelude::*;
use sazba::{
    CharacterStyle, Contour, ContourPoint, DropShadow, Effect, FirstBaseline, Frame, GlobalLight,
    Group, Hyphenation, Kerning, Layer, Lock, OuterGlow, ParagraphStyle, Span, Stroke, Text, Warp,
};

use crate::names::Named;
use crate::objects::{Font, GroupId, Image, Instance, Path, Shape};

/// Attribute `name` of `object`. Fails, naming the class and the attribute, when it can't be
/// read as a `T`.
fn get<'py, T: FromPyObjectOwned<'py>>(object: &Bound<'py, PyAny>, name: &str) -> PyResult<T> {
    let value = object.getattr(name)?;
    value.extract::<T>().map_err(|e| {
        let e: PyErr = e.into();
        let class = object
            .get_type()
            .qualname()
            .map_or(String::new(), |q| q.to_string());
        PyTypeError::new_err(format!("{class}.{name}: {}", e.value(object.py())))
    })
}

/// Attribute `name` of `object`, a name for one of `T`'s variants.
fn named<T: Named>(object: &Bound<'_, PyAny>, name: &str) -> PyResult<T> {
    let value: String = get(object, name)?;
    let class = object
        .get_type()
        .qualname()
        .map_or(String::new(), |q| q.to_string());
    T::parse(&value, &format!("{class}.{name}"))
}

/// Attribute `name` of `object`, a sequence read item by item with `read`.
fn each<'py, T>(
    object: &Bound<'py, PyAny>,
    name: &str,
    read: impl Fn(&Bound<'py, PyAny>) -> PyResult<T>,
) -> PyResult<Vec<T>> {
    let items = object.getattr(name)?;
    let mut out = Vec::new();
    for item in items.try_iter()? {
        out.push(read(&item?)?);
    }
    Ok(out)
}

/// What kind of object `object` is, as its class says (`kind`).
fn kind(object: &Bound<'_, PyAny>) -> PyResult<String> {
    get(object, "kind")
}

/// A color: red, green and blue, 0 to 255 each.
fn color(object: &Bound<'_, PyAny>, name: &str) -> PyResult<[u8; 3]> {
    let (r, g, b): (u8, u8, u8) = get(object, name)?;
    Ok([r, g, b])
}

/// A spacing or scaling: its minimum, desired and maximum.
fn three(object: &Bound<'_, PyAny>, name: &str) -> PyResult<[f32; 3]> {
    let (min, desired, max): (f32, f32, f32) = get(object, name)?;
    Ok([min, desired, max])
}

/// A `CharacterStyle`.
pub(crate) fn character_style(o: &Bound<'_, PyAny>) -> PyResult<CharacterStyle> {
    let font = o.getattr("font")?;
    let font = match font.extract::<Instance>() {
        Ok(instance) => instance.0,
        Err(_) => match font.extract::<Font>() {
            Ok(font) => sazba::Instance::from(&font.0),
            Err(_) => {
                return Err(PyTypeError::new_err(
                    "CharacterStyle.font: a Font or an Instance",
                ));
            }
        },
    };
    let kerning = o.getattr("kerning")?;
    let kerning = match kerning.extract::<i32>() {
        Ok(amount) if !kerning.is_instance_of::<pyo3::types::PyBool>() => Kerning::Manual(amount),
        _ => match kerning.extract::<String>()?.as_str() {
            "metrics" => Kerning::Metrics,
            "optical" => Kerning::Optical,
            other => {
                return Err(PyValueError::new_err(format!(
                    "CharacterStyle.kerning must be 'metrics', 'optical' or an amount in 1/1000 \
                     em, not '{other}'"
                )));
            }
        },
    };
    let mut style = CharacterStyle::new(&font, get(o, "size")?);
    style.font = font;
    style.leading = get(o, "leading")?;
    style.kerning = kerning;
    style.tracking = get(o, "tracking")?;
    style.vertical_scale = get(o, "vertical_scale")?;
    style.horizontal_scale = get(o, "horizontal_scale")?;
    style.baseline_shift = get(o, "baseline_shift")?;
    style.color = color(o, "color")?;
    style.language = named(o, "language")?;
    style.no_break = get(o, "no_break")?;
    style.faux_bold = get(o, "faux_bold")?;
    style.faux_italic = get(o, "faux_italic")?;
    style.caps = named(o, "caps")?;
    style.position = named(o, "position")?;
    style.underline = get(o, "underline")?;
    style.strikethrough = get(o, "strikethrough")?;
    style.ordinals = get(o, "ordinals")?;
    style.fractions = get(o, "fractions")?;
    style.oldstyle_figures = get(o, "oldstyle_figures")?;
    style.ligatures = get(o, "ligatures")?;
    style.contextual_alternates = get(o, "contextual_alternates")?;
    style.discretionary_ligatures = get(o, "discretionary_ligatures")?;
    style.swash = get(o, "swash")?;
    style.stylistic_alternates = get(o, "stylistic_alternates")?;
    style.titling_alternates = get(o, "titling_alternates")?;
    style.stylistic_sets = stylistic_sets(o)?;
    style.tsume = get(o, "tsume")?;
    style.tate_chu_yoko = get(o, "tate_chu_yoko")?;
    style.standard_vertical_roman = get(o, "standard_vertical_roman")?;
    style.alignment = named(o, "alignment")?;
    style.proportional_metrics = get(o, "proportional_metrics")?;
    style.kana = get(o, "kana")?;
    style.japanese_forms = named(o, "japanese_forms")?;
    style.diacritics = get(o, "diacritics")?;
    style.digits = named(o, "digits")?;
    Ok(style)
}

/// The stylistic sets a style uses, from their numbers (1 for `ss01` to 20 for `ss20`) to a bit
/// each.
fn stylistic_sets(o: &Bound<'_, PyAny>) -> PyResult<u32> {
    let sets: Vec<u32> = get(o, "stylistic_sets")?;
    let mut bits = 0;
    for set in sets {
        if !(1..=20).contains(&set) {
            return Err(PyValueError::new_err(format!(
                "CharacterStyle.stylistic_sets holds set numbers 1 to 20, not {set}"
            )));
        }
        bits |= 1 << (set - 1);
    }
    Ok(bits)
}

/// A `Hyphenation`.
fn hyphenation(o: &Bound<'_, PyAny>) -> PyResult<Hyphenation> {
    Ok(Hyphenation {
        enabled: get(o, "enabled")?,
        words_longer_than: get(o, "words_longer_than")?,
        after_first: get(o, "after_first")?,
        before_last: get(o, "before_last")?,
        limit: get(o, "limit")?,
        zone: get(o, "zone")?,
        capitalized: get(o, "capitalized")?,
    })
}

/// A `ParagraphStyle`.
pub(crate) fn paragraph_style(o: &Bound<'_, PyAny>) -> PyResult<ParagraphStyle> {
    Ok(ParagraphStyle {
        alignment: named(o, "alignment")?,
        start_indent: get(o, "start_indent")?,
        end_indent: get(o, "end_indent")?,
        first_line_indent: get(o, "first_line_indent")?,
        space_before: get(o, "space_before")?,
        space_after: get(o, "space_after")?,
        hyphenation: hyphenation(&o.getattr("hyphenation")?)?,
        composer: named(o, "composer")?,
        roman_hanging: get(o, "roman_hanging")?,
        word_spacing: three(o, "word_spacing")?,
        letter_spacing: three(o, "letter_spacing")?,
        glyph_scaling: three(o, "glyph_scaling")?,
        auto_leading: get(o, "auto_leading")?,
        kinsoku: named(o, "kinsoku")?,
        kinsoku_order: named(o, "kinsoku_order")?,
        mojikumi: named(o, "mojikumi")?,
        leading_type: named(o, "leading_type")?,
        burasagari: named(o, "burasagari")?,
        direction: named(o, "direction")?,
        kashida_width: named(o, "kashida_width")?,
    })
}

/// A `FirstBaseline`.
fn first_baseline(o: &Bound<'_, PyAny>) -> PyResult<FirstBaseline> {
    Ok(FirstBaseline {
        mode: named(o, "mode")?,
        offset: get(o, "offset")?,
    })
}

/// A frame: `Frame.Point`, `Frame.Box`, `Frame.Shape` or `Frame.Path`.
fn frame(o: &Bound<'_, PyAny>) -> PyResult<Frame> {
    Ok(match kind(o)?.as_str() {
        "point" => Frame::Point,
        "box" => Frame::Box {
            width: get(o, "width")?,
            height: get(o, "height")?,
            first_baseline: first_baseline(&o.getattr("first_baseline")?)?,
        },
        "shape" => Frame::Shape {
            shape: get::<Shape>(o, "shape")?.0,
            first_baseline: first_baseline(&o.getattr("first_baseline")?)?,
        },
        "path" => Frame::Path {
            path: get::<Path>(o, "path")?.0,
            start: get(o, "start")?,
            end: get(o, "end")?,
            flip: get(o, "flip")?,
        },
        other => return Err(PyTypeError::new_err(format!("not a frame: '{other}'"))),
    })
}

/// A `Warp`.
fn warp(o: &Bound<'_, PyAny>) -> PyResult<Warp> {
    Ok(Warp {
        style: named(o, "style")?,
        bend: get(o, "bend")?,
        horizontal_distortion: get(o, "horizontal_distortion")?,
        vertical_distortion: get(o, "vertical_distortion")?,
        orientation: named(o, "orientation")?,
    })
}

/// A `Text`.
pub(crate) fn text(o: &Bound<'_, PyAny>) -> PyResult<Text> {
    let spans = each(o, "spans", |span| {
        Ok(Span::new(
            get::<String>(span, "text")?,
            character_style(&span.getattr("style")?)?,
        ))
    })?;
    let warp = o.getattr("warp")?;
    Ok(Text {
        spans,
        paragraphs: each(o, "paragraphs", paragraph_style)?,
        anti_alias: named(o, "anti_alias")?,
        orientation: named(o, "orientation")?,
        frame: frame(&o.getattr("frame")?)?,
        warp: match warp.is_none() {
            true => None,
            false => Some(self::warp(&warp)?),
        },
        transform: get(o, "transform")?,
    })
}

/// A contour: `None` for a linear one, else a `Contour`.
fn contour(o: &Bound<'_, PyAny>) -> PyResult<Contour> {
    let contour = o.getattr("contour")?;
    if contour.is_none() {
        return Ok(Contour::Linear);
    }
    let points = each(&contour, "points", |p| {
        Ok(ContourPoint {
            input: get(p, "input")?,
            output: get(p, "output")?,
            corner: get(p, "corner")?,
        })
    })?;
    Ok(Contour::Custom {
        name: get(&contour, "name")?,
        points,
    })
}

/// An effect: a `DropShadow`, an `OuterGlow` or a `Stroke`.
fn effect(o: &Bound<'_, PyAny>) -> PyResult<Effect> {
    Ok(match kind(o)?.as_str() {
        "drop_shadow" => Effect::DropShadow(DropShadow {
            enabled: get(o, "enabled")?,
            blend: named(o, "blend")?,
            color: color(o, "color")?,
            opacity: get(o, "opacity")?,
            angle: get(o, "angle")?,
            use_global_light: get(o, "use_global_light")?,
            distance: get(o, "distance")?,
            spread: get(o, "spread")?,
            size: get(o, "size")?,
            contour: contour(o)?,
            anti_alias: get(o, "anti_alias")?,
            noise: get(o, "noise")?,
            knocks_out: get(o, "knocks_out")?,
        }),
        "outer_glow" => Effect::OuterGlow(OuterGlow {
            enabled: get(o, "enabled")?,
            blend: named(o, "blend")?,
            color: color(o, "color")?,
            opacity: get(o, "opacity")?,
            technique: named(o, "technique")?,
            spread: get(o, "spread")?,
            size: get(o, "size")?,
            contour: contour(o)?,
            anti_alias: get(o, "anti_alias")?,
            range: get(o, "range")?,
            noise: get(o, "noise")?,
        }),
        "stroke" => Effect::Stroke(Stroke {
            enabled: get(o, "enabled")?,
            blend: named(o, "blend")?,
            color: color(o, "color")?,
            opacity: get(o, "opacity")?,
            size: get(o, "size")?,
            position: named(o, "position")?,
        }),
        other => return Err(PyTypeError::new_err(format!("not an effect: '{other}'"))),
    })
}

/// A `Lock`.
fn lock(o: &Bound<'_, PyAny>) -> PyResult<Lock> {
    Ok(Lock {
        transparent_pixels: get(o, "transparent_pixels")?,
        image_pixels: get(o, "image_pixels")?,
        position: get(o, "position")?,
        artboards: get(o, "artboards")?,
        all: get(o, "all")?,
    })
}

/// A `Layer`: its content an `Image` or a `Text`.
pub(crate) fn layer(o: &Bound<'_, PyAny>) -> PyResult<Layer> {
    let content = o.getattr("content")?;
    let position = get(o, "position")?;
    let mut layer = match content.extract::<Image>() {
        Ok(image) => Layer::image(image.0, position),
        Err(_) => Layer::text(text(&content)?, position),
    };
    layer.name = get(o, "name")?;
    layer.opacity = get(o, "opacity")?;
    layer.visible = get(o, "visible")?;
    layer.lock = lock(&o.getattr("lock")?)?;
    layer.effects = each(o, "effects", effect)?;
    layer.group = get::<Option<GroupId>>(o, "group")?.map(|id| id.0);
    Ok(layer)
}

/// A `Group`.
pub(crate) fn group(o: &Bound<'_, PyAny>) -> PyResult<Group> {
    Ok(Group {
        name: get(o, "name")?,
        opacity: get(o, "opacity")?,
        visible: get(o, "visible")?,
        open: get(o, "open")?,
        lock: lock(&o.getattr("lock")?)?,
        group: get::<Option<GroupId>>(o, "group")?.map(|id| id.0),
    })
}

/// A `Canvas`.
pub(crate) fn canvas(o: &Bound<'_, PyAny>) -> PyResult<sazba::Canvas> {
    let light = o.getattr("global_light")?;
    let mut canvas = sazba::Canvas::new(get(o, "width")?, get(o, "height")?);
    canvas.ppi = get(o, "ppi")?;
    canvas.type_unit = named(o, "type_unit")?;
    canvas.global_light = GlobalLight {
        angle: get(&light, "angle")?,
        altitude: get(&light, "altitude")?,
    };
    Ok(canvas)
}
