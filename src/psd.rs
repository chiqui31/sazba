//! A layered RGB document written as an 8-bit PSD, the format of Adobe's *Photoshop File Formats
//! Specification*: raster and type layers, in groups or not, and the merged image of them all.
//!
//! A PSD file is, in order:
//! * **the header**: the signature `8BPS`, version 1, channels, canvas size, 8 bits, RGB;
//! * **color mode data**: none for RGB;
//! * **image resources**: the resolution, the global light and the version info;
//! * **layer and mask information**: a record per layer, bottom to top (its box, channels,
//!   opacity, flags, name, and its type and effects when it has them), two for a group (see
//!   `group.rs`), then each layer's channels: transparency, red, green and blue;
//! * **the merged image**: the layers composited on white, which Photoshop shows as the file
//!   opens and other readers (previews, file browsers) show instead of the layers. A minified file
//!   holds a white placeholder instead, marked as not real, and Photoshop composites the layers
//!   itself (see [`Document::save_minified`]).
//!
//! Pixels are stored in RLE (PackBits, row by row).

mod descriptor;
mod engine_data;
mod fonts;
mod group;
mod lfx2;
mod props;
mod runs;
mod txt2;
mod tysh;
mod write;

use crate::effects::{self, Effect, GlobalLight, linear_to_srgb, srgb_to_linear};
use crate::layout::Dictionaries;
use crate::text::{Layout, Text};
use crate::units::{Unit, Units};
use crate::{Error, HyphenationPatterns, Image, Language, Result, Warning};
use group::{GroupEntry, Node};
use std::sync::atomic::{AtomicU64, Ordering};
use txt2::txt2;
use write::{Out, rle};

pub use group::{Group, GroupId};

/// The largest width or height of a canvas or a layer: PSD's limit (beyond it, Photoshop writes
/// the PSB format).
const MAX_SIDE: u32 = 30_000;

/// The largest canvas, in pixels: 256 megapixels, a safety limit.
const MAX_CANVAS_PIXELS: u64 = 256 << 20;

/// The longest layer name Photoshop keeps whole, in UTF-16 code units: an emoji counts 2.
const MAX_NAME_UNITS: usize = 255;

/// The longest legacy layer name (the ASCII one before `luni`), in characters: Photoshop's.
const MAX_ASCII_NAME_CHARS: usize = 31;

/// The most layers a document holds, a group counting for two: a PSD stores the count of their
/// records in 16 bits.
const MAX_LAYERS: usize = i16::MAX as usize;

/// The default resolution, in pixels per inch: Photoshop's for screen documents.
const DEFAULT_PPI: f32 = 72.0;

/// Photoshop's text gamma ("Blend Text Colors Using Gamma", 1.45): type is mixed with what is
/// under it in linear light raised to 1 / 1.45, so its anti-aliased edges blend as Photoshop
/// blends them (lighter over dark than a mix of the stored values).
const TEXT_GAMMA: f32 = 1.45;

/// What a layer holds.
#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    /// Pixels, kept without the fully transparent rows and columns around them.
    Raster(Image),
    /// Type: Photoshop draws it from the file's pixels, and sets it again when it is edited.
    Text(Text),
}

/// A layer: its content, where it sits on the canvas, its name, opacity, visibility, locks and
/// effects: what Photoshop's Layers panel shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    /// What the layer holds.
    pub content: Content,
    /// Where the content sits, in pixels from the canvas's top left corner: an image's top left
    /// corner, in whole pixels, or text's point or box's top left corner, anywhere (see
    /// [`Frame`](crate::Frame)).
    pub position: (f32, f32),
    /// The name in the Layers panel. Without one, a type layer is named by its text as Photoshop
    /// names one, with a space for each return, and a raster layer "Layer" and its number in
    /// the order the layers are added, from 1.
    pub name: Option<String>,
    /// From 0, transparent, to 1, as opaque as the pixels are.
    pub opacity: f32,
    /// Whether the layer is shown (the eye in the Layers panel); a hidden layer is kept but not
    /// in the merged image.
    pub visible: bool,
    /// The lock buttons that are on in the Layers panel.
    pub lock: Lock,
    /// The layer's effects (its Layer Style), drawn from its alpha in the merged image and written
    /// for Photoshop to draw (see [`Effect`]).
    pub effects: Vec<Effect>,
    /// The group the layer is in (see [`Document::add_group`]); `None` outside of any.
    pub group: Option<GroupId>,
}

impl Layer {
    /// A visible, fully opaque, unlocked raster layer of `image` at `position` (see
    /// [`Layer::position`]), named by default, without effects.
    pub fn image(image: Image, position: (f32, f32)) -> Layer {
        Layer::of(Content::Raster(image), position)
    }

    /// A visible, fully opaque, unlocked type layer of `text` at `position` (see
    /// [`Layer::position`]), named by default, without effects.
    pub fn text(text: Text, position: (f32, f32)) -> Layer {
        Layer::of(Content::Text(text), position)
    }

    fn of(content: Content, position: (f32, f32)) -> Layer {
        Layer {
            content,
            position,
            name: None,
            opacity: 1.0,
            visible: true,
            lock: Lock::default(),
            effects: Vec::new(),
            group: None,
        }
    }
}

/// Which of a layer's lock buttons are on in the Layers panel. A locked layer is saved with its
/// pixels and text as they are; Photoshop keeps them from being changed. Type kept as text locks
/// neither its transparent nor its image pixels, as in Photoshop's panel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lock {
    /// Lock transparent pixels: painting changes only the pixels that aren't transparent.
    pub transparent_pixels: bool,
    /// Lock image pixels: the pixels can't be painted on. It covers transparent pixels, which are
    /// then saved as unlocked, as Photoshop's panel shows them.
    pub image_pixels: bool,
    /// Lock position: the layer can't be moved.
    pub position: bool,
    /// Prevent auto-nesting into and out of artboards and frames.
    pub artboards: bool,
    /// Lock all: the layer can't be changed in any way. It covers the other locks, which are saved
    /// as they are.
    pub all: bool,
}

impl Lock {
    /// The layer's protection flags, as its `lspf` block holds them: a bit for each lock.
    fn flags(self) -> u32 {
        [
            (self.transparent_pixels && !self.image_pixels, 0x01),
            (self.image_pixels, 0x02),
            (self.position, 0x04),
            (self.artboards, 0x08),
            (self.all, 0x8000_0000),
        ]
        .iter()
        .filter(|(on, _)| *on)
        .fold(0, |flags, (_, bit)| flags | bit)
    }
}

/// A layer as written: its name, its pixels on the canvas, its text when it keeps it, and its
/// opacity, visibility, locks, effects and group.
#[derive(Clone, Debug)]
struct Entry {
    name: String,
    image: Image,
    text: Option<Typed>,
    opacity: f32,
    visible: bool,
    lock: Lock,
    effects: Vec<Effect>,
    /// The index of the group it is in.
    group: Option<usize>,
}

/// A type layer's text and its `TySh` block.
#[derive(Clone, Debug)]
struct Typed {
    text: Text,
    tysh: Vec<u8>,
}

/// A document's settings: its size, resolution, type unit and global light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Canvas {
    /// The width, in pixels: 1 to 30,000 (PSD's limit).
    pub width: u32,
    /// The height, in pixels: 1 to 30,000.
    pub height: u32,
    /// The resolution, in pixels per inch: how points become pixels (see [`Unit`]). Above 0 and
    /// below 65,536, as a PSD stores it (16.16 fixed point, rounded to 1/65,536).
    pub ppi: f32,
    /// The unit of the type's lengths (see [`Unit`]).
    pub type_unit: Unit,
    /// The light that effects using the global light take their angle from (see
    /// [`GlobalLight`]).
    pub global_light: GlobalLight,
}

impl Canvas {
    /// A canvas of `width` × `height` pixels, at 72 pixels per inch, type measured in pixels, and
    /// the default global light.
    pub fn new(width: u32, height: u32) -> Canvas {
        Canvas {
            width,
            height,
            ppi: DEFAULT_PPI,
            type_unit: Unit::Pixels,
            global_light: GlobalLight::default(),
        }
    }

    /// The resolution as a PSD stores it: 16.16 fixed point.
    fn fixed_ppi(&self) -> u32 {
        (f64::from(self.ppi) * 65536.0).round() as u32
    }

    /// How the type's lengths become pixels.
    fn units(&self) -> Units {
        Units {
            unit: self.type_unit,
            ppi: self.ppi,
        }
    }
}

/// A document: a canvas and layers, stacked in the order they are added, the first at the
/// bottom, each in its group.
#[derive(Clone, Debug)]
pub struct Document {
    /// A number of its own in the program, which its groups carry (see [`GroupId`]).
    number: u64,
    canvas: Canvas,
    /// The layers and the groups, each in the order they were added.
    entries: Vec<Entry>,
    groups: Vec<GroupEntry>,
    /// The layers and groups outside of any group, bottom to top.
    stack: Vec<Node>,
    warnings: Vec<Warning>,
    dictionaries: Dictionaries,
}

impl Document {
    /// An empty, transparent document on `canvas`.
    ///
    /// Fails when a side is 0 or over 30,000 pixels (PSD's limit), the canvas is over 256
    /// megapixels, the resolution can't be stored, or the global light's angle isn't finite or
    /// its altitude isn't 0 to 90 degrees.
    pub fn new(canvas: Canvas) -> Result<Document> {
        let Canvas { width, height, .. } = canvas;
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
        let fixed = (f64::from(canvas.ppi) * 65536.0).round();
        if !(1.0..=f64::from(u32::MAX)).contains(&fixed) {
            return Err(Error::Invalid(format!(
                "a resolution of {} ppi: it must be above 0 and below 65,536",
                canvas.ppi
            )));
        }
        canvas.global_light.check()?;
        static COUNT: AtomicU64 = AtomicU64::new(0);
        Ok(Document {
            number: COUNT.fetch_add(1, Ordering::Relaxed),
            canvas,
            entries: Vec::new(),
            groups: Vec::new(),
            stack: Vec::new(),
            warnings: Vec::new(),
            dictionaries: Dictionaries::default(),
        })
    }

    /// Hyphenates `language`'s words in the type layers added from now on with `patterns`.
    /// US English patterns are built in; words in a language without patterns aren't
    /// hyphenated, with a warning (see [`Warning::Unhyphenated`]).
    pub fn set_hyphenation(&mut self, language: Language, patterns: HyphenationPatterns) {
        self.dictionaries.set(language, patterns);
    }

    /// The document's settings.
    pub fn canvas(&self) -> &Canvas {
        &self.canvas
    }

    /// The layers' names, in the order they were added, without the groups'.
    pub fn names(&self) -> Vec<&str> {
        self.entries.iter().map(|e| e.name.as_str()).collect()
    }

    /// The warnings raised by the layers added so far, in the order they were added (see
    /// [`Warning`]).
    pub fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    /// Where the lines of `text` go when a layer added now holds it, without drawing it or changing
    /// the document: in pixels from the layer's position, its lengths converted from the canvas's
    /// type unit and its words hyphenated as in that layer.
    ///
    /// Fails when the text can't be set: see [`Text`].
    pub fn layout(&self, text: &Text) -> Result<Layout> {
        text.in_pixels(self.canvas.units())?
            .layout(&self.dictionaries)
    }

    /// Adds `group`, empty, on top of the document or of the group it is in. A layer or another
    /// group goes in it, on top of what it holds, with the returned [`GroupId`] as its `group`:
    ///
    /// ```
    /// # fn main() -> sazba::Result<()> {
    /// use sazba::{Canvas, Document, Group, Image, Layer};
    ///
    /// let mut document = Document::new(Canvas::new(100, 100))?;
    /// let dots = document.add_group(Group::new("Dots"))?;
    /// document.add(Layer {
    ///     group: Some(dots),
    ///     ..Layer::image(Image::new(1, 1, vec![0, 0, 0, 255])?, (50.0, 50.0))
    /// })?;
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// Fails when the group's opacity isn't from 0 to 1, it has a lock other than
    /// [`Lock::artboards`] and [`Lock::all`], its name is over 255 UTF-16 units (an
    /// emoji counts 2), the group it is in is another document's or already inside nine others, or
    /// the document is full: 32,767 layers, a group counting for two.
    pub fn add_group(&mut self, group: Group) -> Result<GroupId> {
        let index = self.groups.len();
        let name = (group.name).unwrap_or_else(|| format!("Group {}", index + 1));
        let label = format!("group {name:?}");
        let parent = self.check(&label, &name, group.opacity, group.group, 2)?;
        let lock = group.lock;
        if lock.transparent_pixels || lock.image_pixels || lock.position {
            return Err(Error::Invalid(format!(
                "{label}: a group can't lock its pixels or its position, as in Photoshop: \
                 lock all, or lock its layers"
            )));
        }
        let above = parent.and_then(|p| self.groups.get(p));
        let depth = above.map_or(1, |p| p.depth + 1);
        if depth > group::MAX_DEPTH {
            return Err(Error::Invalid(format!(
                "{label}: at most {} groups go inside each other",
                group::MAX_DEPTH
            )));
        }
        self.stack_in(parent).push(Node::Group(index));
        self.groups.push(GroupEntry {
            name,
            opacity: group.opacity,
            visible: group.visible,
            open: group.open,
            lock: group.lock,
            parent,
            depth,
            stack: Vec::new(),
        });
        Ok(GroupId {
            document: self.number,
            index,
        })
    }

    /// Checks what a layer and a group have in common, `label` naming it: its `name`, its
    /// `opacity`, the `group` it is in, whose index it returns, and that the document has room for
    /// its `records`.
    fn check(
        &self,
        label: &str,
        name: &str,
        opacity: f32,
        group: Option<GroupId>,
        records: usize,
    ) -> Result<Option<usize>> {
        if !(0.0..=1.0).contains(&opacity) {
            return Err(Error::Invalid(format!(
                "{label}: the opacity must be from 0 to 1, not {opacity}"
            )));
        }
        if name.encode_utf16().count() > MAX_NAME_UNITS {
            return Err(Error::Invalid(format!(
                "{label}: the name is over {MAX_NAME_UNITS} UTF-16 units (an emoji counts 2)"
            )));
        }
        if self.entries.len() + 2 * self.groups.len() + records > MAX_LAYERS {
            return Err(Error::Invalid(format!(
                "a document holds at most {MAX_LAYERS} layers, a group counting for two"
            )));
        }
        match group {
            Some(id) if id.document != self.number || id.index >= self.groups.len() => Err(
                Error::Invalid(format!("{label}: its group isn't one of this document")),
            ),
            group => Ok(group.map(|id| id.index)),
        }
    }

    /// What `group` holds, or the document outside of any group.
    fn stack_in(&mut self, group: Option<usize>) -> &mut Vec<Node> {
        match group.and_then(|g| self.groups.get_mut(g)) {
            Some(group) => &mut group.stack,
            None => &mut self.stack,
        }
    }

    /// Adds `layer` on top of the others, or of those in its group. Text is converted to pixels
    /// from the canvas's type unit, set and drawn here, so that a layer that can't be written is
    /// refused now, not when the file is.
    ///
    /// Fails when the layer's opacity isn't from 0 to 1, it is type that locks its transparent or
    /// image pixels (see [`Lock`]), its name is over 255 UTF-16 units (an emoji counts 2), its
    /// group is another document's, the document already holds 32,767 layers (a group counting for
    /// two), an effect is out of Photoshop's ranges (see [`Effect`]), the position isn't finite (or
    /// whole, for an image), or the content can't be written: an image over 30,000 pixels a side or
    /// reaching past ±2³¹, or text that [`Text`] refuses.
    pub fn add(&mut self, layer: Layer) -> Result<()> {
        self.push(layer, false)
    }

    /// Adds `layer` as [`Document::add`] does, but as plain pixels, as Photoshop's Rasterize Layer
    /// Style does: type loses its text, and disabled effects are dropped. Enabled ones are drawn in
    /// with the canvas's global light, faded by the layer's opacity, which becomes 100 %; without
    /// them, the opacity is kept. Type edges then blend over the layers below as any pixels do,
    /// without the text gamma. Type raises only the warnings about what its fonts lack
    /// ([`Warning::MissingGlyphs`] and [`Warning::ZeroWidth`]).
    ///
    /// Fails as [`Document::add`] does, or when the effects would be drawn over more than 64
    /// megapixels.
    pub fn add_rasterized(&mut self, layer: Layer) -> Result<()> {
        self.push(layer, true)
    }

    /// Adds `layer`, kept or rasterized (see [`Document::add`] and [`Document::add_rasterized`]).
    fn push(&mut self, layer: Layer, rasterize: bool) -> Result<()> {
        let name = match layer.name {
            Some(name) => name,
            None => match &layer.content {
                Content::Text(t) => t.layer_name(),
                Content::Raster(_) => format!("Layer {}", self.entries.len() + 1),
            },
        };
        let in_layer = |e: Error| match e {
            Error::Font(m) => Error::Font(format!("layer {name:?}: {m}")),
            Error::Invalid(m) => Error::Invalid(format!("layer {name:?}: {m}")),
            e => e,
        };
        let label = format!("layer {name:?}");
        let group = self.check(&label, &name, layer.opacity, layer.group, 1)?;
        let pixels = layer.lock.transparent_pixels || layer.lock.image_pixels;
        if pixels && !rasterize && matches!(layer.content, Content::Text(_)) {
            return Err(Error::Invalid(format!(
                "layer {name:?}: type can't lock its transparent or image pixels, as in \
                 Photoshop: add it rasterized"
            )));
        }
        effects::check(&layer.effects).map_err(in_layer)?;
        let (x, y) = (f64::from(layer.position.0), f64::from(layer.position.1));
        if !(x.is_finite() && y.is_finite()) {
            return Err(Error::Invalid(format!(
                "layer {name:?}: the position must be finite, not {:?}",
                layer.position
            )));
        }
        // Kept only once the layer is.
        let mut warnings = Vec::new();
        let (mut image, text) = match layer.content {
            Content::Raster(mut image) => {
                let whole = |v: f64| v.fract() == 0.0 && v.abs() <= f64::from(i32::MAX);
                if !(whole(x) && whole(y)) {
                    return Err(Error::Invalid(format!(
                        "layer {name:?}: an image is placed at whole pixels, not {:?}",
                        layer.position
                    )));
                }
                (image.left, image.top) = (x as i32, y as i32);
                check_image(&name, &image)?;
                (effects::render::cropped(image), None)
            }
            Content::Text(text) => {
                let text = text.in_pixels(self.canvas.units()).map_err(in_layer)?;
                let set = text.set((x, y), &self.dictionaries).map_err(in_layer)?;
                check_image(&name, &set.image)?;
                let gaps = text.font_gaps();
                if !gaps.missing.is_empty() {
                    warnings.push(Warning::MissingGlyphs {
                        layer: name.clone(),
                        characters: gaps.missing,
                    });
                }
                if !gaps.zero_width.is_empty() {
                    warnings.push(Warning::ZeroWidth {
                        layer: name.clone(),
                        characters: gaps.zero_width,
                    });
                }
                if rasterize {
                    (set.image, None)
                } else {
                    let index = self.entries.iter().filter(|e| e.text.is_some()).count();
                    let tysh = tysh::tysh(&text, (x, y), index as i32, &set).map_err(in_layer)?;
                    for &language in &set.unhyphenated {
                        warnings.push(Warning::Unhyphenated {
                            layer: name.clone(),
                            language,
                        });
                    }
                    if set.overflow {
                        warnings.push(Warning::Overflow {
                            layer: name.clone(),
                        });
                    }
                    if set.faux_in_variable_font {
                        warnings.push(Warning::FauxStyleInVariableFont {
                            layer: name.clone(),
                        });
                    }
                    if !gaps.zero_height.is_empty() {
                        warnings.push(Warning::ZeroVerticalAdvance {
                            layer: name.clone(),
                            characters: gaps.zero_height,
                        });
                    }
                    let returns = text.ambiguous_returns();
                    if !returns.is_empty() {
                        warnings.push(Warning::AmbiguousReturns {
                            layer: name.clone(),
                            returns,
                        });
                    }
                    (set.image, Some(Typed { text, tysh }))
                }
            }
        };
        let (mut opacity, mut effects) = (layer.opacity, layer.effects);
        if rasterize {
            if effects.iter().any(Effect::enabled) {
                image = effects::render::bake(
                    &image,
                    &effects,
                    &self.canvas.global_light,
                    opacity,
                    1.0,
                )
                .map_err(in_layer)?;
                opacity = 1.0;
            }
            effects.clear();
        }
        self.warnings.extend(warnings);
        let index = self.entries.len();
        self.stack_in(group).push(Node::Layer(index));
        self.entries.push(Entry {
            name,
            image,
            text,
            opacity,
            visible: layer.visible,
            lock: layer.lock,
            effects,
            group,
        });
        Ok(())
    }

    /// The visible layers composited bottom to top on the transparent canvas, each over those below
    /// it as its opacity and alpha say ("normal" blending), with its effects, and each group faded
    /// by its opacity: the merged image before it is put on white. Fails when a layer's effects
    /// would be computed over more than 64 megapixels.
    pub fn composite(&self) -> Result<Image> {
        let (width, height) = (self.canvas.width, self.canvas.height);
        let len = width as usize * height as usize * 4;
        let mut pixels = reserved(len)?;
        pixels.resize(len, 0);
        let mut merged = Image {
            left: 0,
            top: 0,
            width,
            height,
            pixels,
        };
        self.composite_stack(&self.stack, &mut merged)?;
        Ok(merged)
    }

    /// Composites the visible layers and groups of `stack` over `merged`, bottom to top.
    fn composite_stack(&self, stack: &[Node], merged: &mut Image) -> Result<()> {
        for &node in stack {
            let entry = match node {
                Node::Layer(i) => self.entries.get(i),
                Node::Group(g) => {
                    let shown = |g: &&GroupEntry| g.visible && g.opacity > 0.0;
                    if let Some(group) = self.groups.get(g).filter(shown) {
                        self.composite_group(group, merged)?;
                    }
                    continue;
                }
            };
            let Some(entry) = entry.filter(|e| e.visible && e.opacity > 0.0) else {
                continue;
            };
            let gamma = if entry.text.is_some() {
                TEXT_GAMMA
            } else {
                1.0
            };
            if entry.effects.iter().any(Effect::enabled) {
                effects::render::draw(
                    &entry.image,
                    &entry.effects,
                    &self.canvas.global_light,
                    entry.opacity,
                    gamma,
                    merged,
                )?;
            } else {
                self.draw(&mut merged.pixels, &entry.image, entry.opacity, gamma);
            }
        }
        Ok(())
    }

    /// Composites the layers of `group` over `merged`, faded together by its opacity.
    fn composite_group(&self, group: &GroupEntry, merged: &mut Image) -> Result<()> {
        if group.opacity >= 1.0 || group.stack.is_empty() {
            return self.composite_stack(&group.stack, merged);
        }
        let mut pixels = reserved(merged.pixels.len())?;
        pixels.extend_from_slice(&merged.pixels);
        let below = Image { pixels, ..*merged };
        self.composite_stack(&group.stack, merged)?;
        group::fade(&below, merged, group.opacity);
        Ok(())
    }

    /// Layer `index`'s pixels as [`Document::composite`] draws them, visible or not: with its
    /// effects, faded by its opacity and its groups', type edges mixed with the text gamma. Only
    /// the part on the canvas is kept, cropped to the pixels that aren't transparent, and the
    /// image's [`left`](Image::left) and [`top`](Image::top) say where it goes: copied into a
    /// transparent canvas there, it makes the document's composite when the layer is its only
    /// visible one. Empty when nothing is drawn on the canvas. Layers count from 0 in the order
    /// they were added, as in [`Document::names`].
    ///
    /// Fails when there is no layer `index`, or when its effects would be drawn over more than
    /// 64 megapixels.
    pub fn layer_pixels(&self, index: usize) -> Result<Image> {
        let Some(entry) = self.entries.get(index) else {
            return Err(Error::Invalid(format!(
                "no layer {index} in a document of {} layers",
                self.entries.len()
            )));
        };
        if entry.opacity <= 0.0 {
            return Ok(Image::default());
        }
        let gamma = if entry.text.is_some() {
            TEXT_GAMMA
        } else {
            1.0
        };
        // Drawn over nothing, each pixel as the composite draws it over a transparent canvas.
        let mut drawn = if entry.effects.iter().any(Effect::enabled) {
            let light = &self.canvas.global_light;
            effects::render::bake(&entry.image, &entry.effects, light, entry.opacity, gamma)?
        } else {
            let mut drawn = Image {
                pixels: vec![0; entry.image.pixels.len()],
                ..entry.image.clone()
            };
            let pairs = drawn
                .pixels
                .chunks_exact_mut(4)
                .zip(entry.image.pixels.chunks_exact(4));
            for (d, s) in pairs {
                over(d, s, entry.opacity, gamma);
            }
            drawn
        };
        let mut parent = entry.group;
        while let Some(group) = parent.and_then(|g| self.groups.get(g)) {
            if group.opacity < 1.0 {
                for p in drawn.pixels.chunks_exact_mut(4) {
                    p[3] = (f32::from(p[3]) * group.opacity).round() as u8;
                }
            }
            parent = group.parent;
        }
        // The part on the canvas.
        let (cw, ch) = (i64::from(self.canvas.width), i64::from(self.canvas.height));
        let (left, top) = (i64::from(drawn.left), i64::from(drawn.top));
        let (w, h) = (i64::from(drawn.width), i64::from(drawn.height));
        let (x0, y0, x1, y1) = (
            left.max(0),
            top.max(0),
            (left + w).min(cw),
            (top + h).min(ch),
        );
        if x1 <= x0 || y1 <= y0 {
            return Ok(Image::default());
        }
        let pixels = (y0..y1)
            .flat_map(|y| {
                let row = ((y - top) * w + (x0 - left)) as usize * 4;
                let end = row + (x1 - x0) as usize * 4;
                drawn
                    .pixels
                    .get(row..end)
                    .unwrap_or_default()
                    .iter()
                    .copied()
            })
            .collect();
        Ok(effects::render::cropped(Image {
            left: x0 as i32,
            top: y0 as i32,
            width: (x1 - x0) as u32,
            height: (y1 - y0) as u32,
            pixels,
        }))
    }

    /// Composites `image` over `canvas`, the part on the canvas, mixing colors with `gamma`
    /// (see [`over`]).
    fn draw(&self, canvas: &mut [u8], image: &Image, opacity: f32, gamma: f32) {
        let (cw, ch) = (i64::from(self.canvas.width), i64::from(self.canvas.height));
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

    /// Writes the PSD file at `path`, with the real merged image: the layers composited on white.
    /// Fails when the document has no
    /// layers, a layer's effects would be computed over more than 64 megapixels, or the file
    /// can't be written.
    pub fn save(&self, path: impl AsRef<std::path::Path>) -> Result<()> {
        std::fs::write(path, self.to_psd(false)?)?;
        Ok(())
    }

    /// Writes the PSD file at `path` minified: a white placeholder as the merged image, marked as
    /// not real (resource 1057), smaller and faster to write. Photoshop composites the layers
    /// when it opens the file, as it does for its own files saved without Maximize
    /// Compatibility; readers that only show the merged image (previews, file browsers) show
    /// white. Fails when the document has no layers, or the file can't be written.
    pub fn save_minified(&self, path: impl AsRef<std::path::Path>) -> Result<()> {
        std::fs::write(path, self.to_psd(true)?)?;
        Ok(())
    }

    /// The PSD file, minified or not (see [`Document::save`] and [`Document::save_minified`]).
    fn to_psd(&self, minify: bool) -> Result<Vec<u8>> {
        if self.entries.is_empty() {
            return Err(Error::Invalid(
                "a document without layers isn't written: add one first".into(),
            ));
        }
        let merged = if minify {
            None
        } else {
            Some(self.composite()?)
        };
        let (width, height) = (self.canvas.width, self.canvas.height);
        let mut out = Out::default();
        out.bytes(b"8BPS");
        out.u16(1);
        out.zeros(6);
        out.u16(3);
        out.u32(height);
        out.u32(width);
        out.u16(8);
        out.u16(3); // RGB
        out.u32(0); // no color mode data

        let resources = out.begin_len();
        resource(&mut out, 1005, &resolution_info(self.canvas.fixed_ppi()));
        // The global light's angle and altitude, whole degrees.
        let light = self.canvas.global_light;
        let degrees = |v: f32| (v.round() as i32).to_be_bytes();
        resource(&mut out, 1037, &degrees(effects::wrapped(light.angle)));
        resource(&mut out, 1049, &degrees(light.altitude));
        resource(&mut out, 1057, &version_info(merged.is_some()));
        out.end_len(resources)?;

        let section = out.begin_len();
        self.layer_info(&mut out)?;
        out.u32(0); // no global layer mask
        // The text engine document of every type layer, in the order of their `TextIndex`.
        let texts: Vec<&Text> = self
            .entries
            .iter()
            .filter_map(|e| e.text.as_ref().map(|t| &t.text))
            .collect();
        if let Some(block) = txt2(&texts)? {
            out.bytes(b"8BIMTxt2");
            out.u32(u32::try_from(block.len()).map_err(|_| {
                Error::Invalid("the type layers' text is too long for a PSD".into())
            })?);
            out.bytes(&block);
        }
        out.end_len(section)?;

        // The merged image's red, green and blue, composited on white, or white throughout for
        // the placeholder; RLE, every row count first, then every row.
        out.u16(1);
        let mut planes = Vec::new();
        for c in 0..3 {
            let plane: Vec<u8> = match &merged {
                Some(merged) => merged
                    .pixels
                    .chunks_exact(4)
                    .map(|p| {
                        let (v, a) = (u32::from(p[c]), u32::from(p[3]));
                        ((v * a + 255 * (255 - a) + 127) / 255) as u8
                    })
                    .collect(),
                None => vec![255; width as usize * height as usize],
            };
            planes.push(rle(&plane, width as usize)?);
        }
        for (counts, _) in &planes {
            out.bytes(counts);
        }
        for (_, rows) in &planes {
            out.bytes(rows);
        }
        Ok(out.into_inner())
    }

    /// The records of `stack`, bottom to top: a group's are the marker under its layers, theirs,
    /// then its own.
    fn records(&self, stack: &[Node], out: &mut Vec<Record>) {
        for &node in stack {
            match node {
                Node::Layer(i) => out.push(Record::Layer(i)),
                Node::Group(g) => {
                    out.push(Record::GroupEnd);
                    if let Some(group) = self.groups.get(g) {
                        self.records(&group.stack, out);
                    }
                    out.push(Record::Group(g));
                }
            }
        }
    }

    /// The layer info: the record count, the records, then each one's channels.
    fn layer_info(&self, out: &mut Out) -> Result<()> {
        let mut records = Vec::new();
        self.records(&self.stack, &mut records);
        let info = out.begin_len();
        out.i16(records.len() as i16);
        let nothing = Image::default();
        let mut channels = Vec::new();
        for (i, record) in records.iter().enumerate() {
            // Its settings, its layer, and its kind of section for a group: open, closed, or the
            // marker under its layers.
            let (name, opacity, visible, lock, layer, section) = match *record {
                Record::Layer(i) => match self.entries.get(i) {
                    Some(l) => (l.name.as_str(), l.opacity, l.visible, l.lock, Some(l), None),
                    None => continue,
                },
                Record::Group(g) => match self.groups.get(g) {
                    Some(g) => {
                        let section = if g.open { 1 } else { 2 };
                        let name = g.name.as_str();
                        (name, g.opacity, g.visible, g.lock, None, Some(section))
                    }
                    None => continue,
                },
                Record::GroupEnd => (group::END_NAME, 1.0, true, Lock::default(), None, Some(3)),
            };
            let image = layer.map_or(&nothing, |l| &l.image);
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
                    Error::Invalid(format!("layer {name:?} is too large for a PSD"))
                })?;
                out.u32(len);
            }
            // Normal, a group's too: its own mode is in its `lsct` block.
            out.bytes(b"8BIMnorm");
            out.u8((opacity * 255.0).round() as u8);
            out.u8(0); // not clipped
            // Hidden, or, for a group and its marker, without pixels (a bit, and the one that says
            // it means something).
            let hidden = if visible { 0 } else { 0x02 };
            out.u8(hidden | if section.is_some() { 0x18 } else { 0 });
            out.u8(0);
            let extra = out.begin_len();
            out.u32(0); // no layer mask
            // Blending ranges, gray then red, green and blue: blending throughout.
            out.u32(32);
            for _ in 0..4 {
                out.bytes(&[0, 0, 255, 255, 0, 0, 255, 255]);
            }
            // The name's start in a Pascal string of ASCII, padded to 4 bytes, as Photoshop writes
            // it; the full name in `luni`.
            let ascii: Vec<u8> = name
                .chars()
                .map(|c| {
                    if c.is_ascii_graphic() || c == ' ' {
                        c as u8
                    } else {
                        b'?'
                    }
                })
                .take(MAX_ASCII_NAME_CHARS)
                .collect();
            let start = out.len();
            out.u8(ascii.len() as u8);
            out.bytes(&ascii);
            out.pad_from(start, 4);
            block(out, b"luni", &unicode_name(name));
            block(out, b"lyid", &(i as u32 + 1).to_be_bytes());
            if lock != Lock::default() {
                block(out, b"lspf", &lock.flags().to_be_bytes());
            }
            if let Some(section) = section {
                let mut data = Out::default();
                data.u32(section);
                if section != 3 {
                    data.bytes(b"8BIMpass");
                }
                block(out, b"lsct", &data.into_inner());
            }
            if let Some(typed) = layer.and_then(|l| l.text.as_ref()) {
                block(out, b"TySh", &typed.tysh);
            }
            if let Some(fx) = layer.and_then(|l| lfx2::lfx2(&l.effects)) {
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

/// A record of the layer info: a layer's, a group's, or the marker under a group's layers.
enum Record {
    Layer(usize),
    Group(usize),
    GroupEnd,
}

/// An empty buffer with room for an image of `len` bytes; fails when there isn't enough memory.
fn reserved(len: usize) -> Result<Vec<u8>> {
    let mut pixels = Vec::new();
    (pixels.try_reserve_exact(len))
        .map_err(|_| Error::Invalid(format!("not enough memory for a {len}-byte image")))?;
    Ok(pixels)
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

/// Checks that `image` can be written as layer `name`'s pixels: at most 30,000 pixels a side,
/// its box within ±2³¹.
fn check_image(name: &str, image: &Image) -> Result<()> {
    let (w, h) = (image.width, image.height);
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
/// The padding is counted in the length, as Photoshop writes it, so that a reader that skips
/// exactly the length lands on the next block.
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

/// Resource 1005: the resolution, across and down, in pixels per inch (`ppi`, 16.16 fixed point),
/// shown in inches.
fn resolution_info(ppi: u32) -> Vec<u8> {
    let mut out = Out::default();
    for _ in 0..2 {
        out.u32(ppi);
        out.u16(1); // pixels per inch
        out.u16(1); // shown in inches
    }
    out.into_inner()
}

/// Resource 1057: version 1, whether the merged image is `real` (readers may show it) or a
/// placeholder, the writer and reader names, file version 1.
fn version_info(real: bool) -> Vec<u8> {
    let mut out = Out::default();
    out.u32(1);
    out.u8(u8::from(real));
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
