//! Sazba: text rendering from OpenType/TrueType fonts with PSD export (Photoshop-compatible).
//!
//! Every module is private; what a user names is re-exported at the crate root.

mod curves;
mod font;
mod layout;
mod psd;
mod render;

pub use font::{Axis, Font, Instance, Metrics, MetricsSource, NamedInstance, OutlineKind};
pub use layout::{CharStyle, Glyph, Span, shape};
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

/// Specialized [`Result`] type for this crate.
pub type Result<T> = std::result::Result<T, Error>;
