//! The classes Rust holds: fonts and their instances, paths and shapes, hyphenation patterns and
//! images.

use std::path::PathBuf;

use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyDict};

use crate::names::Named;
use crate::{error, offsets};

/// A curve as Python gives it: its first point, its two control points and its last point.
type Curve = [(f32, f32); 4];

/// A hash of `value`.
fn hashed(value: impl std::hash::Hash) -> u64 {
    use std::hash::Hasher;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

/// A number's bits, to hash it by: the same for 0 and -0, which are equal.
fn bits(v: f32) -> u32 {
    (v + 0.0).to_bits()
}

/// A hash of `curves`, by their points' bits.
fn curves_hash(curves: &[Curve]) -> u64 {
    let points: Vec<(u32, u32)> = (curves.iter().flatten())
        .map(|&(x, y)| (bits(x), bits(y)))
        .collect();
    hashed(points)
}

/// A font file's face: a .ttf or .otf file, a face of a .ttc or .otc collection, or their bytes.
///
/// `source` is a path (a string or a path-like object) or the file's bytes; `index` picks a
/// collection's face, 0 by default. Fails with `FontError` when the data isn't a font Sazba can
/// read or a PSD can name.
#[pyclass(module = "sazba", name = "Font", frozen, eq, from_py_object)]
#[derive(Clone, PartialEq)]
pub(crate) struct Font(pub(crate) sazba::Font);

#[pymethods]
impl Font {
    #[new]
    #[pyo3(signature = (source, index = None))]
    fn new(py: Python<'_>, source: &Bound<'_, PyAny>, index: Option<u32>) -> PyResult<Font> {
        let font = match source.extract::<Vec<u8>>() {
            Ok(data) if source.is_instance_of::<PyBytes>() => py.detach(|| match index {
                None => sazba::Font::from_bytes(data),
                Some(index) => sazba::Font::from_collection_bytes(data, index),
            }),
            _ => {
                let path: PathBuf = source.extract()?;
                py.detach(|| match index {
                    None => sazba::Font::from_file(&path),
                    Some(index) => sazba::Font::from_collection(&path, index),
                })
            }
        };
        font.map(Font).map_err(error)
    }

    /// The PostScript names of a font file's faces, in order of index. `source` is a path or the
    /// file's bytes.
    #[staticmethod]
    fn faces(source: &Bound<'_, PyAny>) -> PyResult<Vec<String>> {
        let data: Vec<u8> = match source.is_instance_of::<PyBytes>() {
            true => source.extract()?,
            false => std::fs::read(source.extract::<PathBuf>()?)?,
        };
        sazba::Font::faces(&data).map_err(error)
    }

    /// The PostScript name, as a PSD names the font.
    #[getter]
    fn postscript_name(&self) -> &str {
        self.0.postscript_name()
    }

    /// The family name.
    #[getter]
    fn family(&self) -> &str {
        self.0.family()
    }

    /// The style name.
    #[getter]
    fn style(&self) -> &str {
        self.0.style()
    }

    /// The units per em of the font's design grid.
    #[getter]
    fn units_per_em(&self) -> u16 {
        self.0.units_per_em()
    }

    /// The outlines' format: `"truetype"`, `"cff"` or `"cff2"`.
    #[getter]
    fn kind(&self) -> &'static str {
        self.0.kind().name()
    }

    /// The file the font was read from; `None` for bytes.
    #[getter]
    fn path(&self) -> Option<PathBuf> {
        self.0.path().map(PathBuf::from)
    }

    /// The face's index in its file.
    #[getter]
    fn index(&self) -> u32 {
        self.0.index()
    }

    /// A variable font's axes, each `(tag, min, default, max)`; empty for a static font.
    #[getter]
    fn axes(&self) -> Vec<(String, f32, f32, f32)> {
        (self.0.axes().iter())
            .map(|a| (a.tag.clone(), a.min, a.default, a.max))
            .collect()
    }

    /// A variable font's named instances: each name with its axis values.
    #[getter]
    fn named_instances<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let out = PyDict::new(py);
        for named in self.0.named_instances() {
            let coords = PyDict::new(py);
            for (tag, value) in &named.coords {
                coords.set_item(tag, value)?;
            }
            out.set_item(&named.name, coords)?;
        }
        Ok(out)
    }

    /// The vertical metrics of the font at its default location, in em (see `Metrics`).
    fn metrics<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        metrics(py, self.0.metrics())
    }

    /// Whether the font has a glyph for character `ch`.
    fn has_glyph(&self, ch: char) -> bool {
        self.0.has_glyph(ch)
    }

    /// The characters of `text` the font has no glyph for, each with its index in `text`.
    /// Characters that are never drawn (tabs, line breaks, invisible format characters) are never
    /// missing. Other control characters are drawn as any other: as the missing-glyph box in a
    /// font without them.
    fn missing(&self, text: &str) -> Vec<(usize, char)> {
        offsets(text, self.0.missing(text))
    }

    /// Whether the font's GSUB table has feature `tag` (four characters, such as `"ss01"`).
    fn has_gsub_feature(&self, tag: &str) -> PyResult<bool> {
        let tag: [u8; 4] = (tag.as_bytes().try_into()).map_err(|_| {
            PyValueError::new_err(format!("a feature tag has 4 bytes, not '{tag}'"))
        })?;
        Ok(self.0.has_gsub_feature(&tag))
    }

    /// The font at a location of its design space: axis tags and values in user units
    /// (`wght=700`). Each value is clamped to its axis range; an axis not given keeps its
    /// default, and a tag that isn't one of the font's axes is left out.
    #[pyo3(signature = (**values))]
    fn instance(&self, values: Option<&Bound<'_, PyDict>>) -> PyResult<Instance> {
        let mut pairs: Vec<(String, f32)> = Vec::new();
        for (tag, value) in values.into_iter().flatten() {
            pairs.push((tag.extract()?, value.extract()?));
        }
        Ok(Instance(self.0.instance(&pairs)))
    }

    /// The font at its named instance `name` (see `named_instances`). Fails when it has none of
    /// that name.
    fn named_instance(&self, name: &str) -> PyResult<Instance> {
        self.0.named_instance(name).map(Instance).map_err(error)
    }

    fn __hash__(&self) -> u64 {
        font_hash(&self.0)
    }

    fn __repr__(&self) -> String {
        format!("Font({:?})", self.0.postscript_name())
    }

    fn __copy__(slf: Py<Self>) -> Py<Self> {
        slf
    }

    fn __deepcopy__(slf: Py<Self>, _memo: &Bound<'_, PyAny>) -> Py<Self> {
        slf
    }
}

/// `metrics` as a `sazba.Metrics`.
fn metrics<'py>(py: Python<'py>, m: sazba::Metrics) -> PyResult<Bound<'py, PyAny>> {
    let source = match m.source {
        sazba::MetricsSource::Typo => "typo",
        sazba::MetricsSource::Hhea => "hhea",
        sazba::MetricsSource::BoundingBox => "bounding_box",
    };
    let class = py.import("sazba")?.getattr("Metrics")?;
    class.call1((
        m.ascent,
        m.descent,
        m.line_gap,
        source,
        m.cap_height,
        m.x_height,
        m.d_height,
        m.em_box_top,
        m.underline_position,
        m.underline_thickness,
        m.bbox_bottom,
        m.underline_bbox_bottom,
    ))
}

/// A hash of `font`: equal fonts are one font loaded once, so they share their name, file and
/// index.
fn font_hash(font: &sazba::Font) -> u64 {
    hashed((font.postscript_name(), font.path(), font.index()))
}

/// A font at a location of its design space (see `Font.instance`).
#[pyclass(module = "sazba", name = "Instance", frozen, eq, from_py_object)]
#[derive(Clone, PartialEq)]
pub(crate) struct Instance(pub(crate) sazba::Instance);

#[pymethods]
impl Instance {
    /// The font.
    #[getter]
    fn font(&self) -> Font {
        Font(self.0.font().clone())
    }

    /// The value of every axis, in user units and in the font's order.
    #[getter]
    fn values(&self) -> Vec<(String, f32)> {
        self.0.values().to_vec()
    }

    /// Whether every axis has its default value.
    #[getter]
    fn is_default(&self) -> bool {
        self.0.is_default()
    }

    /// The vertical metrics of the font at this location, in em (see `Metrics`).
    fn metrics<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        metrics(py, self.0.metrics())
    }

    fn __hash__(&self) -> u64 {
        let values: Vec<(&str, u32)> = (self.0.values().iter())
            .map(|(tag, v)| (tag.as_str(), bits(*v)))
            .collect();
        hashed((font_hash(self.0.font()), values))
    }

    fn __repr__(&self) -> String {
        format!(
            "Instance({:?}, {:?})",
            self.0.font().postscript_name(),
            self.0.values()
        )
    }

    fn __copy__(slf: Py<Self>) -> Py<Self> {
        slf
    }

    fn __deepcopy__(slf: Py<Self>, _memo: &Bound<'_, PyAny>) -> Py<Self> {
        slf
    }
}

/// A path text is set along (Type on a Path): cubic Bézier curves, each `(start, control1,
/// control2, end)` of `(x, y)` points in pixels, each starting where the one before ends. It is
/// closed when its last curve ends where its first starts. Fails when there are no curves or
/// more than 4096, a point isn't finite, a curve doesn't start where the one before ends, or the
/// path has no length.
#[pyclass(module = "sazba", name = "Path", frozen, eq, from_py_object)]
#[derive(Clone, PartialEq)]
pub(crate) struct Path(pub(crate) sazba::Path);

#[pymethods]
impl Path {
    #[new]
    fn new(curves: Vec<Curve>) -> PyResult<Path> {
        sazba::Path::new(curves).map(Path).map_err(error)
    }

    /// The straight lines through `points`, back to the first when `closed`.
    #[staticmethod]
    #[pyo3(signature = (points, closed = false))]
    fn polyline(points: Vec<(f32, f32)>, closed: bool) -> PyResult<Path> {
        sazba::Path::polyline(&points, closed)
            .map(Path)
            .map_err(error)
    }

    /// The closed ellipse `width` by `height` pixels whose bounds' top left corner is (0, 0),
    /// from its top, clockwise.
    #[staticmethod]
    fn ellipse(width: f32, height: f32) -> PyResult<Path> {
        sazba::Path::ellipse(width, height).map(Path).map_err(error)
    }

    /// The curves.
    #[getter]
    fn curves(&self) -> Vec<Curve> {
        self.0.curves().to_vec()
    }

    /// Whether its last curve ends where its first starts.
    #[getter]
    fn is_closed(&self) -> bool {
        self.0.is_closed()
    }

    /// The top left corner of its bounds, its control points left out.
    #[getter]
    fn corner(&self) -> (f32, f32) {
        self.0.corner()
    }

    /// The width and height of its bounds, its control points left out.
    #[getter]
    fn size(&self) -> (f32, f32) {
        self.0.size()
    }

    fn __hash__(&self) -> u64 {
        curves_hash(self.0.curves())
    }

    fn __repr__(&self) -> String {
        format!("Path({} curves)", self.0.curves().len())
    }

    fn __copy__(slf: Py<Self>) -> Py<Self> {
        slf
    }

    fn __deepcopy__(slf: Py<Self>, _memo: &Bound<'_, PyAny>) -> Py<Self> {
        slf
    }
}

/// A closed shape text is set in (Area Type): cubic Bézier curves as for a `Path`, closed by
/// a straight line if the last doesn't end where the first starts. Fails when there are no curves
/// or more than 4096, a point isn't finite, a curve doesn't start where the one before ends, or
/// the shape has no width or no height.
#[pyclass(module = "sazba", name = "Shape", frozen, eq, from_py_object)]
#[derive(Clone, PartialEq)]
pub(crate) struct Shape(pub(crate) sazba::Shape);

#[pymethods]
impl Shape {
    #[new]
    fn new(curves: Vec<Curve>) -> PyResult<Shape> {
        sazba::Shape::new(curves).map(Shape).map_err(error)
    }

    /// The polygon through `corners`.
    #[staticmethod]
    fn polygon(corners: Vec<(f32, f32)>) -> PyResult<Shape> {
        sazba::Shape::polygon(&corners).map(Shape).map_err(error)
    }

    /// The ellipse `width` by `height` pixels whose bounds' top left corner is (0, 0).
    #[staticmethod]
    fn ellipse(width: f32, height: f32) -> PyResult<Shape> {
        sazba::Shape::ellipse(width, height)
            .map(Shape)
            .map_err(error)
    }

    /// The curves.
    #[getter]
    fn curves(&self) -> Vec<Curve> {
        self.0.curves().to_vec()
    }

    /// The top left corner of its bounds, its control points left out.
    #[getter]
    fn corner(&self) -> (f32, f32) {
        self.0.corner()
    }

    /// The width and height of its bounds, its control points left out.
    #[getter]
    fn size(&self) -> (f32, f32) {
        self.0.size()
    }

    fn __hash__(&self) -> u64 {
        curves_hash(self.0.curves())
    }

    fn __repr__(&self) -> String {
        format!("Shape({} curves)", self.0.curves().len())
    }

    fn __copy__(slf: Py<Self>) -> Py<Self> {
        slf
    }

    fn __deepcopy__(slf: Py<Self>, _memo: &Bound<'_, PyAny>) -> Py<Self> {
        slf
    }
}

/// Hyphenation patterns for one language, as Hunspell's hyphenation library reads them from a
/// `hyph_xx_XX.dic` file (LibreOffice ships one per language). Give them to a document with
/// `Document.set_hyphenation`.
#[pyclass(module = "sazba", name = "HyphenationPatterns", frozen, from_py_object)]
#[derive(Clone)]
pub(crate) struct HyphenationPatterns(pub(crate) sazba::HyphenationPatterns);

#[pymethods]
impl HyphenationPatterns {
    /// Reads patterns from a `hyph_xx_XX.dic` file, in UTF-8 or ISO 8859-1 as its first line
    /// says. Fails when the file can't be read, is in another charset, or holds no pattern.
    #[staticmethod]
    fn from_file(py: Python<'_>, path: PathBuf) -> PyResult<HyphenationPatterns> {
        (py.detach(|| sazba::HyphenationPatterns::from_file(&path)))
            .map(HyphenationPatterns)
            .map_err(error)
    }

    /// Reads patterns from the text of a `hyph_xx_XX.dic` file. Fails when it holds no pattern.
    #[staticmethod]
    fn parse(text: &str) -> PyResult<HyphenationPatterns> {
        (sazba::HyphenationPatterns::parse(text))
            .map(HyphenationPatterns)
            .map_err(error)
    }

    fn __copy__(slf: Py<Self>) -> Py<Self> {
        slf
    }

    fn __deepcopy__(slf: Py<Self>, _memo: &Bound<'_, PyAny>) -> Py<Self> {
        slf
    }
}

/// A group of a document, as `Document.add_group` returns it: the `group` of the layers and groups
/// in it.
#[pyclass(module = "sazba", name = "GroupId", frozen, eq, hash, from_py_object)]
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct GroupId(pub(crate) sazba::GroupId);

#[pymethods]
impl GroupId {
    fn __copy__(slf: Py<Self>) -> Py<Self> {
        slf
    }

    fn __deepcopy__(slf: Py<Self>, _memo: &Bound<'_, PyAny>) -> Py<Self> {
        slf
    }
}

/// An RGBA image: `width` × `height` pixels and, per pixel row by row from the top, red, green,
/// blue and alpha, 0 to 255 each, not multiplied by the alpha. Fails when `pixels` doesn't hold
/// 4 values per pixel.
///
/// `PIL.Image.frombytes("RGBA", image.size, image.pixels)` makes a Pillow image of it.
#[pyclass(module = "sazba", name = "Image", frozen, eq, from_py_object)]
#[derive(Clone, PartialEq)]
pub(crate) struct Image(pub(crate) sazba::Image);

#[pymethods]
impl Image {
    #[new]
    fn new(width: u32, height: u32, pixels: Vec<u8>) -> PyResult<Image> {
        sazba::Image::new(width, height, pixels)
            .map(Image)
            .map_err(error)
    }

    /// The column of the canvas its left edge is on, once placed: 0 until then (see
    /// `Document.layer_pixels`).
    #[getter]
    fn left(&self) -> i32 {
        self.0.left()
    }

    /// The row of the canvas its top edge is on, once placed: 0 until then.
    #[getter]
    fn top(&self) -> i32 {
        self.0.top()
    }

    /// The width, in pixels.
    #[getter]
    fn width(&self) -> u32 {
        self.0.width()
    }

    /// The height, in pixels.
    #[getter]
    fn height(&self) -> u32 {
        self.0.height()
    }

    /// The width and height, in pixels.
    #[getter]
    fn size(&self) -> (u32, u32) {
        (self.0.width(), self.0.height())
    }

    /// The pixels: RGBA, row by row from the top.
    #[getter]
    fn pixels<'py>(&self, py: Python<'py>) -> Bound<'py, PyBytes> {
        PyBytes::new(py, self.0.pixels())
    }

    fn __hash__(&self) -> u64 {
        let image = &self.0;
        hashed((
            image.left(),
            image.top(),
            image.width(),
            image.height(),
            image.pixels(),
        ))
    }

    fn __repr__(&self) -> String {
        let image = &self.0;
        match (image.left(), image.top()) {
            (0, 0) => format!("Image({}x{})", image.width(), image.height()),
            (left, top) => format!(
                "Image({}x{} at {left}, {top})",
                image.width(),
                image.height()
            ),
        }
    }

    fn __copy__(slf: Py<Self>) -> Py<Self> {
        slf
    }

    fn __deepcopy__(slf: Py<Self>, _memo: &Bound<'_, PyAny>) -> Py<Self> {
        slf
    }
}
