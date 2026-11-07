//! Sazba: text rendering from OpenType/TrueType fonts with PSD export (Photoshop-compatible).
//!
//! Every module is private; what a user names is re-exported at the crate root.

mod curves;
mod font;
mod layout;
mod psd;
mod render;

pub use font::{Axis, Font, Instance, Metrics, MetricsSource, NamedInstance, OutlineKind};
pub use layout::{Caps, CharStyle, Glyph, Position, Span, shape};
pub use psd::{Content, Document, Layer, PointType};
pub use render::{Image, Mask, render};

/// All possible errors.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The font data could not be read, or the font is damaged or implausible.
    Font(String),
    /// A parameter or input buffer is invalid.
    Invalid(String),
    /// Reading a font or writing a file failed.
    Io(std::io::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Font(m) => write!(f, "font error: {m}"),
            Error::Invalid(m) => write!(f, "invalid input: {m}"),
            Error::Io(e) => write!(f, "I/O error: {e}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

/// A setting written to a PSD that Photoshop treats differently from Sazba. The file is still
/// written; the warning names the layer and says what Photoshop does with the setting. A
/// document collects them as its layers are added (see [`Document::warnings`]).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Warning {
    /// Faux bold or faux italic in a variable font, in type layer `layer`. Sazba draws them;
    /// Photoshop doesn't apply them to a variable font, and draws the text without them once it
    /// is edited.
    FauxStyleInVariableFont {
        /// The layer's name.
        layer: String,
    },
}

impl std::fmt::Display for Warning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Warning::FauxStyleInVariableFont { layer } => write!(
                f,
                "layer {layer:?}: faux bold or italic in a variable font, which Photoshop \
                 doesn't apply: the text loses it when edited in Photoshop"
            ),
        }
    }
}

/// Specialized [`Result`] type for this crate.
pub type Result<T> = std::result::Result<T, Error>;
