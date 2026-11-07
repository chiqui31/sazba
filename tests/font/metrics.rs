//! Metrics: vertical metrics in em, by Photoshop's rules.

use super::*;
use sazba::MetricsSource;

/// Whether `a` and `b` are equal to within rounding.
fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

/// A test font's bytes with the 16-bit values `edits` (table, offset in it, value) written in.
fn edited(name: &str, edits: &[(&[u8; 4], usize, i16)]) -> Font {
    let mut data = std::fs::read(path(name)).unwrap();
    for &(tag, at, v) in edits {
        let start = table(&data, tag);
        put(&mut data, start + at, v);
    }
    Font::from_bytes(data, 0).unwrap()
}

#[test]
fn line_metrics_come_from_the_os2_typo_values() {
    // Noto Sans JP: USE_TYPO_METRICS off, typo 880 / -120 / 0 against hhea 1160 / -288 / 0.
    let m = test_font("NotoSansJP-Regular.ttf").metrics();
    assert_eq!(m.source, MetricsSource::Typo);
    assert!(
        near(m.ascent, 0.880) && near(m.descent, 0.120) && near(m.line_gap, 0.0),
        "{m:?}"
    );
    // A descender stored positive is read as meant.
    let m = edited("NotoSansJP-Regular.ttf", &[(b"OS/2", 70, 120)]).metrics();
    assert!(near(m.descent, 0.120), "{m:?}");
}

#[test]
fn line_metrics_fall_back_to_hhea_then_the_bounding_box() {
    // `head` flag 12 asks for hhea's.
    let m = edited("NotoSansJP-Regular.ttf", &[(b"head", 16, 1 << 12)]).metrics();
    assert_eq!(m.source, MetricsSource::Hhea);
    assert!(near(m.ascent, 1.160) && near(m.descent, 0.288), "{m:?}");
    // Empty typo values: hhea's, here 1000 / -250.
    let empty_typo: [(&[u8; 4], usize, i16); 2] = [(b"OS/2", 68, 0), (b"OS/2", 70, 0)];
    let hhea = [(b"hhea", 4, 1000), (b"hhea", 6, -250)];
    let m = edited(
        "NotoSans-Regular.ttf",
        &[empty_typo.as_slice(), &hhea].concat(),
    )
    .metrics();
    assert_eq!(m.source, MetricsSource::Hhea);
    assert!(near(m.ascent, 1.0) && near(m.descent, 0.25), "{m:?}");
    // Both empty: one em split as the bounding box is (1067 / -508), gap 0.2 em.
    let empty_hhea = [(b"hhea", 4, 0), (b"hhea", 6, 0)];
    let m = edited(
        "NotoSans-Regular.ttf",
        &[empty_typo.as_slice(), &empty_hhea].concat(),
    )
    .metrics();
    assert_eq!(m.source, MetricsSource::BoundingBox);
    let top = 1067.0 / (1067.0 + 508.0);
    assert!(
        near(m.ascent, top) && near(m.descent, 1.0 - top) && near(m.line_gap, 0.2),
        "{m:?}"
    );
}

#[test]
fn an_empty_ascent_or_descent_is_measured_on_d_and_p() {
    // No typo ascender: the top of `d` (796 units in Noto Sans JP).
    let m = edited("NotoSansJP-Regular.ttf", &[(b"OS/2", 68, 0)]).metrics();
    assert!(near(m.ascent, m.d_height) && near(m.ascent, 0.796), "{m:?}");
    // No typo descender: the bottom of `p`, below the baseline.
    let m = edited("NotoSansJP-Regular.ttf", &[(b"OS/2", 70, 0)]).metrics();
    assert!(m.descent > 0.15 && m.descent < 0.3, "{m:?}");
}

#[test]
fn heights_are_measured_on_the_outlines() {
    // Noto Sans: the exact tops of X, x and d (714, 536 and 760 units), not their control points.
    let m = test_font("NotoSans-Regular.ttf").metrics();
    assert!(
        near(m.cap_height, 0.714) && near(m.x_height, 0.536) && near(m.d_height, 0.760),
        "{m:?}"
    );
    // A font without X and x (a Korean subset): the bounding box top and half of it.
    let m = test_font("NotoSansKR-Regular.ttf").metrics();
    assert!(
        m.cap_height > 1.0 && near(m.x_height, m.cap_height / 2.0),
        "{m:?}"
    );
}

#[test]
fn the_em_box_is_centered_on_the_declared_cap_height() {
    // Noto Sans: OS/2's cap height 714, so the box spans 0.857 to -0.143.
    let m = test_font("NotoSans-Regular.ttf").metrics();
    assert!(near(m.em_box_top, 0.5 + 0.714 / 2.0), "{m:?}");
    // No declared cap height: the lower of the tops of H and O, H's 714.
    let m = edited("NotoSans-Regular.ttf", &[(b"OS/2", 88, 0)]).metrics();
    assert!(near(m.em_box_top, 0.5 + 0.714 / 2.0), "{m:?}");
}

#[test]
fn the_underline_comes_from_each_outline_formats_own_source() {
    // `post`'s position and thickness written in a copy, and `head`'s yMin moved to -600.
    let with_post = |name: &str, position: i16, thickness: i16| {
        edited(
            name,
            &[
                (b"post", 8, position),
                (b"post", 10, thickness),
                (b"head", 38, -600),
            ],
        )
        .metrics()
    };
    let underline = |m: sazba::Metrics| {
        (
            (m.underline_position * 1000.0).round(),
            (m.underline_thickness * 1000.0).round(),
        )
    };
    // TrueType: `post`'s position is the line's center; a thickness of 0 is drawn 0.05 em and
    // keeps the position. The line is centered against `head`'s bounding box.
    let m = with_post("NotoSans-Regular.ttf", -250, 120);
    assert_eq!(underline(m), (250.0, 120.0));
    assert!(
        near(m.underline_bbox_bottom, 0.6) && near(m.bbox_bottom, 0.6),
        "{m:?}"
    );
    assert_eq!(m.underline_center().map(|c| near(c, 0.425)), Some(true));
    assert_eq!(
        underline(with_post("NotoSans-Regular.ttf", -250, 0)),
        (250.0, 50.0)
    );
    // CFF: the top DICT's position (75 units down) and default thickness; `post` is ignored.
    // The line is centered against the CFF FontBBox (295 units down), not `head`'s.
    let m = with_post("CffSans-Subset.otf", -200, 120);
    assert_eq!(underline(m), (75.0, 50.0));
    assert!(
        near(m.underline_bbox_bottom, 0.295) && near(m.bbox_bottom, 0.6),
        "{m:?}"
    );
    // CFF2: `post`'s position is the line's top, so its center is half the thickness lower.
    let cff2 = "Cff2Serif-Variable.otf";
    assert_eq!(underline(with_post(cff2, -50, 50)), (75.0, 50.0));
    assert_eq!(underline(with_post(cff2, -50, 120)), (110.0, 120.0));
    assert_eq!(underline(with_post(cff2, -50, 0)), (50.0, 50.0));
}

#[test]
fn an_underline_below_the_bounding_box_isnt_drawn() {
    // Noto Sans JP: 125 units down; its bounding box reaches lower.
    let m = test_font("NotoSansJP-Regular.ttf").metrics();
    assert!(m.underline_center().is_some(), "{m:?}");
    // The box raised to 100 units down, above the underline.
    let m = edited("NotoSansJP-Regular.ttf", &[(b"head", 38, -100)]).metrics();
    assert_eq!(m.underline_center(), None, "{m:?}");
}

#[test]
fn the_strikethrough_is_centered_on_half_the_x_height() {
    let m = test_font("NotoSans-Regular.ttf").metrics();
    assert!(near(m.strikethrough_center(), 0.536 / 2.0), "{m:?}");
}

#[test]
fn a_variable_font_is_measured_at_its_location() {
    // Noto Sans's x grows with the weight: 528, 536 and 553 units at 100, 400 and 900.
    let f = variable();
    let x_height = |wght: f32| f.instance(&[("wght", wght)]).metrics().x_height;
    assert!(near(x_height(100.0), 0.528) && near(x_height(900.0), 0.553));
    assert_eq!(f.instance(&[("wght", 400.0)]).metrics(), f.metrics());
}
