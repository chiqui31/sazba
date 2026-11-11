//! Blend modes: the W3C Compositing and PDF (ISO 32000-2) formulas. A source pixel goes onto
//! what lies beneath it in two steps: the mode's formula gives the color where both are opaque,
//! then the source's alpha mixes that in.

use super::BlendMode;

impl BlendMode {
    /// The blended channel of `under` and `over`, each 0 to 1, where both are opaque.
    fn channel(self, under: f32, over: f32) -> f32 {
        match self {
            BlendMode::Normal => over,
            BlendMode::Multiply => under * over,
            BlendMode::Screen => under + over - under * over,
            BlendMode::Overlay => {
                if under <= 0.5 {
                    2.0 * under * over
                } else {
                    1.0 - 2.0 * (1.0 - under) * (1.0 - over)
                }
            }
        }
    }

    /// The effect descriptor's name of the mode (`BlnM`).
    pub(crate) fn key(self) -> &'static str {
        match self {
            BlendMode::Normal => "normal",
            BlendMode::Multiply => "multiply",
            BlendMode::Screen => "screen",
            BlendMode::Overlay => "overlay",
        }
    }
}

/// Straight-alpha `over` onto straight-alpha `under` in `mode`, its alpha scaled by `opacity`,
/// the colors mixed in the space of `gamma` (see [`encode`]; 1 mixes the stored values). Each
/// channel is 0 to 1.
pub(super) fn composite(
    mode: BlendMode,
    under: [f32; 4],
    over: [f32; 4],
    opacity: f32,
    gamma: f32,
) -> [f32; 4] {
    let (below, above) = (under[3], over[3] * opacity);
    if above <= 0.0 {
        return under;
    }
    let total = above + below * (1.0 - above);
    if total <= 0.0 {
        return [0.0; 4];
    }
    // The result's shares: what is beneath alone, the source alone, and both (the mode's color).
    let only_under = (1.0 - above) * below / total;
    let only_over = (1.0 - below) * above / total;
    let both = above * below / total;
    let channel = |i: usize| {
        let (u, o) = (under[i], over[i]);
        let b = mode.channel(u, o);
        let g = |v: f32| encode(v, gamma);
        decode(only_under * g(u) + only_over * g(o) + both * g(b), gamma)
    };
    [channel(0), channel(1), channel(2), total]
}

/// `a` to `b` by `k`, both straight-alpha, the colors weighted by their alpha and mixed in the
/// space of `gamma` (see [`encode`]).
pub(super) fn mix(a: [f32; 4], b: [f32; 4], k: f32, gamma: f32) -> [f32; 4] {
    let alpha = a[3] + (b[3] - a[3]) * k;
    if alpha <= 0.0 {
        return [0.0; 4];
    }
    let channel = |c: usize| {
        let (from, to) = (encode(a[c], gamma) * a[3], encode(b[c], gamma) * b[3]);
        decode((from + (to - from) * k) / alpha, gamma)
    };
    [channel(0), channel(1), channel(2), alpha]
}

/// A stored sRGB value in the space colors are mixed in: linear light raised to 1 / `gamma`, or
/// the value itself when `gamma` is 1.
fn encode(v: f32, gamma: f32) -> f32 {
    if gamma == 1.0 {
        v
    } else {
        srgb_to_linear(v.max(0.0)).powf(1.0 / gamma)
    }
}

/// The inverse of [`encode`].
fn decode(v: f32, gamma: f32) -> f32 {
    if gamma == 1.0 {
        v
    } else {
        linear_to_srgb(v.max(0.0).powf(gamma))
    }
}

/// An sRGB value, 0 to 1, in linear light.
pub(crate) fn srgb_to_linear(v: f32) -> f32 {
    if v <= 0.040_45 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// A linear-light value, 0 to 1, in sRGB.
pub(crate) fn linear_to_srgb(v: f32) -> f32 {
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn over(mode: BlendMode, under: [u8; 3], src: [u8; 3], opacity: f32) -> [u8; 3] {
        let f = |v: u8| f32::from(v) / 255.0;
        let u = [f(under[0]), f(under[1]), f(under[2]), 1.0];
        let s = [f(src[0]), f(src[1]), f(src[2]), 1.0];
        let c = composite(mode, u, s, opacity, 1.0);
        std::array::from_fn(|i| (c[i] * 255.0).round() as u8)
    }

    #[test]
    fn modes_blend_over_an_opaque_backdrop() {
        assert_eq!(
            over(BlendMode::Normal, [10, 20, 30], [200, 100, 50], 1.0),
            [200, 100, 50]
        );
        assert_eq!(
            over(BlendMode::Multiply, [100, 100, 100], [200, 200, 200], 1.0),
            [78, 78, 78]
        );
        assert_eq!(
            over(BlendMode::Screen, [100, 100, 100], [200, 100, 50], 0.5),
            [161, 130, 115]
        );
        // Overlay with a mid gray leaves what is beneath as it is.
        assert_eq!(
            over(BlendMode::Overlay, [64, 192, 128], [128, 128, 128], 1.0),
            [64, 192, 128]
        );
    }

    #[test]
    fn over_nothing_the_source_shows_whatever_the_mode() {
        for mode in [
            BlendMode::Normal,
            BlendMode::Multiply,
            BlendMode::Screen,
            BlendMode::Overlay,
        ] {
            let out = composite(mode, [0.0; 4], [0.2, 0.4, 0.6, 0.5], 1.0, 1.45);
            assert!(
                out.iter()
                    .zip([0.2, 0.4, 0.6, 0.5])
                    .all(|(a, b)| (a - b).abs() < 1e-5),
                "{mode:?}: {out:?}"
            );
        }
    }
}
