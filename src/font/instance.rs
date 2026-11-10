//! A font at one point of its design space.
//!
//! A variable font is used at one location, an *instance*: what is shaped, measured and drawn is
//! the font with its axes set there. A static font has a single instance, its default.

use skrifa::MetadataProvider;
use skrifa::instance::{LocationRef, NormalizedCoord, Size};
use skrifa::raw::types::Tag;

use super::Font;

/// A [`Font`] at one location of its design space (see [`Font::instance`]).
///
/// Two instances are equal when they are the same font at the same location.
#[derive(Clone)]
pub struct Instance {
    font: Font,
    /// The shaper's view of the font at this location.
    shaper: harfrust::Font,
    /// The value of every axis, in user units and in the font's order.
    values: Vec<(String, f32)>,
    /// The location, one normalized value per axis; empty for the default location.
    coords: Vec<NormalizedCoord>,
}

impl Font {
    /// The font at its default location, where every axis has its default value.
    pub fn default_instance(&self) -> Instance {
        self.instance::<&str>(&[])
    }

    /// The font at a location of its design space: `values` are axis tags and values in user
    /// units (`[("wght", 700.0)]`).
    ///
    /// Each value is clamped to its axis range; an axis not given keeps its default. Ignored:
    /// a tag that isn't one of the font's axes or isn't a tag at all, a value that isn't finite,
    /// and every value but the last for a tag given more than once. A static font has one
    /// instance, whatever `values` are.
    pub fn instance<S: AsRef<str>>(&self, values: &[(S, f32)]) -> Instance {
        let settings: Vec<(Tag, f32)> = values
            .iter()
            .filter(|(_, value)| value.is_finite())
            .filter_map(|(tag, value)| Some((tag_of(tag.as_ref())?, *value)))
            .collect();
        let (values, coords) = match self.face() {
            Ok(face) => {
                let axes = face.axes();
                let values = axes
                    .iter()
                    .map(|axis| {
                        let value = settings
                            .iter()
                            .rev()
                            .find(|(tag, _)| *tag == axis.tag())
                            .map_or(axis.default_value(), |&(_, v)| {
                                v.clamp(axis.min_value(), axis.max_value())
                            });
                        (axis.tag().to_string(), value)
                    })
                    .collect();
                let location = axes.location(settings.iter().copied());
                (values, location.coords().to_vec())
            }
            // A loaded font's face always reads; if it didn't, the instance would be the default.
            Err(_) => (Vec::new(), Vec::new()),
        };
        // The default location is stored empty, so that it equals the instance of no values.
        let coords = if coords.iter().all(|c| *c == NormalizedCoord::ZERO) {
            Vec::new()
        } else {
            coords
        };
        let shaper = if coords.is_empty() {
            self.shaper().clone()
        } else {
            self.shaper()
                .instance_builder()
                .normalized_coords(coords.iter().copied())
                .build()
        };
        Instance {
            font: self.clone(),
            shaper,
            values,
            coords,
        }
    }
}

impl Instance {
    /// The font this is an instance of.
    pub fn font(&self) -> &Font {
        &self.font
    }

    /// The value of every axis, in user units and in the font's order; empty for a static font.
    pub fn values(&self) -> &[(String, f32)] {
        &self.values
    }

    /// The location as the readers take it, one normalized value per axis with `avar` applied;
    /// empty for the default location.
    pub(crate) fn coords(&self) -> &[NormalizedCoord] {
        &self.coords
    }

    /// The shaper's view of the font at this location.
    pub(crate) fn shaper(&self) -> &harfrust::Font {
        &self.shaper
    }

    /// Whether this is the font's default location.
    pub fn is_default(&self) -> bool {
        self.coords.is_empty()
    }

    /// The advance of the font's space (U+0020), in em; 0 when it has none.
    pub(crate) fn space_advance(&self) -> f32 {
        let Ok(face) = self.font.face() else {
            return 0.0;
        };
        let Some(id) = face.charmap().map(' ') else {
            return 0.0;
        };
        let advance = face
            .glyph_metrics(Size::unscaled(), LocationRef::new(&self.coords))
            .advance_width(id)
            .unwrap_or(0.0);
        advance / f32::from(self.font.units_per_em())
    }
}

impl std::fmt::Debug for Instance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Instance")
            .field("font", &self.font)
            .field("values", &self.values)
            .finish()
    }
}

impl PartialEq for Instance {
    fn eq(&self, other: &Instance) -> bool {
        self.font == other.font && self.coords == other.coords
    }
}

impl Eq for Instance {}

/// `s` as an OpenType tag: one to four printable ASCII characters, padded with spaces (`"wght"`,
/// `"ab"` is `"ab  "`); a space may only follow the others.
pub(crate) fn tag_of(s: &str) -> Option<Tag> {
    let bytes = s.as_bytes();
    if bytes.is_empty() || bytes.len() > 4 || !bytes.iter().all(|b| (0x20..=0x7E).contains(b)) {
        return None;
    }
    let mut tag = [b' '; 4];
    tag[..bytes.len()].copy_from_slice(bytes);
    let len = tag.iter().position(|&b| b == b' ').unwrap_or(4);
    if len == 0 || tag[len..].iter().any(|&b| b != b' ') {
        return None;
    }
    Some(Tag::new(&tag))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_are_one_to_four_printable_ascii_characters_padded_with_spaces() {
        assert_eq!(tag_of("wght"), Some(Tag::new(b"wght")));
        assert_eq!(tag_of("wgh"), Some(Tag::new(b"wgh ")));
        assert_eq!(tag_of("ab  "), Some(Tag::new(b"ab  ")));
        for bad in ["", "    ", " wgh", "w gh", "weight", "wéi", "wg\t"] {
            assert_eq!(tag_of(bad), None, "{bad:?}");
        }
    }
}
