//! Sazba: text rendering from OpenType/TrueType fonts with PSD export (Photoshop-compatible).
//!
//! Every module is private; what a user names is re-exported at the crate root.

mod curves;
mod effects;
mod font;
mod layout;
mod psd;
mod render;
mod text;
mod units;
mod warp;

pub use effects::{
    BlendMode, Contour, ContourPoint, DropShadow, Effect, GlobalLight, GlowTechnique, OuterGlow,
    Stroke, StrokePosition,
};
pub use font::{Axis, Font, Instance, Metrics, MetricsSource, NamedInstance, OutlineKind};
pub use layout::{
    Alignment, Burasagari, Caps, CharacterAlignment, CharacterStyle, Composer, Digits, Direction,
    FirstBaseline, FirstBaselineMode, Frame, Hyphenation, HyphenationPatterns, JapaneseForms,
    KashidaWidth, Kerning, Kinsoku, KinsokuOrder, Language, LeadingType, Mojikumi, Orientation,
    ParagraphStyle, Path, Position, Shape, Span, ambiguous_return, hard_return, soft_return,
};
pub use psd::{Canvas, Content, Document, Layer, Lock};
pub use render::{AntiAlias, Image};
pub use text::Text;
pub use units::Unit;
pub use warp::{Warp, WarpStyle};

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

/// Something in a layer that the PSD doesn't keep as given: a setting Photoshop treats
/// differently from Sazba, or text Sazba had to interpret. The file is still written; the warning
/// names the layer and says what happens. A document collects them as its layers are added (see
/// [`Document::warnings`]).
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
    /// Characters in type layer `layer` that break text without saying whether as a hard or a
    /// soft return ([`ambiguous_return`]). Sazba takes each as a hard return, and writes it as
    /// one.
    AmbiguousReturns {
        /// The layer's name.
        layer: String,
        /// Each character with its byte offset in the layer's text.
        returns: Vec<(usize, char)>,
    },
    /// Words of type layer `layer` in `language` would have been hyphenated, but the document
    /// has no hyphenation patterns for that language (see [`Document::set_hyphenation`]): they
    /// weren't, and Photoshop, which has them, may break the lines elsewhere.
    Unhyphenated {
        /// The layer's name.
        layer: String,
        /// The words' language.
        language: Language,
    },
    /// Type layer `layer`'s frame is too small for its text: the lines that don't fit in its box
    /// or shape, or the characters past its path's markers and the lines after the first, are
    /// hidden (Photoshop's overflow). Photoshop shows them again when the frame grows, all but a
    /// path's lines after the first.
    Overflow {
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
            Warning::AmbiguousReturns { layer, returns } => {
                write!(
                    f,
                    "layer {layer:?}: characters that don't say whether they end a paragraph or \
                     only a line, written as paragraph ends:"
                )?;
                for (i, (at, c)) in returns.iter().enumerate() {
                    let separator = if i == 0 { " " } else { ", " };
                    write!(f, "{separator}U+{:04X} at byte {at}", u32::from(*c))?;
                }
                Ok(())
            }
            Warning::Unhyphenated { layer, language } => write!(
                f,
                "layer {layer:?}: no hyphenation patterns for {language:?}, whose words weren't \
                 hyphenated (see Document::set_hyphenation)"
            ),
            Warning::Overflow { layer } => write!(
                f,
                "layer {layer:?}: the text's frame is too small for the text, whose end is hidden"
            ),
        }
    }
}

/// Specialized [`Result`] type for this crate.
pub type Result<T> = std::result::Result<T, Error>;
