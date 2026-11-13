//! Shaping: the glyphs that draw text, and where each one goes.
//!
//! The text is shaped whole, as one line, by HarfRust (the Rust port of HarfBuzz): characters
//! become glyphs through the font's `cmap`, then its `GSUB` substitutions (ligatures, contextual
//! forms, Arabic joining) and `GPOS` positions (kerning, mark placement) apply. One script and one
//! direction are used for all of it: the script of its first character that has one, and that
//! script's direction (left to right when no character has a script).

use crate::{Error, Instance, Language, Result, font::tag_of};

/// A glyph placed by shaping. Distances are in em (multiply by the type size in pixels), `y`
/// upward.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glyph {
    /// The glyph's index in the font; 0, `.notdef`, for a character the font doesn't map.
    pub id: u32,
    /// The byte offset in the text of the first character the glyph draws:
    /// the glyphs of a ligature share it, as do a letter and the marks placed on it.
    pub cluster: usize,
    /// How far the pen moves after the glyph.
    pub advance: f32,
    /// How far the glyph is drawn from the pen, across.
    pub x_offset: f32,
    /// How far the glyph is drawn from the pen, up.
    pub y_offset: f32,
}

/// Shapes `text` as one line with `instance`, the font at its location, in `language`: its glyphs
/// in the order they are drawn, left to right (right-to-left text's last character first). The
/// language picks the font's forms for it (`locl`).
///
/// `features` turns OpenType features on or off for the whole text: a tag and a value,
/// 1 on and 0 off, or an alternate's number (`[("liga", 0), ("ss01", 1)]`).
/// Those the shaper applies by default (`kern`, `liga`, the forms of the script…) stay on unless
/// given 0. A tag that isn't one is ignored, and so is a feature the font doesn't have.
pub fn shape<S: AsRef<str>>(
    instance: &Instance,
    text: &str,
    features: &[(S, u32)],
    language: Language,
) -> Result<Vec<Glyph>> {
    let features: Vec<harfrust::Feature> = features
        .iter()
        .filter_map(|(tag, value)| Some(harfrust::Feature::new(tag_of(tag.as_ref())?, *value, ..)))
        .collect();
    let mut buffer = harfrust::Buffer::new();
    buffer.push_str(text);
    buffer.set_language(language.tag().parse().ok());
    buffer.guess_segment_properties();
    let shaper = harfrust::ShaperFont::new(instance.shaper());
    harfrust::shape(
        &shaper,
        &mut buffer,
        harfrust::ShapeOptions::new().features(&features),
    )
    .map_err(|e| Error::Invalid(format!("the text can't be shaped: {e}")))?;
    let em = |units: i32| units as f32 / f32::from(instance.font().units_per_em());
    Ok(buffer
        .glyph_infos()
        .iter()
        .zip(buffer.glyph_positions())
        .map(|(info, position)| Glyph {
            id: info.glyph_id,
            cluster: info.cluster as usize,
            advance: em(position.x_advance),
            x_offset: em(position.x_offset),
            y_offset: em(position.y_offset),
        })
        .collect())
}
