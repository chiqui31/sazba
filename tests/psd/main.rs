//! PSD files: written, then read back by a small reader of the format, here. One test program,
//! a module per kind of layer.

// A failing test panics, as tests should.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod raster;
mod reader;
mod styles;
mod text;

use sazba::Image;

/// An image filled with one RGBA colour.
pub fn solid(left: i32, top: i32, width: u32, height: u32, rgba: [u8; 4]) -> Image {
    Image {
        left,
        top,
        width,
        height,
        pixels: rgba.repeat((width * height) as usize),
    }
}

/// Channel `c` of an image's pixels.
pub fn plane(image: &Image, c: usize) -> Vec<u8> {
    image.pixels.iter().skip(c).step_by(4).copied().collect()
}
