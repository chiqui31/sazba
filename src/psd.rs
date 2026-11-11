//! A layered RGB document written as an 8-bit PSD, the format of Adobe's *Photoshop File Formats
//! Specification*: raster layers, and the merged image of them all.
//!
//! A PSD file is, in order:
//! * **the header**: the signature `8BPS`, version 1, channels, canvas size, 8 bits, RGB;
//! * **color mode data**: none for RGB;
//! * **image resources**: the resolution, the global light and the version info;
//! * **layer and mask information**: a record per layer, bottom to top (its box, channels,
//!   opacity, flags, name, and its type and effects when it has them), then each layer's
//!   channels: transparency, red, green and blue;
//! * **the merged image**: the layers composited on the canvas, which Photoshop shows as the file
//!   opens and other readers (previews, file browsers) show instead of the layers.
//!
//! Pixels are stored in RLE (PackBits, row by row).

mod descriptor;
mod engine_data;
mod lfx2;
mod props;
mod text;
mod txt2;
mod write;

use crate::effects::{self, Effect, GlobalLight, linear_to_srgb, srgb_to_linear};
use crate::layout::written;
use crate::{Error, Image, Result, Warning};
pub use text::PointType;
use text::{Typeset, typeset};
use txt2::txt2;
use write::{Out, rle};

/// The largest width or height of a canvas or a layer: PSD's limit (beyond it, Photoshop writes
/// the PSB format).
const MAX_SIDE: u32 = 30_000;

/// The largest canvas, in pixels: 256 megapixels, a safety limit.
const MAX_CANVAS_PIXELS: u64 = 256 << 20;

/// The longest layer name, in characters: Photoshop's.
const MAX_NAME_CHARS: usize = 255;

/// The most layers a document holds: a PSD stores their count in 16 bits.
const MAX_LAYERS: usize = i16::MAX as usize;

/// The resolution written, in pixels per inch: Photoshop's default for screen documents.
const DPI: u32 = 72;

/// Photoshop's text gamma ("Blend Text Colors Using Gamma", 1.45): type is mixed with what is
/// under it in linear light raised to 1 / 1.45, so its anti-aliased edges blend as Photoshop
/// blends them (lighter over dark than a mix of the stored values).
const TEXT_GAMMA: f32 = 1.45;

/// What a layer holds.
#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    /// Pixels, at their position on the canvas; they may reach past it.
    Raster(Image),
    /// Point type: Photoshop draws it from the file's pixels, and sets it again when it is
    /// edited.
    PointType(PointType),
}

/// A layer: its content, a name, an opacity, a visibility and effects.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    /// The name in the Layers panel.
    pub name: String,
    /// What the layer holds.
    pub content: Content,
    /// From 0, transparent, to 1, as opaque as the pixels are.
    pub opacity: f32,
    /// Whether the layer is shown (the eye in the Layers panel); a hidden layer is kept but not
    /// in the merged image.
    pub visible: bool,
    /// The layer's effects (its Layer Style), drawn from its alpha in the merged image and written
    /// for Photoshop to draw (see [`Effect`]).
    pub effects: Vec<Effect>,
}

impl Layer {
    /// A visible, fully opaque raster layer of `image`.
    pub fn new(name: impl Into<String>, image: Image) -> Layer {
        Layer {
            name: name.into(),
            content: Content::Raster(image),
            opacity: 1.0,
            visible: true,
            effects: Vec::new(),
        }
    }

    /// A visible, fully opaque type layer, named by its text as Photoshop names one, with a
    /// space for each return.
    pub fn point_type(text: PointType) -> Layer {
        let name = written(&text.spans)
            .iter()
            .map(|w| {
                if matches!(w.c, '\r' | '\u{3}') {
                    ' '
                } else {
                    w.c
                }
            })
            .collect();
        Layer {
            name,
            content: Content::PointType(text),
            opacity: 1.0,
            visible: true,
            effects: Vec::new(),
        }
    }
}

/// A layer as written: a type layer set and drawn.
#[derive(Clone, Debug)]
enum Drawn {
    Raster,
    Type(Typeset),
}

/// A document: a transparent canvas and layers, stacked in the order they are added, the first
/// at the bottom.
#[derive(Clone, Debug)]
pub struct Document {
    width: u32,
    height: u32,
    layers: Vec<Layer>,
    /// Each layer as written, in the same order.
    drawn: Vec<Drawn>,
    warnings: Vec<Warning>,
    global_light: GlobalLight,
}

impl Document {
    /// An empty, transparent canvas of `width` × `height` pixels.
    ///
    /// Fails when a side is 0 or over 30,000 pixels (PSD's limit), or the canvas is over 256
    /// megapixels.
    pub fn new(width: u32, height: u32) -> Result<Document> {
        if !(1..=MAX_SIDE).contains(&width) || !(1..=MAX_SIDE).contains(&height) {
            return Err(Error::Invalid(format!(
                "a canvas of {width} × {height} pixels: each side must be 1 to {MAX_SIDE}"
            )));
        }
        if u64::from(width) * u64::from(height) > MAX_CANVAS_PIXELS {
            return Err(Error::Invalid(format!(
                "a canvas of {width} × {height} pixels is over the 256-megapixel limit"
            )));
        }
        Ok(Document {
            width,
            height,
            layers: Vec::new(),
            drawn: Vec::new(),
            warnings: Vec::new(),
            global_light: GlobalLight::default(),
        })
    }

    /// The canvas width, in pixels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// The canvas height, in pixels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// The layers, bottom to top.
    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }

    /// The light that effects using the global light take their angle from: 120° and 30° unless
    /// set.
    pub fn global_light(&self) -> GlobalLight {
        self.global_light
    }

    /// Sets the global light (see [`Document::global_light`]). Fails when its angle isn't finite
    /// or its altitude isn't 0 to 90 degrees.
    pub fn set_global_light(&mut self, light: GlobalLight) -> Result<()> {
        light.check()?;
        self.global_light = light;
        Ok(())
    }

    /// The warnings raised by the layers added so far, in the order they were added (see
    /// [`Warning`]).
    pub fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    /// Adds `layer` on top of the others. Point type is set and drawn here, so that a layer
    /// that can't be written is refused now, not when the file is.
    ///
    /// Fails when its opacity isn't from 0 to 1, its name is over 255 characters, the document
    /// already holds 32,767 layers, an effect is out of Photoshop's ranges (see [`Effect`]), or
    /// its content can't be written: an image whose pixels aren't `4 × width × height` values,
    /// over 30,000 pixels a side or reaching past ±2³¹, or point type that [`PointType`]
    /// refuses.
    pub fn add(&mut self, layer: Layer) -> Result<()> {
        let name = &layer.name;
        if !(0.0..=1.0).contains(&layer.opacity) {
            return Err(Error::Invalid(format!(
                "layer {name:?}: the opacity must be from 0 to 1, not {}",
                layer.opacity
            )));
        }
        if name.chars().count() > MAX_NAME_CHARS {
            return Err(Error::Invalid(format!(
                "layer {name:?}: the name is over {MAX_NAME_CHARS} characters"
            )));
        }
        if self.layers.len() >= MAX_LAYERS {
            return Err(Error::Invalid(format!(
                "a document holds at most {MAX_LAYERS} layers"
            )));
        }
        effects::check(&layer.effects).map_err(|e| match e {
            Error::Invalid(m) => Error::Invalid(format!("layer {name:?}: {m}")),
            e => e,
        })?;
        let drawn = match &layer.content {
            Content::Raster(image) => {
                check_image(name, image)?;
                Drawn::Raster
            }
            Content::PointType(t) => {
                let index = self
                    .drawn
                    .iter()
                    .filter(|d| matches!(d, Drawn::Type(_)))
                    .count();
                let set = typeset(t, index as i32).map_err(|e| match e {
                    Error::Font(m) => Error::Font(format!("layer {name:?}: {m}")),
                    Error::Invalid(m) => Error::Invalid(format!("layer {name:?}: {m}")),
                    e => e,
                })?;
                check_image(name, &set.image)?;
                if set.faux_in_variable_font {
                    self.warnings.push(Warning::FauxStyleInVariableFont {
                        layer: name.clone(),
                    });
                }
                let returns = t.ambiguous_returns();
                if !returns.is_empty() {
                    self.warnings.push(Warning::AmbiguousReturns {
                        layer: name.clone(),
                        returns,
                    });
                }
                Drawn::Type(set)
            }
        };
        self.layers.push(layer);
        self.drawn.push(drawn);
        Ok(())
    }

    /// The pixels of layer `i`.
    fn image(&self, i: usize) -> Option<&Image> {
        match (self.layers.get(i).map(|l| &l.content), self.drawn.get(i)) {
            (Some(Content::Raster(image)), _) => Some(image),
            (_, Some(Drawn::Type(set))) => Some(&set.image),
            _ => None,
        }
    }

    /// The merged image: the visible layers composited bottom to top on the transparent canvas,
    /// each over those below it as its opacity and alpha say ("normal" blending), with its
    /// effects. Fails when a layer's effects would be computed over more than 64 megapixels.
    pub fn composite(&self) -> Result<Image> {
        let len = self.width as usize * self.height as usize * 4;
        let mut pixels = Vec::new();
        pixels
            .try_reserve_exact(len)
            .map_err(|_| Error::Invalid(format!("not enough memory for a {len}-byte image")))?;
        pixels.resize(len, 0);
        let mut merged = Image {
            left: 0,
            top: 0,
            width: self.width,
            height: self.height,
            pixels,
        };
        for (i, layer) in self.layers.iter().enumerate() {
            let Some(image) = self
                .image(i)
                .filter(|_| layer.visible && layer.opacity > 0.0)
            else {
                continue;
            };
            let gamma = match layer.content {
                Content::PointType(_) => TEXT_GAMMA,
                Content::Raster(_) => 1.0,
            };
            if layer.effects.iter().any(Effect::enabled) {
                effects::render::draw(
                    image,
                    &layer.effects,
                    &self.global_light,
                    layer.opacity,
                    gamma,
                    &mut merged,
                )?;
            } else {
                self.draw(&mut merged.pixels, image, layer.opacity, gamma);
            }
        }
        Ok(merged)
    }

    /// Composites `image` over `canvas`, the part on the canvas, mixing colors with `gamma`
    /// (see [`over`]).
    fn draw(&self, canvas: &mut [u8], image: &Image, opacity: f32, gamma: f32) {
        let (cw, ch) = (i64::from(self.width), i64::from(self.height));
        let (left, top) = (i64::from(image.left), i64::from(image.top));
        let (iw, ih) = (i64::from(image.width), i64::from(image.height));
        for y in top.max(0)..(top + ih).min(ch) {
            for x in left.max(0)..(left + iw).min(cw) {
                let from = ((y - top) * iw + (x - left)) as usize * 4;
                let to = (y * cw + x) as usize * 4;
                if let (Some(s), Some(d)) =
                    (image.pixels.get(from..from + 4), canvas.get_mut(to..to + 4))
                {
                    over(d, s, opacity, gamma);
                }
            }
        }
    }

    /// The PSD file.
    pub fn to_psd(&self) -> Result<Vec<u8>> {
        let merged = self.composite()?;
        // The merged image keeps its transparency when it has some, as a fourth channel.
        let alpha = !self.layers.is_empty() && merged.pixels.chunks_exact(4).any(|p| p[3] != 255);
        let channels: u16 = if alpha { 4 } else { 3 };

        let mut out = Out::default();
        out.bytes(b"8BPS");
        out.u16(1);
        out.zeros(6);
        out.u16(channels);
        out.u32(self.height);
        out.u32(self.width);
        out.u16(8);
        out.u16(3); // RGB
        out.u32(0); // no color mode data

        let resources = out.begin_len();
        resource(&mut out, 1005, &resolution_info());
        // The global light's angle and altitude, whole degrees.
        let light = self.global_light;
        let degrees = |v: f32| (v.round() as i32).to_be_bytes();
        resource(&mut out, 1037, &degrees(effects::wrapped(light.angle)));
        resource(&mut out, 1049, &degrees(light.altitude));
        resource(&mut out, 1057, &version_info());
        out.end_len(resources)?;

        let section = out.begin_len();
        if self.layers.is_empty() {
            out.u32(0); // an empty layer info
        } else {
            self.layer_info(&mut out, alpha)?;
        }
        out.u32(0); // no global layer mask
        // The text engine document of every type layer, in the order of their `TextIndex`.
        let texts: Vec<&PointType> = self
            .layers
            .iter()
            .filter_map(|l| match &l.content {
                Content::PointType(t) => Some(t),
                Content::Raster(_) => None,
            })
            .collect();
        if let Some(block) = txt2(&texts)? {
            out.bytes(b"8BIMTxt2");
            out.u32(u32::try_from(block.len()).map_err(|_| {
                Error::Invalid("the type layers' text is too long for a PSD".into())
            })?);
            out.bytes(&block);
        }
        out.end_len(section)?;

        // The merged image's channels, its color against white where it isn't opaque (an empty
        // document is white); RLE, every row count first, then every row.
        out.u16(1);
        let width = self.width as usize;
        let mut planes = Vec::new();
        for c in 0..usize::from(channels) {
            let plane: Vec<u8> = merged
                .pixels
                .chunks_exact(4)
                .map(|p| {
                    if c == 3 {
                        return p[3];
                    }
                    let (v, a) = (u32::from(p[c]), u32::from(p[3]));
                    ((v * a + 255 * (255 - a) + 127) / 255) as u8
                })
                .collect();
            planes.push(rle(&plane, width)?);
        }
        for (counts, _) in &planes {
            out.bytes(counts);
        }
        for (_, rows) in &planes {
            out.bytes(rows);
        }
        Ok(out.into_inner())
    }

    /// Writes the PSD file at `path`.
    pub fn save(&self, path: impl AsRef<std::path::Path>) -> Result<()> {
        std::fs::write(path, self.to_psd()?)?;
        Ok(())
    }

    /// The layer info: the layer count, each layer's record, then each layer's channels. A
    /// negative count says the merged image's fourth channel is its transparency.
    fn layer_info(&self, out: &mut Out, alpha: bool) -> Result<()> {
        let info = out.begin_len();
        let count = self.layers.len() as i16;
        out.i16(if alpha { -count } else { count });
        let mut channels = Vec::new();
        let empty = Image::default();
        for (i, layer) in self.layers.iter().enumerate() {
            let image = self.image(i).unwrap_or(&empty);
            // Transparency (-1), red (0), green (1) and blue (2); an empty image has none.
            let data = if image.pixels.is_empty() {
                vec![None; 4]
            } else {
                [3, 0, 1, 2]
                    .iter()
                    .map(|&c| {
                        let plane: Vec<u8> =
                            image.pixels.iter().skip(c).step_by(4).copied().collect();
                        rle(&plane, image.width as usize).map(Some)
                    })
                    .collect::<Result<Vec<_>>>()?
            };
            out.i32(image.top);
            out.i32(image.left);
            out.i32(image.top.saturating_add_unsigned(image.height));
            out.i32(image.left.saturating_add_unsigned(image.width));
            out.u16(4);
            for (id, plane) in [-1i16, 0, 1, 2].iter().zip(&data) {
                out.i16(*id);
                let len = plane.as_ref().map_or(0, |(c, r)| c.len() + r.len());
                let len = u32::try_from(len + 2).map_err(|_| {
                    Error::Invalid(format!("layer {:?} is too large for a PSD", layer.name))
                })?;
                out.u32(len);
            }
            out.bytes(b"8BIMnorm");
            out.u8((layer.opacity * 255.0).round() as u8);
            out.u8(0); // not clipped
            out.u8(if layer.visible { 0 } else { 0x02 });
            out.u8(0);
            let extra = out.begin_len();
            out.u32(0); // no layer mask
            // Blending ranges, gray then red, green and blue: blending throughout.
            out.u32(32);
            for _ in 0..4 {
                out.bytes(&[0, 0, 255, 255, 0, 0, 255, 255]);
            }
            // The name in a Pascal string of ASCII, padded to 4 bytes; the full name in `luni`.
            let ascii: Vec<u8> = layer
                .name
                .chars()
                .map(|c| {
                    if c.is_ascii_graphic() || c == ' ' {
                        c as u8
                    } else {
                        b'?'
                    }
                })
                .take(255)
                .collect();
            let start = out.len();
            out.u8(ascii.len() as u8);
            out.bytes(&ascii);
            out.pad_from(start, 4);
            block(out, b"luni", &unicode_name(&layer.name));
            block(out, b"lyid", &(i as u32 + 1).to_be_bytes());
            if let Some(Drawn::Type(set)) = self.drawn.get(i) {
                block(out, b"TySh", &set.tysh);
            }
            if let Some(fx) = lfx2::lfx2(&layer.effects) {
                block(out, b"lfx2", &fx);
            }
            out.end_len(extra)?;
            channels.push(data);
        }
        for plane in channels.iter().flatten() {
            match plane {
                Some((counts, rows)) => {
                    out.u16(1);
                    out.bytes(counts);
                    out.bytes(rows);
                }
                None => out.u16(0),
            }
        }
        out.pad_from(info, 4);
        out.end_len(info)
    }
}

/// `src` over `dst`, straight RGBA, `src`'s alpha scaled by `opacity`. With a `gamma` other than
/// 1, the colors are mixed in linear light raised to 1 / `gamma` (see [`TEXT_GAMMA`]).
fn over(dst: &mut [u8], src: &[u8], opacity: f32, gamma: f32) {
    let unit = |v: u8| f32::from(v) / 255.0;
    let sa = unit(src[3]) * opacity;
    if sa <= 0.0 {
        return;
    }
    let da = unit(dst[3]);
    let a = sa + da * (1.0 - sa);
    let encode = |v: f32| {
        if gamma == 1.0 {
            v
        } else {
            srgb_to_linear(v).powf(1.0 / gamma)
        }
    };
    let decode = |v: f32| {
        if gamma == 1.0 {
            v
        } else {
            linear_to_srgb(v.max(0.0).powf(gamma))
        }
    };
    for c in 0..3 {
        let mixed = (encode(unit(src[c])) * sa + encode(unit(dst[c])) * da * (1.0 - sa)) / a;
        dst[c] = (decode(mixed).clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    dst[3] = (a * 255.0).round() as u8;
}

/// Checks that `image` can be written as layer `name`'s pixels: `4 × width × height` values, at
/// most 30,000 pixels a side, its box within ±2³¹.
fn check_image(name: &str, image: &Image) -> Result<()> {
    let (w, h) = (image.width, image.height);
    if usize::try_from(u64::from(w) * u64::from(h) * 4).ok() != Some(image.pixels.len()) {
        return Err(Error::Invalid(format!(
            "layer {name:?}: {} values for a {w} × {h} image, not 4 per pixel",
            image.pixels.len()
        )));
    }
    if w > MAX_SIDE || h > MAX_SIDE {
        return Err(Error::Invalid(format!(
            "layer {name:?}: {w} × {h} pixels, over PSD's {MAX_SIDE} a side"
        )));
    }
    if image.left.checked_add_unsigned(w).is_none() || image.top.checked_add_unsigned(h).is_none() {
        return Err(Error::Invalid(format!(
            "layer {name:?}: its image reaches too far from the canvas"
        )));
    }
    Ok(())
}

/// An image resource: signature, id, an empty name, then the data's length and the data, padded
/// to an even length.
fn resource(out: &mut Out, id: u16, data: &[u8]) {
    out.bytes(b"8BIM");
    out.u16(id);
    out.u16(0);
    out.u32(data.len() as u32);
    out.bytes(data);
    if data.len() % 2 == 1 {
        out.u8(0);
    }
}

/// A layer's additional information block: signature, key, length and data, padded to 4 bytes.
/// The padding is counted in the length, as Photoshop writes it: readers that skip exactly the
/// length (Photopea) land on the next block.
fn block(out: &mut Out, key: &[u8; 4], data: &[u8]) {
    let pad = (4 - data.len() % 4) % 4;
    out.bytes(b"8BIM");
    out.bytes(key);
    out.u32((data.len() + pad) as u32);
    out.bytes(data);
    out.zeros(pad);
}

/// A layer's `luni` block: its name in UTF-16, after the number of code units.
fn unicode_name(name: &str) -> Vec<u8> {
    let units: Vec<u16> = name.encode_utf16().collect();
    let mut out = Out::default();
    out.u32(units.len() as u32);
    units.iter().for_each(|&u| out.u16(u));
    out.into_inner()
}

/// Resource 1005: the resolution, across and down, in pixels per inch (16.16 fixed point), shown
/// in inches.
fn resolution_info() -> Vec<u8> {
    let mut out = Out::default();
    for _ in 0..2 {
        out.u32(DPI << 16);
        out.u16(1); // pixels per inch
        out.u16(1); // shown in inches
    }
    out.into_inner()
}

/// Resource 1057: version 1, the merged image is real (readers may show it), the writer and
/// reader names, file version 1.
fn version_info() -> Vec<u8> {
    let mut out = Out::default();
    out.u32(1);
    out.u8(1);
    for name in ["Sazba", "Sazba"] {
        let units: Vec<u16> = name.encode_utf16().collect();
        out.u32(units.len() as u32);
        units.iter().for_each(|&u| out.u16(u));
    }
    out.u32(1);
    out.into_inner()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layer_is_composited_over_the_layers_below() {
        // Half-opaque red over opaque blue: half and half, opaque.
        let mut d = [0, 0, 255, 255];
        over(&mut d, &[255, 0, 0, 255], 0.5, 1.0);
        assert_eq!(d, [128, 0, 128, 255]);
        // Over nothing, the color is kept and the alpha scaled.
        let mut d = [0, 0, 0, 0];
        over(&mut d, &[10, 20, 30, 200], 0.5, 1.0);
        assert_eq!(d, [10, 20, 30, 100]);
        // Nothing over something leaves it.
        let mut d = [1, 2, 3, 4];
        over(&mut d, &[255, 255, 255, 0], 1.0, 1.0);
        assert_eq!(d, [1, 2, 3, 4]);
    }

    #[test]
    fn type_edges_blend_lighter_over_dark_with_the_text_gamma() {
        // White at half coverage over black: lighter than the plain mix, 128.
        let mut d = [0, 0, 0, 255];
        over(&mut d, &[255, 255, 255, 128], 1.0, TEXT_GAMMA);
        assert!(d[0] > 140 && d[3] == 255, "{d:?}");
        // Opaque or absent type is the same either way.
        let mut d = [0, 0, 0, 255];
        over(&mut d, &[200, 100, 50, 255], 1.0, TEXT_GAMMA);
        assert_eq!(d, [200, 100, 50, 255]);
    }
}
