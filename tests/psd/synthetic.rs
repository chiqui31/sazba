//! The styles Photoshop synthesizes: faux bold and italic, superscript and subscript, small caps
//! and all caps, underline and strikethrough.

use super::reader::Engine;
use super::{instance, near, noto, one, runs, written, written_at};
use sazba::{Canvas, Caps, CharacterStyle, Document, Layer, Position, Text, Warning};

/// Noto Sans at 40 px.
fn noto40() -> CharacterStyle {
    CharacterStyle::new(noto(), 40.0)
}

/// The FontSet entry of the first font.
fn first_font(w: &super::Written) -> &Engine {
    w.engine.at("ResourceDict/FontSet/0")
}

#[test]
fn faux_bold_grows_the_outlines_and_widens_the_advances() {
    let plain = one("Hamburg", noto40());
    let bold = one(
        "Hamburg",
        CharacterStyle {
            faux_bold: true,
            ..noto40()
        },
    );
    // The ink grows by 0.0135 em on every side.
    let grown = 0.0135 * 40.0;
    for (side, sign) in [(0, -1.0), (1, -1.0), (2, 1.0), (3, 1.0)] {
        let d = (bold.ink[side] - plain.ink[side]) * sign;
        // The right side also moves by the six widened advances before the last letter.
        let expected = if side == 2 { grown + 6.0 * 1.08 } else { grown };
        assert!(
            (d - expected).abs() < 0.05,
            "side {side}: {d} vs {expected}"
        );
    }
    // Each of the seven characters 27 units (of 1000) wider.
    assert!(
        near(bold.bounds[2] - plain.bounds[2], 7.0 * 0.027 * 40.0),
        "{:?}",
        bold.bounds
    );
    assert_eq!(runs(&bold)[0].1.at("FauxBold"), &Engine::Bool(true));
    assert_eq!(first_font(&bold).at("Synthetic"), &Engine::Int(2));
}

#[test]
fn faux_italic_slants_the_glyphs_from_the_baseline() {
    let plain = one("H", noto40());
    let italic = one(
        "H",
        CharacterStyle {
            faux_italic: true,
            ..noto40()
        },
    );
    // H stands on the baseline: its foot stays, its top moves right by tan 10° of its height.
    let height = -plain.ink[1];
    let slant = 10f64.to_radians().tan() * height;
    assert!(near(italic.ink[0], plain.ink[0]) && near(italic.ink[3], plain.ink[3]));
    assert!(
        near(italic.ink[2], plain.ink[2] + slant),
        "{:?}",
        italic.ink
    );
    // The text box grows to hold the slanted ink, past the advance.
    assert!(near(italic.bounds[2], italic.ink[2]) && italic.bounds[2] > plain.bounds[2]);
    let both = one(
        "H",
        CharacterStyle {
            faux_italic: true,
            faux_bold: true,
            ..noto40()
        },
    );
    assert_eq!(first_font(&italic).at("Synthetic"), &Engine::Int(1));
    assert_eq!(first_font(&both).at("Synthetic"), &Engine::Int(3));
    assert_eq!(runs(&both)[0].1.at("FauxItalic"), &Engine::Bool(true));
}

#[test]
fn superscripts_and_subscripts_are_smaller_and_moved() {
    // A superscript 2 at 40 px is a 2 at 58.3 % of it, raised by a third of 40 px.
    let font = noto();
    let as_shift = |shift: f32| {
        one(
            "2",
            CharacterStyle {
                baseline_shift: shift,
                ..CharacterStyle::new(&font, 40.0 * 0.583)
            },
        )
    };
    let sup = one(
        "2",
        CharacterStyle {
            position: Position::Superscript,
            ..CharacterStyle::new(&font, 40.0)
        },
    );
    let sub = one(
        "2",
        CharacterStyle {
            position: Position::Subscript,
            ..CharacterStyle::new(&font, 40.0)
        },
    );
    let same = |a: [f64; 4], b: [f64; 4]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-3);
    assert!(same(sup.ink, as_shift(40.0 * 0.333).ink), "{:?}", sup.ink);
    assert!(same(sub.ink, as_shift(-40.0 * 0.333).ink), "{:?}", sub.ink);
    assert_eq!(runs(&sup)[0].1.at("FontBaseline"), &Engine::Int(1));
    assert_eq!(runs(&sub)[0].1.at("FontBaseline"), &Engine::Int(2));
    // Their size and shift are written for Photoshop to read back.
    assert_eq!(
        sup.engine.at("ResourceDict/SuperscriptSize"),
        &Engine::Real(0.583)
    );
    assert_eq!(
        sup.engine.at("ResourceDict/SubscriptPosition"),
        &Engine::Real(0.333)
    );
}

#[test]
fn small_caps_are_the_fonts_own_or_capitals_at_70_percent() {
    // Source Sans' subset has no small capitals: lowercase letters become capitals at 70 %.
    let cff = instance("CffSans-Subset.otf");
    let small = one(
        "Hamburg",
        CharacterStyle {
            caps: Caps::SmallCaps,
            ..CharacterStyle::new(&cff, 40.0)
        },
    );
    let built = written(
        Text::new("H", CharacterStyle::new(&cff, 40.0))
            .then("AMBURG", CharacterStyle::new(&cff, 28.0)),
    );
    let same = |a: [f64; 4], b: [f64; 4]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-3);
    assert!(
        same(small.ink, built.ink),
        "{:?} vs {:?}",
        small.ink,
        built.ink
    );
    // The text is kept as typed: the capitals are a style.
    assert_eq!(
        small.engine.at("EngineDict/Editor/Text"),
        &Engine::String("Hamburg\r".into())
    );
    assert_eq!(runs(&small)[0].1.at("FontCaps"), &Engine::Int(1));
    // Noto Sans has its own (`smcp`): small capitals that are neither capitals nor lowercase.
    let own = one(
        "x",
        CharacterStyle {
            caps: Caps::SmallCaps,
            ..noto40()
        },
    );
    let (lower, upper) = (one("x", noto40()), one("X", noto40()));
    assert!(
        own.ink[1] < lower.ink[1] && own.ink[1] > upper.ink[1],
        "{:?}",
        own.ink
    );
}

#[test]
fn all_caps_draws_capitals() {
    let caps = one(
        "Hamburg",
        CharacterStyle {
            caps: Caps::AllCaps,
            ..noto40()
        },
    );
    let typed = one("HAMBURG", noto40());
    assert_eq!((caps.ink, caps.bounds), (typed.ink, typed.bounds));
    assert_eq!(
        caps.engine.at("EngineDict/Editor/Text"),
        &Engine::String("Hamburg\r".into())
    );
    assert_eq!(runs(&caps)[0].1.at("FontCaps"), &Engine::Int(2));
    // ß has no one-letter capital: it is kept.
    let eszett = one(
        "ß",
        CharacterStyle {
            caps: Caps::AllCaps,
            ..noto40()
        },
    );
    assert_eq!(eszett.ink, one("ß", noto40()).ink);
}

#[test]
fn underline_and_strikethrough_run_under_and_through_the_span() {
    // Noto Sans' underline is centered 0.304 em down, 0.05 em thick: at 40 px, 11.16 to 13.16 px
    // under the baseline (at 100), so the layer reaches the row from 113 to 114.
    let plain = one("a  b", noto40());
    let lined = one(
        "a  b",
        CharacterStyle {
            underline: true,
            strikethrough: true,
            ..noto40()
        },
    );
    assert_eq!(lined.ink, plain.ink, "the ink box leaves the lines out");
    let bottom = lined.top + (lined.pixels.len() / lined.width) as i32;
    assert_eq!(bottom, 114);
    // Between the letters, only the lines: the strikethrough at half the x-height (10.72 px up),
    // the underline below. The column halfway along.
    let x = lined.width / 2;
    let alpha = |y: i32| lined.pixels[(y - lined.top) as usize * lined.width + x][3];
    assert_eq!((alpha(89), alpha(112)), (255, 255));
    assert_eq!((alpha(80), alpha(100)), (0, 0));
    let style = &runs(&lined)[0].1;
    assert_eq!(
        (style.at("Underline"), style.at("Strikethrough")),
        (&Engine::Bool(true), &Engine::Bool(true))
    );
}

#[test]
fn a_superscript_keeps_the_lines_underline() {
    // The underline under "x" and a superscript "2" is one line at the normal size's depth and
    // thickness: at 44 px from a baseline at 650, the rows 662 to 664. The expected coverages
    // were read from a PSD file saved by Photoshop with the same text.
    let font = noto();
    let under = CharacterStyle {
        underline: true,
        ..CharacterStyle::new(&font, 44.0)
    };
    let sup = CharacterStyle {
        position: Position::Superscript,
        ..under.clone()
    };
    let w = written_at(Text::new("x", under).then("2", sup), (20.0, 650.0));
    let rows: Vec<i32> = (0..w.pixels.len() / w.width)
        .filter(|&y| (0..w.width).all(|x| w.pixels[y * w.width + x][3] > 0))
        .map(|y| w.top + y as i32)
        .collect();
    assert_eq!(rows, [662, 663, 664]);
    // Coverage down a column, within 8 of Photoshop's
    // (Sazba's rasterizer is different so the partly covered edges can differ slightly.)
    let x = w.width / 2;
    let alpha = |y: i32| w.pixels[(y - w.top) as usize * w.width + x][3];
    for (y, photoshop) in [(662, 191u8), (663, 255), (664, 128)] {
        assert!(
            alpha(y).abs_diff(photoshop) <= 8,
            "{y}: {} vs {photoshop}",
            alpha(y)
        );
    }
}

#[test]
fn faux_styles_in_a_variable_font_are_drawn_with_a_warning() {
    let variable = sazba::Font::from_file(format!(
        "{}/tests/fonts/NotoSans-Variable.ttf",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let variable = sazba::Instance::from(&variable);
    let mut doc = Document::new(Canvas::new(300, 100)).unwrap();
    let plain = Text::new("Hamburg", CharacterStyle::new(&variable, 40.0));
    doc.add(Layer::text(plain, (10.0, 60.0))).unwrap();
    assert!(doc.warnings().is_empty());
    let bold = CharacterStyle {
        faux_bold: true,
        ..CharacterStyle::new(&variable, 40.0)
    };
    let t = Text::new("Ham", CharacterStyle::new(&variable, 40.0)).then("burg", bold);
    doc.add(Layer::text(t, (10.0, 60.0))).unwrap();
    assert_eq!(
        doc.warnings(),
        [Warning::FauxStyleInVariableFont {
            layer: "Hamburg".into()
        }]
    );
    assert!(doc.warnings()[0].to_string().contains("variable font"));
    // Drawn bold, and written so.
    let w = written(Text::new(
        "Hamburg",
        CharacterStyle {
            faux_bold: true,
            ..CharacterStyle::new(&variable, 40.0)
        },
    ));
    let regular = one("Hamburg", CharacterStyle::new(&variable, 40.0));
    assert!(w.ink[2] - w.ink[0] > regular.ink[2] - regular.ink[0]);
    assert_eq!(runs(&w)[0].1.at("FauxBold"), &Engine::Bool(true));
}
