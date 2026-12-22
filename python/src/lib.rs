//! Sazba's Python bindings: the `sazba._core` module, which the `sazba` package wraps.
//!
//! Fonts, paths, shapes, hyphenation patterns, images and documents are classes held in Rust.
//! The settings (styles, frames, warps, effects, locks, canvases, texts and layers) are the
//! package's Python classes, read into the library's types when a layer is added.

mod convert;
mod names;
mod objects;

use std::ffi::CString;

use pyo3::exceptions::{PyIndexError, PyUserWarning, PyValueError};
use pyo3::prelude::*;
use pyo3::types::PyList;

use crate::names::Named;
use crate::objects::{Font, GroupId, HyphenationPatterns, Image, Instance, Path, Shape};

pyo3::create_exception!(
    sazba,
    FontError,
    PyValueError,
    "The font data could not be read, or the font is damaged or implausible."
);

pyo3::create_exception!(
    sazba,
    SazbaWarning,
    PyUserWarning,
    "Something in a layer that the PSD doesn't keep as given, such as characters the font has no \
     glyph for: issued as the layer is added, and listed in `Document.warnings`."
);

/// The Python exception for `e`: `FontError` for a font, `ValueError` for a bad setting, and
/// `OSError` for a file that can't be read or written.
pub(crate) fn error(e: sazba::Error) -> PyErr {
    match e {
        sazba::Error::Font(m) => FontError::new_err(m),
        sazba::Error::Io(e) => e.into(),
        sazba::Error::Invalid(m) => PyValueError::new_err(m),
        other => PyValueError::new_err(other.to_string()),
    }
}

/// `found`, each with a byte offset in `text`, with the index of its character instead, as
/// Python counts them.
pub(crate) fn offsets(text: &str, found: Vec<(usize, char)>) -> Vec<(usize, char)> {
    (found.into_iter())
        .map(|(byte, c)| (text.get(..byte).map_or(0, |t| t.chars().count()), c))
        .collect()
}

/// `warning`'s message, with `characters`, those it lists, by their indexes as Python counts them.
fn message(warning: &sazba::Warning, characters: &[(usize, char)]) -> String {
    let mut message = warning.headline();
    for (i, &(at, c)) in characters.iter().enumerate() {
        let separator = if i == 0 { " " } else { ", " };
        message += &format!("{separator}{} at index {at}", sazba::character_name(c));
    }
    message
}

/// A document: a canvas and layers, stacked in the order they are added, the first at the
/// bottom. Fails when a side is 0 or over 30,000 pixels, the canvas is over 256 megapixels, the
/// resolution can't be stored, or the global light's angle isn't finite or its altitude isn't 0
/// to 90 degrees.
#[pyclass(module = "sazba", name = "Document")]
struct Document {
    document: sazba::Document,
    /// The canvas as Python gave it.
    canvas: Py<PyAny>,
    /// For each warning, the characters it lists, with their indexes in the layer's text as
    /// Python counts them.
    characters: Vec<Vec<(usize, char)>>,
}

#[pymethods]
impl Document {
    #[new]
    fn new(canvas: Bound<'_, PyAny>) -> PyResult<Document> {
        let document = sazba::Document::new(convert::canvas(&canvas)?).map_err(error)?;
        Ok(Document {
            document,
            canvas: canvas.unbind(),
            characters: Vec::new(),
        })
    }

    /// The document's canvas.
    #[getter]
    fn canvas(&self, py: Python<'_>) -> Py<PyAny> {
        self.canvas.clone_ref(py)
    }

    /// Hyphenates `language`'s words in the type layers added from now on with `patterns`. US
    /// English patterns are built in; words in a language without patterns aren't hyphenated,
    /// with a warning.
    fn set_hyphenation(&mut self, language: &str, patterns: HyphenationPatterns) -> PyResult<()> {
        let language = sazba::Language::parse(language, "the language")?;
        self.document.set_hyphenation(language, patterns.0);
        Ok(())
    }

    /// The layers' names, in the order they were added, without the groups'.
    #[getter]
    fn names(&self) -> Vec<String> {
        self.document
            .names()
            .into_iter()
            .map(String::from)
            .collect()
    }

    /// The warnings about the layers added so far, in the order they were added: what the PSD
    /// doesn't keep as given. Each is a message (`str(warning)`) with a `kind`, such as
    /// `"missing_glyphs"` or `"overflow"`, the `layer`'s name, and the `characters` or the
    /// `language` concerned, if any.
    #[getter]
    fn warnings<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyList>> {
        let class = py.import("sazba._model")?.getattr("Warning")?;
        let out = PyList::empty(py);
        for (warning, characters) in self.document.warnings().iter().zip(&self.characters) {
            let message = message(warning, characters);
            let (kind, layer, language) = match warning {
                sazba::Warning::FauxStyleInVariableFont { layer } => {
                    ("faux_style_in_variable_font", layer, None)
                }
                sazba::Warning::AmbiguousReturns { layer, .. } => {
                    ("ambiguous_returns", layer, None)
                }
                sazba::Warning::MissingGlyphs { layer, .. } => ("missing_glyphs", layer, None),
                sazba::Warning::ZeroWidth { layer, .. } => ("zero_width", layer, None),
                sazba::Warning::ZeroVerticalAdvance { layer, .. } => {
                    ("zero_vertical_advance", layer, None)
                }
                sazba::Warning::Unhyphenated { layer, language } => {
                    ("unhyphenated", layer, Some(language.name()))
                }
                sazba::Warning::Overflow { layer } => ("overflow", layer, None),
                _ => ("other", &String::new(), None),
            };
            let args = (kind, layer, message, characters.clone(), language);
            out.append(class.call1(args)?)?;
        }
        Ok(out)
    }

    /// Where the lines of `text`, a `Text`, go when a layer added now holds it, as a `Layout`,
    /// without drawing it or changing the document.
    fn layout<'py>(&self, text: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
        let py = text.py();
        let text = convert::text(text)?;
        let document = &self.document;
        let layout = py.detach(|| document.layout(&text)).map_err(error)?;
        let module = py.import("sazba")?;
        let class = module.getattr("LayoutLine")?;
        let lines = (layout.lines.into_iter())
            .map(|l| class.call1((l.text, l.hyphenated, l.start, l.end, l.baseline)))
            .collect::<PyResult<Vec<_>>>()?;
        module.getattr("Layout")?.call1((lines, layout.overflow))
    }

    /// Adds `group`, a `Group`, empty, on top of the document or of the group it is in. A layer or
    /// another group goes in it, on top of what it holds, with the returned `GroupId` as its
    /// `group`:
    ///
    ///     texts = document.add_group(sb.Group("Texts"))
    ///     document.add(sb.Layer(text, (40, 80), group=texts))
    ///
    /// At most ten groups go inside each other.
    fn add_group(&mut self, group: &Bound<'_, PyAny>) -> PyResult<GroupId> {
        (self.document.add_group(convert::group(group)?))
            .map(GroupId)
            .map_err(error)
    }

    /// Adds `layer` on top of the others, or of those in its group. Its text is set and drawn here,
    /// so that a layer that can't be written is refused now, not when the file is. What the PSD
    /// doesn't keep as given is issued as a `SazbaWarning`, once the layer is added.
    fn add(&mut self, py: Python<'_>, layer: &Bound<'_, PyAny>) -> PyResult<()> {
        self.push(py, layer, false)
    }

    /// Adds `layer` as `add` does, but as plain pixels, as Photoshop's Rasterize Layer Style
    /// does: type loses its text, and disabled effects are dropped.
    fn add_rasterized(&mut self, py: Python<'_>, layer: &Bound<'_, PyAny>) -> PyResult<()> {
        self.push(py, layer, true)
    }

    /// The visible layers composited on the transparent canvas, with their effects.
    fn composite(&self, py: Python<'_>) -> PyResult<Image> {
        let document = &self.document;
        (py.detach(|| document.composite()))
            .map(Image)
            .map_err(error)
    }

    /// Layer `index`'s pixels as `composite` draws them, visible or not: with its effects, faded by
    /// its opacity and its groups'. Only the part on the canvas is kept, cropped to the pixels that
    /// aren't transparent; the image's `left` and `top` say where it goes. Copied there into a
    /// transparent canvas, it makes the composite when the layer is the only visible one. Layers
    /// count from 0 in the order they were added, as in `names`; a negative index counts from the
    /// last.
    fn layer_pixels(&self, py: Python<'_>, index: isize) -> PyResult<Image> {
        let count = self.document.names().len();
        let at = if index < 0 {
            count.checked_sub(index.unsigned_abs())
        } else {
            Some(index.unsigned_abs()).filter(|&i| i < count)
        };
        let Some(at) = at else {
            return Err(PyIndexError::new_err(format!(
                "no layer {index} in a document of {count} layers"
            )));
        };
        let document = &self.document;
        (py.detach(|| document.layer_pixels(at)))
            .map(Image)
            .map_err(error)
    }

    /// Writes the PSD file at `path`, with the layers composited on white as its merged image.
    /// Fails when the document has no layers or the file can't be written.
    fn save(&self, py: Python<'_>, path: std::path::PathBuf) -> PyResult<()> {
        let document = &self.document;
        py.detach(|| document.save(&path)).map_err(error)
    }

    /// Writes the PSD file at `path` minified: a white placeholder as the merged image, smaller
    /// and faster to write. Photoshop composites the layers when it opens the file; readers that
    /// only show the merged image show white.
    fn save_minified(&self, py: Python<'_>, path: std::path::PathBuf) -> PyResult<()> {
        let document = &self.document;
        py.detach(|| document.save_minified(&path)).map_err(error)
    }

    fn __repr__(&self) -> String {
        let canvas = self.document.canvas();
        let layers = self.document.names().len();
        format!(
            "Document({}x{}, {layers} layers)",
            canvas.width, canvas.height
        )
    }
}

impl Document {
    /// Adds `layer`, kept or rasterized.
    fn push(&mut self, py: Python<'_>, layer: &Bound<'_, PyAny>, rasterize: bool) -> PyResult<()> {
        let layer = convert::layer(layer)?;
        let text = match &layer.content {
            sazba::Content::Text(t) => t.text(),
            _ => String::new(),
        };
        let document = &mut self.document;
        py.detach(|| match rasterize {
            true => document.add_rasterized(layer),
            false => document.add(layer),
        })
        .map_err(error)?;
        let first = self.characters.len();
        for warning in &self.document.warnings()[first..] {
            let found = warning.characters().to_vec();
            self.characters.push(offsets(&text, found));
        }
        // Last, as a filter can make a warning an exception.
        let category = py.get_type::<SazbaWarning>();
        for (warning, characters) in
            (self.document.warnings().iter().zip(&self.characters)).skip(first)
        {
            let message = CString::new(message(warning, characters))?;
            PyErr::warn(py, &category, &message, 1)?;
        }
        Ok(())
    }
}

/// The compiled part of the `sazba` package.
#[pymodule]
fn _core(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<Font>()?;
    m.add_class::<Instance>()?;
    m.add_class::<Path>()?;
    m.add_class::<Shape>()?;
    m.add_class::<HyphenationPatterns>()?;
    m.add_class::<Image>()?;
    m.add_class::<GroupId>()?;
    m.add_class::<Document>()?;
    m.add("FontError", m.py().get_type::<FontError>())?;
    m.add("SazbaWarning", m.py().get_type::<SazbaWarning>())?;
    let languages: Vec<&str> = sazba::Language::NAMES.iter().map(|(n, _)| *n).collect();
    m.add("LANGUAGES", languages)?;
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    Ok(())
}
