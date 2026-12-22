//! Photoshop-compatible text layout and rendering, with layered PSD export.
//!
//! A [`Text`] is spans of characters, each in a [`CharacterStyle`], and its paragraphs'
//! [`ParagraphStyle`]s, set in a [`Frame`]: from a point, in a box or a shape, or along a path.
//! A [`Layer`] places it, or an [`Image`], in a [`Document`], which is written as a PSD file whose
//! text stays editable in Photoshop:
//!
//! ```
//! # fn main() -> sazba::Result<()> {
//! # let directory = std::env::temp_dir();
//! # let output = directory.join(format!("sazba-{}.psd", std::process::id()));
//! use sazba::{
//!     Alignment, Canvas, CharacterStyle, Document, DropShadow, Effect, Font, Layer,
//!     ParagraphStyle, Text,
//! };
//!
//! let font = Font::from_file("tests/fonts/NotoSans-Regular.ttf")?;
//! let style = CharacterStyle {
//!     color: [40, 40, 40],
//!     tracking: 20,
//!     ..CharacterStyle::new(&font, 48.0)
//! };
//! let centered = ParagraphStyle {
//!     alignment: Alignment::Center,
//!     ..ParagraphStyle::default()
//! };
//! let text = Text::new("Hello", style).in_box(300.0, 200.0).paragraph(centered);
//!
//! let mut document = Document::new(Canvas::new(800, 600))?;
//! document.add(Layer {
//!     effects: vec![Effect::DropShadow(DropShadow::default())],
//!     ..Layer::text(text, (40.0, 80.0))
//! })?;
//! # let path = &output;
//! document.save(path)?;
//! # std::fs::remove_file(path)?;
//! # Ok(())
//! # }
//! ```
//!
//! A bad setting or a damaged font is refused with an [`Error`]. What the PSD can't keep as given
//! is listed in [`Document::warnings`].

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
pub use psd::{Canvas, Content, Document, Group, GroupId, Layer, Lock};
pub use render::{AntiAlias, Image};
pub use text::{Layout, LayoutLine, Text};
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
/// differently from Sazba, text Sazba had to interpret, or a font that lacks what its text needs.
/// The file is still written; the warning names the layer and says what happens. A document
/// collects them as its layers are added (see [`Document::warnings`]).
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
    /// Characters of layer `layer` that their font has no glyph for: each is drawn as the font's
    /// missing-glyph box (often an empty rectangle), as Photoshop draws it.
    MissingGlyphs {
        /// The layer's name.
        layer: String,
        /// Each character with its byte offset in the layer's text.
        characters: Vec<(usize, char)>,
    },
    /// Latin letters or digits of layer `layer` that their font gives no width: each is drawn
    /// where the next character starts, overlapping it, as Photoshop draws it. The font is likely
    /// broken.
    ZeroWidth {
        /// The layer's name.
        layer: String,
        /// Each character with its byte offset in the layer's text.
        characters: Vec<(usize, char)>,
    },
    /// Characters of vertical type layer `layer`, set upright, that their font gives no vertical
    /// advance though it has vertical metrics. Sazba gives each a one-em cell, as in a font
    /// without vertical metrics; Photoshop, once the text is edited, draws them on top of the
    /// next character.
    ZeroVerticalAdvance {
        /// The layer's name.
        layer: String,
        /// Each character with its byte offset in the layer's text.
        characters: Vec<(usize, char)>,
    },
    /// Type layer `layer`'s frame is too small for its text: the lines that don't fit in its box
    /// or shape (or, once a run in No Break fits no line, that run and the text after it), or the
    /// characters past its path's markers and the lines after the first, are hidden (Photoshop's
    /// overflow). Photoshop shows them again when the frame grows, all but a path's lines after
    /// the first.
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
                list(f, returns)
            }
            Warning::Unhyphenated { layer, language } => write!(
                f,
                "layer {layer:?}: no hyphenation patterns for {language:?}, whose words weren't \
                 hyphenated (set_hyphenation adds some)"
            ),
            Warning::MissingGlyphs { layer, characters } => {
                write!(f, "layer {layer:?}: characters the font has no glyph for:")?;
                list(f, characters)
            }
            Warning::ZeroWidth { layer, characters } => {
                write!(
                    f,
                    "layer {layer:?}: letters or digits the font gives no width:"
                )?;
                list(f, characters)
            }
            Warning::ZeroVerticalAdvance { layer, characters } => {
                write!(
                    f,
                    "layer {layer:?}: upright characters the font gives no vertical advance, \
                     which Photoshop stacks when the text is edited:"
                )?;
                list(f, characters)
            }
            Warning::Overflow { layer } => write!(
                f,
                "layer {layer:?}: the text's frame is too small for the text, whose end is hidden"
            ),
        }
    }
}

/// Writes each character with its byte offset: ` 'A' U+0041 at byte 0, U+000C at byte 1` (see
/// [`character_name`]).
fn list(f: &mut std::fmt::Formatter<'_>, characters: &[(usize, char)]) -> std::fmt::Result {
    for (i, &(at, c)) in characters.iter().enumerate() {
        let separator = if i == 0 { " " } else { ", " };
        write!(f, "{separator}{} at byte {at}", character_name(c))?;
    }
    Ok(())
}

/// A character as a warning names it: its code point, after the character in quotes unless it is
/// a control, a space or another character that draws nothing (`'A' U+0041`, `U+000C`).
pub fn character_name(c: char) -> String {
    let code = format!("U+{:04X}", u32::from(c));
    let blank = c.is_control()
        || c.is_whitespace()
        || matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2060}'..='\u{206f}' | '\u{feff}');
    match blank {
        true => code,
        false => format!("'{c}' {code}"),
    }
}

impl Warning {
    /// The characters the warning lists, each with its byte offset in the layer's text: empty
    /// for a warning that lists none.
    pub fn characters(&self) -> &[(usize, char)] {
        match self {
            Warning::AmbiguousReturns { returns: c, .. }
            | Warning::MissingGlyphs { characters: c, .. }
            | Warning::ZeroWidth { characters: c, .. }
            | Warning::ZeroVerticalAdvance { characters: c, .. } => c,
            _ => &[],
        }
    }

    /// The message without the list of characters, ending in a colon for a warning that lists
    /// some (see [`Warning::characters`]).
    pub fn headline(&self) -> String {
        let mut bare = self.clone();
        match &mut bare {
            Warning::AmbiguousReturns { returns: c, .. }
            | Warning::MissingGlyphs { characters: c, .. }
            | Warning::ZeroWidth { characters: c, .. }
            | Warning::ZeroVerticalAdvance { characters: c, .. } => c.clear(),
            _ => {}
        }
        bare.to_string()
    }
}

/// Specialized [`Result`] type for this crate.
pub type Result<T> = std::result::Result<T, Error>;
