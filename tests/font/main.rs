//! Fonts: loading, validation, names, variation axes, instances, metrics and coverage, on the
//! fonts in `tests/fonts` (OFL). One test program, a module per topic; the helpers they share are
//! here.

// A failing test panics, as tests should.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod instances;
mod loading;
mod metrics;

use sazba::Font;

fn path(name: &str) -> String {
    format!("{}/tests/fonts/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn test_font(name: &str) -> Font {
    Font::from_file(path(name), 0)
        .unwrap_or_else(|e| panic!("test font {name} can't be loaded: {e}"))
}

/// Where table `tag`'s record (tag, checksum, offset, length) is in a font file's table directory.
fn record(data: &[u8], tag: &[u8; 4]) -> usize {
    let count = usize::from(u16::from_be_bytes([data[4], data[5]]));
    (0..count)
        .map(|i| 12 + 16 * i)
        .find(|&r| &data[r..r + 4] == tag)
        .expect("table")
}

/// Where table `tag` starts in a font file.
fn table(data: &[u8], tag: &[u8; 4]) -> usize {
    let record = record(data, tag);
    u32::from_be_bytes(data[record + 8..record + 12].try_into().unwrap()) as usize
}

/// Writes `v` at byte `at` of a font file, big-endian as every OpenType value.
fn put(data: &mut [u8], at: usize, v: i16) {
    data[at..at + 2].copy_from_slice(&v.to_be_bytes());
}

fn refusal(data: Vec<u8>) -> String {
    Font::from_bytes(data, 0).expect_err("refused").to_string()
}

/// The variable test font: Noto Sans, axes `wght` 100–900 and `wdth` 62.5–100.
fn variable() -> Font {
    test_font("NotoSans-Variable.ttf")
}
