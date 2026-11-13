//! Rendering: shaped lines to coverage masks, on the fonts in `tests/fonts` (OFL).

// A failing test panics, as tests should.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sazba::{Font, Instance, Language, Mask, render, shape};

fn instance(name: &str) -> Instance {
    let path = format!("{}/tests/fonts/{name}", env!("CARGO_MANIFEST_DIR"));
    Font::from_file(path, 0)
        .unwrap_or_else(|e| panic!("test font {name} can't be loaded: {e}"))
        .default_instance()
}

/// `text` shaped and rendered with `instance` at `size` px from `origin`.
fn rendered(instance: &Instance, text: &str, size: f32, origin: (f32, f32)) -> Mask {
    let glyphs = shape(instance, text, &[] as &[(&str, u32)], Language::EnglishUsa).unwrap();
    render(instance, &glyphs, size, origin).unwrap()
}

/// The ink, in pixels' worth.
fn ink(mask: &Mask) -> f64 {
    mask.coverage.iter().map(|&v| f64::from(v) / 255.0).sum()
}

/// The largest coverage in the mask's top row.
fn top_row(mask: &Mask) -> u8 {
    (0..mask.width as i32)
        .map(|x| mask.at(mask.left + x, mask.top))
        .max()
        .unwrap_or(0)
}

#[test]
fn the_mask_is_the_box_of_the_ink_its_edges_partly_covered() {
    // Noto Sans's H, 100 px from the baseline at y 100: its top, the cap height, at y 28.6. The
    // mask's top row is the pixel from 28 to 29, 0.4 covered.
    let f = instance("NotoSans-Regular.ttf");
    let mask = rendered(&f, "H", 100.0, (10.0, 100.0));
    assert_eq!((mask.top, mask.top + mask.height as i32), (28, 100));
    assert_eq!(mask.coverage.len(), (mask.width * mask.height) as usize);
    assert!(top_row(&mask).abs_diff(102) <= 3, "{}", top_row(&mask));
    // Inside a stem, full; outside the box, nothing.
    assert_eq!(mask.at(mask.left + 2, 60), 255);
    assert_eq!(mask.at(mask.left - 1, 60), 0);
}

#[test]
fn cff_and_cff2_outlines_render_at_their_cap_height() {
    // Source Sans (CFF): cap height 656, so the top edge at y 34.4, its row 0.6 covered.
    let mask = rendered(&instance("CffSans-Subset.otf"), "H", 100.0, (10.0, 100.0));
    assert_eq!((mask.top, top_row(&mask).abs_diff(153) <= 3), (34, true));
    // Source Serif (CFF2): cap height 670, a whole pixel: the top row is full.
    let mask = rendered(
        &instance("Cff2Serif-Variable.otf"),
        "H",
        100.0,
        (10.0, 100.0),
    );
    assert_eq!((mask.top, top_row(&mask)), (33, 255));
}

#[test]
fn glyphs_are_placed_at_their_exact_position() {
    // Half a pixel to the right: the mask starts a pixel later, with the same ink.
    let f = instance("NotoSans-Regular.ttf");
    let a = rendered(&f, "l", 100.0, (10.0, 100.0));
    let b = rendered(&f, "l", 100.0, (10.5, 100.0));
    assert_eq!(b.left, a.left + 1);
    assert_ne!(a.coverage, b.coverage);
    assert!(
        (ink(&a) - ink(&b)).abs() < 0.5,
        "{} vs {}",
        ink(&a),
        ink(&b)
    );
    // Twice the size, four times the ink.
    let big = rendered(&f, "l", 200.0, (10.0, 200.0));
    assert!(
        (ink(&big) / ink(&a) - 4.0).abs() < 0.01,
        "{}",
        ink(&big) / ink(&a)
    );
}

#[test]
fn a_line_is_set_glyph_after_glyph() {
    // "ll" is as wide as one l and an advance, with twice the ink.
    let f = instance("NotoSans-Regular.ttf");
    let one = rendered(&f, "l", 100.0, (0.0, 100.0));
    let two = rendered(&f, "ll", 100.0, (0.0, 100.0));
    let advance =
        shape(&f, "l", &[] as &[(&str, u32)], Language::EnglishUsa).unwrap()[0].advance * 100.0;
    assert!((two.width as f32 - one.width as f32 - advance).abs() <= 1.0);
    assert!((ink(&two) - 2.0 * ink(&one)).abs() < 0.5);
    // Arabic and Japanese render too.
    for (font, text) in [
        ("NotoSansArabic-Medium.ttf", "سلام"),
        ("NotoSansJP-Regular.ttf", "日本"),
    ] {
        assert!(
            ink(&rendered(&instance(font), text, 50.0, (0.0, 50.0))) > 100.0,
            "{font}"
        );
    }
}

#[test]
fn a_variable_font_is_rendered_at_its_location() {
    // Noto Sans's l at weight 900 has seven times the ink of its l at 100.
    let font = Font::from_file(
        format!(
            "{}/tests/fonts/NotoSans-Variable.ttf",
            env!("CARGO_MANIFEST_DIR")
        ),
        0,
    )
    .unwrap();
    let l = |wght: f32| {
        ink(&rendered(
            &font.instance(&[("wght", wght)]),
            "l",
            100.0,
            (0.0, 100.0),
        ))
    };
    assert!(l(900.0) > 7.0 * l(100.0), "{} vs {}", l(900.0), l(100.0));
}

#[test]
fn text_without_ink_gives_an_empty_mask() {
    let f = instance("NotoSans-Regular.ttf");
    let empty = Mask {
        left: 0,
        top: 0,
        width: 0,
        height: 0,
        coverage: Vec::new(),
    };
    assert_eq!(rendered(&f, "  ", 100.0, (5.0, 5.0)), empty);
    assert_eq!(render(&f, &[], 100.0, (5.0, 5.0)).unwrap(), empty);
    assert_eq!(empty.at(0, 0), 0);
}

#[test]
fn bad_sizes_and_origins_are_refused() {
    let f = instance("NotoSans-Regular.ttf");
    let glyphs = shape(&f, "H", &[] as &[(&str, u32)], Language::EnglishUsa).unwrap();
    for (size, origin) in [
        (0.0, (0.0, 0.0)),
        (-5.0, (0.0, 0.0)),
        (f32::NAN, (0.0, 0.0)),
        (12.0, (f32::INFINITY, 0.0)),
    ] {
        assert!(
            render(&f, &glyphs, size, origin).is_err(),
            "{size} {origin:?}"
        );
    }
    // 20000 px type: an H over 64 megapixels.
    let e = render(&f, &glyphs, 20000.0, (0.0, 0.0))
        .unwrap_err()
        .to_string();
    assert!(e.contains("64-megapixel"), "{e}");
    let e = render(&f, &glyphs, 12.0, (3e9, 0.0))
        .unwrap_err()
        .to_string();
    assert!(e.contains("too far"), "{e}");
}
