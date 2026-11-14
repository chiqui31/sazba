//! Instances: a font at one location of its design space.

use super::*;

/// The axis values of `f`'s instance at `settings`.
fn values(f: &Font, settings: &[(&str, f32)]) -> Vec<(String, f32)> {
    f.instance(settings).values().to_vec()
}

/// Owned `(tag, value)` pairs, to compare with [`Instance::values`].
fn pairs(v: &[(&str, f32)]) -> Vec<(String, f32)> {
    v.iter().map(|&(t, x)| (t.to_string(), x)).collect()
}

#[test]
fn a_static_font_has_only_its_default_instance() {
    let f = test_font("NotoSans-Regular.ttf");
    let i = f.instance(&[("wght", 700.0)]);
    assert!(i.is_default() && i.values().is_empty());
    assert_eq!(i, Instance::from(&f));
    assert_eq!(i.font(), &f);
}

#[test]
fn every_axis_has_a_value_the_default_unless_set() {
    let f = variable();
    let default = Instance::from(&f);
    assert!(default.is_default());
    assert_eq!(default.values(), pairs(&[("wght", 400.0), ("wdth", 100.0)]));
    let bold = f.instance(&[("wght", 700.0)]);
    assert!(!bold.is_default());
    assert_eq!(bold.values(), pairs(&[("wght", 700.0), ("wdth", 100.0)]));
    // Setting an axis to its default is the default instance.
    assert_eq!(f.instance(&[("wght", 400.0)]), default);
    assert!(f.instance(&[("wght", 400.0)]).is_default());
}

#[test]
fn instances_are_equal_at_the_same_location_of_the_same_font() {
    let f = variable();
    assert_eq!(
        f.instance(&[("wght", 700.0)]),
        f.instance(&[("wght", 700.0)])
    );
    assert_ne!(
        f.instance(&[("wght", 700.0)]),
        f.instance(&[("wght", 800.0)])
    );
    // Owned tags work as well as borrowed ones.
    assert_eq!(
        f.instance(&[("wght".to_string(), 700.0)]),
        f.instance(&[("wght", 700.0)])
    );
    // The same location of another load of the file is another font's.
    assert_ne!(
        f.instance(&[("wght", 700.0)]),
        variable().instance(&[("wght", 700.0)])
    );
}

#[test]
fn values_are_clamped_to_the_axis_range() {
    let f = variable();
    assert_eq!(
        f.instance(&[("wght", 1900.0)]),
        f.instance(&[("wght", 900.0)])
    );
    assert_eq!(
        values(&f, &[("wght", 1900.0)]),
        pairs(&[("wght", 900.0), ("wdth", 100.0)])
    );
    assert_eq!(
        values(&f, &[("wdth", 10.0)]),
        pairs(&[("wght", 400.0), ("wdth", 62.5)])
    );
}

#[test]
fn the_last_value_of_a_tag_wins() {
    let f = variable();
    let at = f.instance(&[("wght", 1.0), ("wdth", 75.0), ("wght", 900.0)]);
    assert_eq!(at, f.instance(&[("wdth", 75.0), ("wght", 900.0)]));
    assert_eq!(at.values(), pairs(&[("wght", 900.0), ("wdth", 75.0)]));
}

#[test]
fn bad_settings_are_ignored() {
    let f = variable();
    let default = Instance::from(&f);
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(f.instance(&[("wght", bad)]), default, "{bad}");
    }
    // Not one of the font's axes, or not a tag: too long, empty, a space first or inside, not
    // ASCII. "wgh" is the tag "wgh ", another axis.
    for tag in ["zzzz", "weight", "", " wgh", "w gh", "wgh", "wéi"] {
        assert_eq!(f.instance(&[(tag, 700.0)]), default, "{tag:?}");
    }
    // A bad setting doesn't spoil the good ones.
    assert_eq!(
        f.instance(&[("wght", 700.0), ("wght", f32::NAN), ("weight", 1.0)]),
        f.instance(&[("wght", 700.0)])
    );
}

#[test]
fn a_named_style_is_the_instance_at_its_location() {
    let f = variable();
    assert_eq!(
        f.named_instance("Black").unwrap(),
        f.instance(&[("wght", 900.0), ("wdth", 100.0)])
    );
    let e = f.named_instance("Heavy").unwrap_err().to_string();
    assert!(
        e.contains("no style \"Heavy\", only Thin, ExtraLight"),
        "{e}"
    );
    let e = test_font("NotoSans-Regular.ttf")
        .named_instance("Black")
        .unwrap_err();
    assert!(e.to_string().contains("isn't variable"), "{e}");
}
