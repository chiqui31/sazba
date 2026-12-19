//! Layer effects, as Photoshop's Layer Style dialog sets them: drop shadows, outer glows and
//! strokes, drawn from a layer's shape (its alpha) and composited with it.
//!
//! Angles are in degrees, counterclockwise from 3 o'clock, and give the direction the light comes
//! from. Sizes and distances are in pixels; opacities, spreads, ranges and noise are fractions,
//! 0 to 1.

mod blend;
mod contour;
pub(crate) mod render;

use crate::{Error, Result};
pub(crate) use blend::{linear_to_srgb, srgb_to_linear};

/// Photoshop's range of effect sizes (blur, glow and stroke width), in pixels.
const SIZES: std::ops::RangeInclusive<f32> = 0.0..=250.0;

/// Photoshop's range of drop shadow distances, in pixels.
const DISTANCES: std::ops::RangeInclusive<f32> = 0.0..=30_000.0;

/// Photoshop's range of a glow's range: 1 % to 100 %.
const RANGES: std::ops::RangeInclusive<f32> = 0.01..=1.0;

/// Photoshop's range of altitudes, in degrees.
const ALTITUDES: std::ops::RangeInclusive<f32> = 0.0..=90.0;

/// The most points Photoshop's Contour Editor holds.
const MAX_CONTOUR_POINTS: usize = 16;

/// The most drop shadows, or strokes, a layer holds in Photoshop.
const MAX_INSTANCES: usize = 10;

/// How an effect's color is mixed with what lies beneath it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum BlendMode {
    /// The effect's color covers what is beneath.
    #[default]
    Normal,
    /// The colors multiplied: always darker.
    Multiply,
    /// The inverted colors multiplied: always lighter.
    Screen,
    /// Multiply over dark colors, Screen over light ones.
    Overlay,
}

/// A point of a contour: an input coverage and the output it becomes, each 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ContourPoint {
    /// The coverage going in.
    pub input: f32,
    /// The coverage coming out.
    pub output: f32,
    /// Whether the curve bends sharply here (the Contour Editor's Corner) rather than smoothly.
    pub corner: bool,
}

/// How an effect's coverage is reshaped on its way out, from the edge of its reach (0) to its
/// full strength (1).
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Contour {
    /// Unchanged.
    #[default]
    Linear,
    /// A curve through 2 to 16 points: a smooth spline, bending sharply at corner points, flat
    /// before the first point and after the last. Each point's input is stored in 1/255 steps,
    /// so no two may round to the same step.
    Custom {
        /// The name shown in the Contour picker.
        name: String,
        /// The points.
        points: Vec<ContourPoint>,
    },
}

/// A drop shadow: the layer's shape, moved away from the light, grown, blurred and colored,
/// beneath the layer.
#[derive(Clone, Debug, PartialEq)]
pub struct DropShadow {
    /// Whether it is drawn; a disabled shadow is only written to the file.
    pub enabled: bool,
    /// How it mixes with what is beneath.
    pub blend: BlendMode,
    /// The color, RGB.
    pub color: [u8; 3],
    /// From 0, transparent, to 1.
    pub opacity: f32,
    /// The direction of the light, when it doesn't use the document's global light.
    pub angle: f32,
    /// Whether the document's global light gives the angle (see [`GlobalLight`]).
    pub use_global_light: bool,
    /// How far it is moved, in pixels: 0 to 30,000, rounded to whole pixels.
    pub distance: f32,
    /// The share of the size by which the shape grows before it is blurred: 0 to 1.
    pub spread: f32,
    /// How far it reaches past the shape, in pixels: 0 to 250.
    pub size: f32,
    /// How its coverage is reshaped.
    pub contour: Contour,
    /// Whether a custom contour is smoothed between pixels.
    pub anti_alias: bool,
    /// How much a fixed noise pattern moves its coverage: 0 to 1.
    pub noise: f32,
    /// Whether the layer knocks the shadow out (Layer Knocks Out Drop Shadow): strokes then blend
    /// with what lies beneath the shadow, so a white Overlay stroke over it shows the backdrop
    /// lightened, not the shadow.
    pub knocks_out: bool,
}

impl Default for DropShadow {
    /// Photoshop's defaults: black, Multiply at 35 %, lit by the global light (from 90° when it
    /// isn't), 3 pixels away and 7 pixels wide, no spread or noise, a linear contour, knocked
    /// out beneath the layer.
    fn default() -> DropShadow {
        DropShadow {
            enabled: true,
            blend: BlendMode::Multiply,
            color: [0, 0, 0],
            opacity: 0.35,
            angle: 90.0,
            use_global_light: true,
            distance: 3.0,
            spread: 0.0,
            size: 7.0,
            contour: Contour::Linear,
            anti_alias: false,
            noise: 0.0,
            knocks_out: true,
        }
    }
}

/// How an outer glow falls off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GlowTechnique {
    /// A blur: soft, rounding the shape's corners.
    #[default]
    Softer,
    /// A ramp by distance from the shape: it follows the shape's corners.
    Precise,
}

/// An outer glow: color spreading out from the layer's shape, beneath the layer.
#[derive(Clone, Debug, PartialEq)]
pub struct OuterGlow {
    /// Whether it is drawn; a disabled glow is only written to the file.
    pub enabled: bool,
    /// How it mixes with what is beneath.
    pub blend: BlendMode,
    /// The color, RGB.
    pub color: [u8; 3],
    /// From 0, transparent, to 1.
    pub opacity: f32,
    /// How it falls off.
    pub technique: GlowTechnique,
    /// The share of the size by which the shape grows before it falls off: 0 to 1.
    pub spread: f32,
    /// How far it reaches past the shape, in pixels: 0 to 250.
    pub size: f32,
    /// How its coverage is reshaped.
    pub contour: Contour,
    /// Whether a custom contour is smoothed between pixels.
    pub anti_alias: bool,
    /// The share of the falloff the contour spans, from the far edge: 0.01 to 1. At 0.5, the
    /// glow reaches full strength halfway to the shape.
    pub range: f32,
    /// How much a fixed noise pattern moves its coverage: 0 to 1.
    pub noise: f32,
}

impl Default for OuterGlow {
    /// Photoshop's defaults: white, Screen at 35 %, Softer, 7 pixels wide, no spread or noise, a
    /// linear contour over half the range.
    fn default() -> OuterGlow {
        OuterGlow {
            enabled: true,
            blend: BlendMode::Screen,
            color: [255, 255, 255],
            opacity: 0.35,
            technique: GlowTechnique::Softer,
            spread: 0.0,
            size: 7.0,
            contour: Contour::Linear,
            anti_alias: false,
            range: 0.5,
            noise: 0.0,
        }
    }
}

/// Where a stroke lies against the edge of the layer's shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StrokePosition {
    /// All of it outside the shape.
    Outside,
    /// All of it inside the shape, over the layer; Photoshop's default.
    #[default]
    Inside,
    /// Half outside, half inside.
    Center,
}

/// A stroke: a band of color along the edge of the layer's shape.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    /// Whether it is drawn; a disabled stroke is only written to the file.
    pub enabled: bool,
    /// How it mixes with what is beneath.
    pub blend: BlendMode,
    /// The color, RGB.
    pub color: [u8; 3],
    /// From 0, transparent, to 1.
    pub opacity: f32,
    /// The width, in pixels: 1 to 250.
    pub size: f32,
    /// Where it lies against the edge.
    pub position: StrokePosition,
}

impl Default for Stroke {
    /// Photoshop's defaults: black, Normal at 100 %, 1 pixel inside the shape.
    fn default() -> Stroke {
        Stroke {
            enabled: true,
            blend: BlendMode::Normal,
            color: [0, 0, 0],
            opacity: 1.0,
            size: 1.0,
            position: StrokePosition::Inside,
        }
    }
}

/// A layer effect. A layer may have up to 10 drop shadows and 10 strokes, and one outer glow;
/// of several of a kind, the first listed is drawn on top.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// A drop shadow.
    DropShadow(DropShadow),
    /// An outer glow.
    OuterGlow(OuterGlow),
    /// A stroke.
    Stroke(Stroke),
}

impl Effect {
    /// Whether it is drawn.
    pub(crate) fn enabled(&self) -> bool {
        match self {
            Effect::DropShadow(s) => s.enabled,
            Effect::OuterGlow(g) => g.enabled,
            Effect::Stroke(s) => s.enabled,
        }
    }

    /// Checks every setting is in Photoshop's range (see each field).
    fn check(&self) -> Result<()> {
        let (kind, opacity) = match self {
            Effect::DropShadow(s) => ("a drop shadow", s.opacity),
            Effect::OuterGlow(g) => ("an outer glow", g.opacity),
            Effect::Stroke(s) => ("a stroke", s.opacity),
        };
        let fraction = |what: &str, v: f32| {
            if (0.0..=1.0).contains(&v) {
                Ok(())
            } else {
                Err(Error::Invalid(format!(
                    "{kind}'s {what} must be from 0 to 1, not {v}"
                )))
            }
        };
        let within = |what: &str, v: f32, range: std::ops::RangeInclusive<f32>, unit: &str| {
            if range.contains(&v) {
                Ok(())
            } else {
                Err(Error::Invalid(format!(
                    "{kind}'s {what} must be {} to {}{unit}, not {v}",
                    range.start(),
                    range.end()
                )))
            }
        };
        fraction("opacity", opacity)?;
        match self {
            Effect::DropShadow(s) => {
                if !s.angle.is_finite() {
                    return Err(Error::Invalid(format!(
                        "a drop shadow's angle must be finite, not {}",
                        s.angle
                    )));
                }
                within("distance", s.distance, DISTANCES, " pixels")?;
                fraction("spread", s.spread)?;
                within("size", s.size, SIZES, " pixels")?;
                fraction("noise", s.noise)?;
                check_contour(kind, &s.contour)
            }
            Effect::OuterGlow(g) => {
                fraction("spread", g.spread)?;
                within("size", g.size, SIZES, " pixels")?;
                within("range", g.range, RANGES, "")?;
                fraction("noise", g.noise)?;
                check_contour(kind, &g.contour)
            }
            Effect::Stroke(s) => within("size", s.size, 1.0..=*SIZES.end(), " pixels"),
        }
    }
}

/// Checks a contour as [`Contour::Custom`] says it must be, naming the effect `kind` with its
/// article ("a drop shadow").
fn check_contour(kind: &str, contour: &Contour) -> Result<()> {
    let Contour::Custom { points, .. } = contour else {
        return Ok(());
    };
    if !(2..=MAX_CONTOUR_POINTS).contains(&points.len()) {
        return Err(Error::Invalid(format!(
            "{kind}'s contour must have 2 to {MAX_CONTOUR_POINTS} points, not {}",
            points.len()
        )));
    }
    let unit = 0.0..=1.0;
    if let Some(p) = points
        .iter()
        .find(|p| !(unit.contains(&p.input) && unit.contains(&p.output)))
    {
        return Err(Error::Invalid(format!(
            "{kind}'s contour points must be from 0 to 1, not ({}, {})",
            p.input, p.output
        )));
    }
    let mut steps: Vec<u32> = points
        .iter()
        .map(|p| (p.input * 255.0).round() as u32)
        .collect();
    steps.sort_unstable();
    if steps.windows(2).any(|w| w[0] == w[1]) {
        return Err(Error::Invalid(format!(
            "{kind}'s contour has two points less than 1/255 apart"
        )));
    }
    Ok(())
}

/// Checks a layer's effects: each in Photoshop's ranges, at most 10 drop shadows and 10 strokes,
/// and one outer glow.
pub(crate) fn check(effects: &[Effect]) -> Result<()> {
    for e in effects {
        e.check()?;
    }
    let count = |f: fn(&Effect) -> bool| effects.iter().filter(|e| f(e)).count();
    let shadows = count(|e| matches!(e, Effect::DropShadow(_)));
    let glows = count(|e| matches!(e, Effect::OuterGlow(_)));
    let strokes = count(|e| matches!(e, Effect::Stroke(_)));
    if shadows > MAX_INSTANCES || strokes > MAX_INSTANCES {
        return Err(Error::Invalid(format!(
            "a layer has at most {MAX_INSTANCES} drop shadows and {MAX_INSTANCES} strokes, not \
             {shadows} and {strokes}"
        )));
    }
    if glows > 1 {
        return Err(Error::Invalid(format!(
            "a layer has at most one outer glow, not {glows}"
        )));
    }
    Ok(())
}

/// The document's light, which effects that use the global light take their angle from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlobalLight {
    /// The direction the light comes from.
    pub angle: f32,
    /// How high the light is, in degrees: 0 to 90. Written to the file; no effect Sazba draws
    /// uses it.
    pub altitude: f32,
}

impl Default for GlobalLight {
    /// Photoshop's defaults for a new document: 120° and 30°.
    fn default() -> GlobalLight {
        GlobalLight {
            angle: 120.0,
            altitude: 30.0,
        }
    }
}

impl GlobalLight {
    /// Checks the angle is finite and the altitude in Photoshop's range.
    pub(crate) fn check(&self) -> Result<()> {
        if !self.angle.is_finite() || !ALTITUDES.contains(&self.altitude) {
            return Err(Error::Invalid(format!(
                "the global light needs a finite angle and an altitude of 0 to 90 degrees, not \
                 {} and {}",
                self.angle, self.altitude
            )));
        }
        Ok(())
    }
}

/// An angle in Photoshop's range, -180 to 180 degrees (200 is -160).
pub(crate) fn wrapped(degrees: f32) -> f32 {
    if (-180.0..=180.0).contains(&degrees) {
        degrees
    } else {
        (degrees + 180.0).rem_euclid(360.0) - 180.0
    }
}
