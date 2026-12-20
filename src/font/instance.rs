//! A font at one point of its design space.
//!
//! A variable font is used at one location, an *instance*: what is shaped, measured and drawn is
//! the font with its axes set there. A static font has a single instance, its default.

use std::sync::{Arc, OnceLock};

use skrifa::MetadataProvider;
use skrifa::instance::{LocationRef, NormalizedCoord, Size};
use skrifa::raw::types::Tag;

use super::{Font, Metrics, postscript_name as checked_postscript_name, string};
use crate::{Error, Result};
use skrifa::string::StringId;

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
    /// The metrics at this location, once measured; shared by its clones, and by every instance
    /// at the font's default location.
    pub(super) metrics: Arc<OnceLock<Metrics>>,
}

impl Font {
    /// The font at its default location, where every axis has its default value.
    pub(crate) fn default_instance(&self) -> Instance {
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
        let metrics = if coords.is_empty() {
            self.inner.metrics.clone()
        } else {
            Arc::default()
        };
        Instance {
            font: self.clone(),
            shaper,
            values,
            coords,
            metrics,
        }
    }
}

impl Font {
    /// The font at the location of its named style `name` ("Black", "ExtraCondensed Thin"…), as
    /// font menus list them (see [`Font::named_instances`]). Fails when the font has no style of
    /// that name, listing those it has.
    pub fn named_instance(&self, name: &str) -> Result<Instance> {
        let named = self.named_instances();
        match named.iter().find(|n| n.name == name) {
            Some(n) => Ok(self.instance(&n.coords)),
            None => {
                let names: Vec<&str> = named.iter().map(|n| n.name.as_str()).collect();
                Err(Error::Invalid(if names.is_empty() {
                    format!(
                        "{} has no named styles: it isn't variable",
                        self.postscript_name()
                    )
                } else {
                    format!(
                        "{} has no style {name:?}, only {}",
                        self.postscript_name(),
                        names.join(", ")
                    )
                }))
            }
        }
    }
}

impl From<&Font> for Instance {
    /// The font at its default location, where every axis has its default value.
    fn from(font: &Font) -> Instance {
        font.default_instance()
    }
}

impl From<&Instance> for Instance {
    fn from(instance: &Instance) -> Instance {
        instance.clone()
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

    /// The PostScript name a PSD finds this instance by, as Photoshop names it: the font's own
    /// for a static font; for a variable font, a named instance's at its location (from `fvar`,
    /// or the variations prefix and the style name), the font's own at the default location, and
    /// elsewhere the prefix then each `STAT` design axis's value and tag, `fvar` axes with three
    /// decimals (`NotoSans_450.000wght_81.000wdth_0ital`). The location itself is written apart
    /// (see [`Instance::values`]); Photoshop finds the font by the name and the location by the
    /// values. Fails when the name isn't one a PSD can store.
    pub(crate) fn postscript_name(&self) -> Result<String> {
        if self.values.is_empty() {
            return Ok(self.font.postscript_name().to_string());
        }
        let face = self.font.face()?;
        let here = |coords: &mut dyn Iterator<Item = f32>| {
            coords
                .zip(&self.values)
                .all(|(c, (_, v))| (c - v).abs() < 1e-3)
        };
        let prefix = || {
            string(&face, StringId::VARIATIONS_POSTSCRIPT_NAME_PREFIX).unwrap_or_else(|| {
                let family = self.font.family();
                family.chars().filter(char::is_ascii_alphanumeric).collect()
            })
        };
        if let Some(named) = face
            .named_instances()
            .iter()
            .find(|n| here(&mut n.user_coords()))
        {
            let name = match named.postscript_name_id().and_then(|id| string(&face, id)) {
                Some(name) => name,
                None => {
                    let style = string(&face, named.subfamily_name_id()).unwrap_or_default();
                    let style: String = style.chars().filter(char::is_ascii_alphanumeric).collect();
                    format!("{}-{style}", prefix())
                }
            };
            return checked_postscript_name(Some(name));
        }
        if self.is_default() {
            return Ok(self.font.postscript_name().to_string());
        }
        let mut name = prefix();
        for (tag, value) in stat_axes(&face, &self.values) {
            match self.values.iter().find(|(t, _)| *t == tag) {
                Some((_, v)) => name.push_str(&format!("_{v:.3}{tag}")),
                None => name.push_str(&format!("_{value}{tag}")),
            }
        }
        checked_postscript_name(Some(name))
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

    /// The font's tatweel (U+0640, the Arabic stroke that lengthens a join): its glyph and its
    /// advance, in em; `None` when it has none.
    pub(crate) fn tatweel(&self) -> Option<(u32, f32)> {
        let face = self.font.face().ok()?;
        let id = face.charmap().map('\u{640}')?;
        let advance = face
            .glyph_metrics(Size::unscaled(), LocationRef::new(&self.coords))
            .advance_width(id)?;
        Some((id.to_u32(), advance / f32::from(self.font.units_per_em())))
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

/// The font's `STAT` design axes in their naming order, each with its tag and its value in the
/// font: the first axis value `STAT` gives it, or 0 (an axis `fvar` has takes its location's
/// value instead). Without `STAT`, the `fvar` axes of `values`.
fn stat_axes(face: &skrifa::FontRef, values: &[(String, f32)]) -> Vec<(String, f32)> {
    use skrifa::raw::TableProvider;
    use skrifa::raw::tables::stat::AxisValue;
    let fvar = || values.iter().map(|(t, _)| (t.clone(), 0.0)).collect();
    let Ok(stat) = face.stat() else {
        return fvar();
    };
    let Ok(axes) = stat.design_axes() else {
        return fvar();
    };
    let mut axes: Vec<(u16, usize, String)> = axes
        .iter()
        .enumerate()
        .map(|(i, a)| (a.axis_ordering(), i, a.axis_tag().to_string()))
        .collect();
    axes.sort();
    let records: Vec<(u16, f32)> = stat
        .offset_to_axis_values()
        .and_then(|v| v.ok())
        .map(|v| {
            v.axis_values()
                .iter()
                .filter_map(|v| match v.ok()? {
                    AxisValue::Format1(v) => Some((v.axis_index(), v.value().to_f32())),
                    AxisValue::Format2(v) => Some((v.axis_index(), v.nominal_value().to_f32())),
                    AxisValue::Format3(v) => Some((v.axis_index(), v.value().to_f32())),
                    AxisValue::Format4(_) => None,
                })
                .collect()
        })
        .unwrap_or_default();
    axes.into_iter()
        .map(|(_, i, tag)| {
            let value = records
                .iter()
                .find(|(index, _)| usize::from(*index) == i)
                .map_or(0.0, |&(_, v)| v);
            (tag, value)
        })
        .collect()
}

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
