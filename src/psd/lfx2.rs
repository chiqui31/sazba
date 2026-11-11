//! A layer's effects as its `lfx2` block: a descriptor holding each kind of effect, several
//! drop shadows or strokes in a list.

use super::descriptor::{Descriptor, Value as D};
use super::write::Out;
use crate::effects::{BlendMode, Contour, ContourPoint, Effect, GlowTechnique, StrokePosition};

/// A number with a unit: `#Prc` percent, `#Pxl` pixels, `#Ang` degrees.
fn unit(u: &[u8; 4], v: f32) -> D {
    D::UnitFloat(*u, f64::from(v))
}

/// A fraction, written as a percentage.
fn percent(v: f32) -> D {
    unit(b"#Prc", v * 100.0)
}

/// An RGB color (`RGBC`), each channel 0 to 255.
fn color(c: [u8; 3]) -> D {
    D::Descriptor(
        Descriptor::new("RGBC")
            .with("Rd  ", D::Double(f64::from(c[0])))
            .with("Grn ", D::Double(f64::from(c[1])))
            .with("Bl  ", D::Double(f64::from(c[2]))),
    )
}

/// A contour (`ShpC`): its name and points, each 0 to 255, a corner marked by `Cnty` false.
fn contour(c: &Contour) -> D {
    let linear = [
        ContourPoint {
            input: 0.0,
            output: 0.0,
            corner: false,
        },
        ContourPoint {
            input: 1.0,
            output: 1.0,
            corner: false,
        },
    ];
    let (name, points): (&str, &[ContourPoint]) = match c {
        Contour::Linear => ("Linear", &linear),
        Contour::Custom { name, points } => (name, points),
    };
    let mut points = points.to_vec();
    points.sort_by(|a, b| a.input.total_cmp(&b.input));
    let curve = points
        .iter()
        .map(|p| {
            let d = Descriptor::new("CrPt")
                .with("Hrzn", D::Double(f64::from((p.input * 255.0).round())))
                .with("Vrtc", D::Double(f64::from((p.output * 255.0).round())));
            D::Descriptor(if p.corner {
                d.with("Cnty", D::Boolean(false))
            } else {
                d
            })
        })
        .collect();
    D::Descriptor(
        Descriptor::new("ShpC")
            .with("Nm  ", D::Text(name.to_string()))
            .with("Crv ", D::List(curve)),
    )
}

/// The keys every effect starts with.
fn common(class: &'static str, enabled: bool, blend: BlendMode, opacity: f32) -> Descriptor {
    Descriptor::new(class)
        .with("enab", D::Boolean(enabled))
        .with("present", D::Boolean(true))
        .with("showInDialog", D::Boolean(true))
        .with("Md  ", D::Enumerated("BlnM", blend.key()))
        .with("Opct", percent(opacity))
}

/// One effect's descriptor.
fn descriptor(e: &Effect) -> Descriptor {
    match e {
        Effect::DropShadow(s) => common("DrSh", s.enabled, s.blend, s.opacity)
            .with("Clr ", color(s.color))
            .with("uglg", D::Boolean(s.use_global_light))
            .with("lagl", unit(b"#Ang", crate::effects::wrapped(s.angle)))
            .with("Dstn", unit(b"#Pxl", s.distance))
            .with("Ckmt", percent(s.spread))
            .with("blur", unit(b"#Pxl", s.size))
            .with("Nose", percent(s.noise))
            .with("AntA", D::Boolean(s.anti_alias))
            .with("TrnS", contour(&s.contour))
            .with("layerConceals", D::Boolean(s.knocks_out)),
        Effect::OuterGlow(g) => {
            let technique = match g.technique {
                GlowTechnique::Softer => "SfBL",
                GlowTechnique::Precise => "PrBL",
            };
            common("OrGl", g.enabled, g.blend, g.opacity)
                .with("Clr ", color(g.color))
                .with("GlwT", D::Enumerated("BETE", technique))
                .with("Ckmt", percent(g.spread))
                .with("blur", unit(b"#Pxl", g.size))
                .with("Nose", percent(g.noise))
                .with("ShdN", percent(0.0))
                .with("AntA", D::Boolean(g.anti_alias))
                .with("TrnS", contour(&g.contour))
                .with("Inpr", percent(g.range))
        }
        Effect::Stroke(s) => {
            let position = match s.position {
                StrokePosition::Outside => "OutF",
                StrokePosition::Inside => "InsF",
                StrokePosition::Center => "CtrF",
            };
            common("FrFX", s.enabled, s.blend, s.opacity)
                .with("Styl", D::Enumerated("FStl", position))
                .with("Sz  ", unit(b"#Pxl", s.size))
                .with("PntT", D::Enumerated("FrFl", "SClr"))
                .with("Clr ", color(s.color))
                .with("overprint", D::Boolean(false))
        }
    }
}

/// The `lfx2` block of `effects`, `None` without any: the effects' version, 0, then a versioned
/// descriptor with the scale, the switch that turns every effect on, and each kind: one drop
/// shadow (`DrSh`) or several (`dropShadowMulti`), the outer glow (`OrGl`), one stroke (`FrFX`)
/// or several (`frameFXMulti`).
pub(super) fn lfx2(effects: &[Effect]) -> Option<Vec<u8>> {
    if effects.is_empty() {
        return None;
    }
    let mut root = Descriptor::new("null")
        .with("Scl ", percent(1.0))
        .with("masterFXSwitch", D::Boolean(true));
    let kind = |e: &Effect| match e {
        Effect::DropShadow(_) => "DrSh",
        Effect::OuterGlow(_) => "OrGl",
        Effect::Stroke(_) => "FrFX",
    };
    // A layer has one outer glow at most, so it has no list.
    for (single, multi) in [
        ("DrSh", "dropShadowMulti"),
        ("OrGl", ""),
        ("FrFX", "frameFXMulti"),
    ] {
        let mut of_kind: Vec<Descriptor> = effects
            .iter()
            .filter(|e| kind(e) == single)
            .map(descriptor)
            .collect();
        root = match of_kind.len() {
            0 => root,
            1 => root.with(single, D::Descriptor(of_kind.remove(0))),
            _ => root.with(
                multi,
                D::List(of_kind.into_iter().map(D::Descriptor).collect()),
            ),
        };
    }
    let mut out = Out::default();
    out.u32(0);
    root.write_versioned(&mut out, false);
    Some(out.into_inner())
}
