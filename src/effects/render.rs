//! Drawing a layer with its effects onto what lies beneath it, or into the layer itself.
//!
//! * **Order.** Bottom to top: drop shadows, outer glows, the outside part of strokes, then the
//!   layer with the inside part of strokes over it. Of several effects of a kind, the first
//!   listed is on top. Effects blend with what lies beneath in their own modes; the layer mixes
//!   its colors in its own space (the text gamma for type). The layer's opacity fades the whole
//!   stack.
//! * **Shapes.** Every effect is drawn from the layer's alpha. Strokes and spread measure
//!   distance by a 5 × 5 chamfer; soft falloffs are two box blurs, a tent. A drop shadow is
//!   computed where the layer is, then moved by whole pixels.
//! * **Contours and noise.** A contour reshapes an effect's coverage; noise moves it by a fixed
//!   pattern of the canvas's pixels, the same for every effect.

use super::blend::{composite, mix};
use super::contour::{self, ENTRIES};
use super::{
    BlendMode, Contour, DropShadow, Effect, GlobalLight, GlowTechnique, OuterGlow, Stroke,
    StrokePosition,
};
use crate::{Error, Image, Result};

/// The largest area an effect is computed over, in pixels: 64 megapixels, a safety limit.
const MAX_PIXELS: u64 = 64 << 20;

/// The alpha above which a pixel belongs to the layer's shape: half an 8-bit step.
const INSIDE: f32 = 0.5 / 255.0;

/// The chamfer distance of a pixel no seed reaches.
const UNREACHED: f32 = 1e20;

/// The distance from the shape given to pixels past the area where it was measured.
const FAR: f32 = 1e9;

/// How fast a fading effect comes in with its coverage before the contour: fully at 12 %.
const FRINGE_SLOPE: f32 = 1.0 / 0.12;

/// Fewer values than this in a pass are set on one thread.
const PARALLEL_MIN: usize = 1 << 16;

/// The most threads a pass uses.
const MAX_THREADS: usize = 16;

/// A rectangle of whole pixels on the canvas, `x0..x1` × `y0..y1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rect {
    x0: i64,
    y0: i64,
    x1: i64,
    y1: i64,
}

impl Rect {
    fn width(&self) -> usize {
        (self.x1 - self.x0).max(0) as usize
    }

    fn height(&self) -> usize {
        (self.y1 - self.y0).max(0) as usize
    }

    fn area(&self) -> u64 {
        self.width() as u64 * self.height() as u64
    }

    fn is_empty(&self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }

    fn intersect(&self, o: &Rect) -> Rect {
        Rect {
            x0: self.x0.max(o.x0),
            y0: self.y0.max(o.y0),
            x1: self.x1.min(o.x1),
            y1: self.y1.min(o.y1),
        }
    }

    fn union(&self, o: &Rect) -> Rect {
        Rect {
            x0: self.x0.min(o.x0),
            y0: self.y0.min(o.y0),
            x1: self.x1.max(o.x1),
            y1: self.y1.max(o.y1),
        }
    }

    fn inflate(&self, d: i64) -> Rect {
        Rect {
            x0: self.x0 - d,
            y0: self.y0 - d,
            x1: self.x1 + d,
            y1: self.y1 + d,
        }
    }

    fn moved(&self, (dx, dy): (i64, i64)) -> Rect {
        Rect {
            x0: self.x0 + dx,
            y0: self.y0 + dy,
            x1: self.x1 + dx,
            y1: self.y1 + dy,
        }
    }

    /// The index of canvas pixel (`x`, `y`) in a buffer over the rectangle, row by row; `None`
    /// outside it.
    fn index(&self, x: i64, y: i64) -> Option<usize> {
        let inside = (self.x0..self.x1).contains(&x) && (self.y0..self.y1).contains(&y);
        inside.then(|| (y - self.y0) as usize * self.width() + (x - self.x0) as usize)
    }

    /// Every pixel, row by row.
    fn pixels(&self) -> impl Iterator<Item = (i64, i64)> + use<> {
        let r = *self;
        (r.y0..r.y1).flat_map(move |y| (r.x0..r.x1).map(move |x| (x, y)))
    }
}

/// One value per pixel of a rectangle, row by row.
#[derive(Clone)]
struct Map {
    rect: Rect,
    v: Vec<f32>,
}

impl Map {
    fn w(&self) -> usize {
        self.rect.width()
    }

    fn h(&self) -> usize {
        self.rect.height()
    }

    /// The value at (`x`, `y`) counted from the map's corner; 0 outside it.
    fn get(&self, x: i64, y: i64) -> f32 {
        let (w, h) = (self.w() as i64, self.h() as i64);
        if (0..w).contains(&x) && (0..h).contains(&y) {
            self.v[(y * w + x) as usize]
        } else {
            0.0
        }
    }

    /// Every value through `f`.
    fn map(mut self, f: impl Fn(f32) -> f32) -> Map {
        self.v.iter_mut().for_each(|v| *v = f(*v));
        self
    }

    /// The values over `to`, `fill` where the map doesn't reach.
    fn crop(&self, to: Rect, fill: f32) -> Vec<f32> {
        to.pixels()
            .map(|(x, y)| self.rect.index(x, y).map_or(fill, |i| self.v[i]))
            .collect()
    }
}

/// Fills `out`, `w` values a row, by `f(y, row)` for each row: in blocks of rows on scoped
/// threads for a large buffer. Each row depends only on its own arguments, so the result doesn't
/// depend on the threads.
fn for_rows<T: Send>(out: &mut [T], w: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    if w == 0 {
        return;
    }
    let threads = if out.len() < PARALLEL_MIN {
        1
    } else {
        std::thread::available_parallelism()
            .map_or(1, |n| n.get())
            .clamp(1, MAX_THREADS)
    };
    if threads == 1 {
        out.chunks_mut(w).enumerate().for_each(|(y, row)| f(y, row));
        return;
    }
    let block = (out.len() / w).div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        for (b, rows) in out.chunks_mut(block * w).enumerate() {
            let f = &f;
            scope.spawn(move || {
                rows.chunks_mut(w)
                    .enumerate()
                    .for_each(|(k, row)| f(b * block + k, row));
            });
        }
    });
}

/// The 5 × 5 chamfer distance: each pixel's least `start` value plus the length of the path to
/// it, by steps of 1 (sideways), √2 (diagonal) and √5 (a knight's move). `start` is
/// [`UNREACHED`] away from the seeds, so partly covered seeds can start at their edge's offset.
/// Two passes: forward from the neighbors already visited, then backward.
fn chamfer(mut d: Vec<f32>, w: usize, h: usize) -> Vec<f32> {
    const R2: f32 = std::f32::consts::SQRT_2;
    const R5: f32 = 2.236_068;
    const BEHIND: [(i64, i64, f32); 8] = [
        (-1, 0, 1.0),
        (-1, -1, R2),
        (0, -1, 1.0),
        (1, -1, R2),
        (-1, -2, R5),
        (1, -2, R5),
        (-2, -1, R5),
        (2, -1, R5),
    ];
    let (wi, hi) = (w as i64, h as i64);
    let mut relax = |x: i64, y: i64, dir: i64| {
        let here = (y * wi + x) as usize;
        for &(ox, oy, step) in &BEHIND {
            let (nx, ny) = (x + dir * ox, y + dir * oy);
            if (0..wi).contains(&nx) && (0..hi).contains(&ny) {
                let via = d[(ny * wi + nx) as usize] + step;
                if via < d[here] {
                    d[here] = via;
                }
            }
        }
    };
    for y in 0..hi {
        for x in 0..wi {
            relax(x, y, 1);
        }
    }
    for y in (0..hi).rev() {
        for x in (0..wi).rev() {
            relax(x, y, -1);
        }
    }
    d
}

/// The distance from each pixel's center outside the shape to its edge; -0.5 on the shape.
fn distance_outside(s: &Map) -> Vec<f32> {
    let on = |a: f32| a > INSIDE;
    // A seed starts at its edge's offset, 1 - its coverage.
    let start =
        s.v.iter()
            .map(|&a| if on(a) { 1.0 - a.min(1.0) } else { UNREACHED })
            .collect();
    let d = chamfer(start, s.w(), s.h());
    s.v.iter()
        .zip(d)
        .map(|(&a, d)| if on(a) { -0.5 } else { d - 0.5 })
        .collect()
}

/// The distance from each pixel's center inside the shape to its edge; -0.5 off the shape.
fn distance_inside(s: &Map) -> Vec<f32> {
    let off = |a: f32| a <= INSIDE;
    // Partly covered pixels (with less alpha than their neighbors) are seeds starting at their
    // coverage: a 25 % column puts the edge 0.25 pixels in.
    let cov = local_coverage(s);
    let start =
        s.v.iter()
            .zip(&cov)
            .map(|(&a, &c)| {
                if off(a) {
                    0.0
                } else if c < 1.0 - INSIDE {
                    c
                } else {
                    UNREACHED
                }
            })
            .collect();
    let d = chamfer(start, s.w(), s.h());
    s.v.iter()
        .zip(d)
        .map(|(&a, d)| if off(a) { -0.5 } else { d - 0.5 })
        .collect()
}

/// Each alpha as a share of the largest in its 3 × 3 neighborhood: an edge's coverage, apart
/// from the fill's own opacity.
fn local_coverage(s: &Map) -> Vec<f32> {
    let w = s.w();
    s.v.iter()
        .enumerate()
        .map(|(i, &a)| {
            if a <= INSIDE {
                return a;
            }
            let (x, y) = ((i % w) as i64, (i / w) as i64);
            let most = (-1..=1)
                .flat_map(|dy| (-1..=1).map(move |dx| (dx, dy)))
                .fold(a, |m, (dx, dy)| m.max(s.get(x + dx, y + dy)));
            (a / most).min(1.0)
        })
        .collect()
}

/// The shape grown by `r` pixels, measured by the 5 × 5 chamfer, its soft edge kept.
fn dilate(s: Map, r: f32) -> Map {
    if r <= 0.0 {
        return s;
    }
    let d = distance_outside(&s);
    let mut out = s;
    for (o, d) in out.v.iter_mut().zip(d) {
        *o = if d < 0.0 {
            // On the shape, partly covered pixels grow by `r` from their own coverage, so a small
            // spread doesn't make every edge pixel opaque.
            (*o + r).min(1.0)
        } else {
            // Beyond it, the coverage of the grown edge, `r` pixels out.
            o.max((r + 0.5 - d).clamp(0.0, 1.0))
        };
    }
    out
}

/// A glow's table: its contour over its range, `v` becoming `contour(min(v / range, 1))`, so
/// that at 50 % a blurred edge's 0.5 is full strength. `None` changes nothing.
fn ranged_table(contour: &Contour, range: f32) -> Option<Vec<f32>> {
    let base = contour::table(contour);
    if range >= 0.999 {
        return base;
    }
    let last = (ENTRIES - 1) as f32;
    let through = |v: f32| base.as_ref().map_or(v, |t| contour::at(t, v));
    Some(
        (0..ENTRIES)
            .map(|k| through((k as f32 / last / range).min(1.0)))
            .collect(),
    )
}

/// The index of canvas pixel (`x`, `y`) in the noise pattern.
fn noise_index(x: i64, y: i64) -> usize {
    let (x, y) = (x as u32, y as u32);
    let a = (y.wrapping_mul(0x64e6d).wrapping_add(0x3039) >> 3) ^ x;
    ((a.wrapping_mul(0x4e6d).wrapping_add(0x3039) >> 3) & 0x3fff) as usize
}

/// The noise pattern's values, from -1 to 1, by a fixed generator.
fn noise_pattern() -> &'static [f32] {
    static PATTERN: std::sync::OnceLock<Vec<f32>> = std::sync::OnceLock::new();
    PATTERN.get_or_init(|| {
        let mut h = 0x9e37_79b9u32;
        (0..0x4000)
            .map(|_| {
                h ^= h << 13;
                h ^= h >> 17;
                h ^= h << 5;
                f32::from((h >> 24) as u8 as i8) / 128.0
            })
            .collect()
    })
}

/// Moves every covered value of `m` by `amount` times the noise pattern; empty pixels stay
/// empty.
fn noise(m: &mut Map, amount: f32) {
    if amount <= 0.0 {
        return;
    }
    let pattern = noise_pattern();
    let rect = m.rect;
    for (v, (x, y)) in m.v.iter_mut().zip(rect.pixels()) {
        if *v > 0.0 {
            let n = pattern.get(noise_index(x, y)).copied().unwrap_or(0.0);
            *v = (*v + amount * n).clamp(0.0, 1.0);
        }
    }
}

/// `m` faded in with `pre`, its coverage before the contour: a contour that starts above 0 paints
/// only as far as the effect reaches, not its whole rectangle.
fn fade_fringe(mut m: Map, pre: &Map) -> Map {
    for (v, p) in m.v.iter_mut().zip(&pre.v) {
        *v = v.min(FRINGE_SLOPE * p);
    }
    m
}

/// How far shadow `s` falls from the layer, away from its light (`light` when it uses the
/// global light): whole pixels.
fn shadow_offset(s: &DropShadow, light: &GlobalLight) -> (i64, i64) {
    let angle = if s.use_global_light {
        light.angle
    } else {
        s.angle
    };
    offset(angle, s.distance)
}

/// How far a shadow lit from `angle` falls at `distance`, away from the light: whole pixels.
fn offset(angle: f32, distance: f32) -> (i64, i64) {
    let a = angle.to_radians();
    (
        (-a.cos() * distance).round() as i64,
        (a.sin() * distance).round() as i64,
    )
}

/// A soft effect's spread: how far the shape grows, and how wide the blur is. The growth is
/// whole pixels, `size × spread` rounded, and the blur takes the rest of the size.
fn spread_split(size: f32, spread: f32) -> (f32, f32) {
    let whole = size.floor();
    let r = (whole * spread + 0.5).floor();
    (r, whole - r)
}

/// The blur of shadows and glows, 2 pixels at least.
fn soft_blur(m: &mut Map, width: f32) {
    if width > 0.0 {
        tent(m, width.max(2.0));
    }
}

/// `m` through table `t`; anti-aliased, the mean of it at thirds of a pixel.
fn reshape(m: Map, t: Option<Vec<f32>>, anti_alias: bool) -> Map {
    match t {
        Some(t) if anti_alias => smooth_contour(&m, &t),
        Some(t) => m.map(|v| contour::at(&t, v)),
        None => m,
    }
}

/// Whether an effect fades in with its coverage: when a pixel beyond the shape would otherwise
/// paint, through a contour that starts above 0, or noise.
fn fades(t: Option<&Vec<f32>>, noise: f32) -> bool {
    t.and_then(|t| t.first()).is_some_and(|&v| v > 0.0) || noise > 0.0
}

/// A drop shadow's coverage: the shape grown, blurred, reshaped and moved, then its noise.
fn shadow_map(shape: &Map, s: &DropShadow, light: &GlobalLight) -> Map {
    let (r, blur) = spread_split(s.size, s.spread);
    let mut m = dilate(shape.clone(), r);
    soft_blur(&mut m, blur);
    let pre = m.clone();
    let t = contour::table(&s.contour);
    let fade = fades(t.as_ref(), s.noise);
    let mut m = reshape(m, t, s.anti_alias);
    m.rect = m.rect.moved(shadow_offset(s, light));
    noise(&mut m, s.noise);
    if fade {
        m = fade_fringe(m, &pre);
    }
    m
}

/// An outer glow's coverage: the shape grown, then blurred (Softer) or ramped by distance
/// (Precise), reshaped over its range, then its noise.
fn glow_map(shape: &Map, g: &OuterGlow) -> Map {
    let (r, falloff) = spread_split(g.size, g.spread);
    let mut m = dilate(shape.clone(), r);
    match g.technique {
        // Measured from outside the glow.
        GlowTechnique::Precise => {
            m = precise_ramp(&m.map(|v| 1.0 - v), falloff).map(|v| 1.0 - v);
        }
        GlowTechnique::Softer => soft_blur(&mut m, falloff),
    }
    let pre = m.clone();
    let t = ranged_table(&g.contour, g.range);
    let fade = fades(t.as_ref(), g.noise);
    m = reshape(m, t, g.anti_alias);
    noise(&mut m, g.noise);
    if fade {
        m = fade_fringe(m, &pre);
    }
    m
}

/// The `w × h` values `v`, rows and columns swapped.
fn transposed(v: &[f32], w: usize, h: usize) -> Vec<f32> {
    (0..w)
        .flat_map(|x| (0..h).map(move |y| v[y * w + x]))
        .collect()
}

/// One line through [`tent`]'s taps, 0 beyond `src`: a box of `n` samples ending at each
/// position, then a box of `n` of those starting at it, both by sliding sums.
fn tent_line(src: &[f32], dst: &mut [f32], n: usize) {
    let len = src.len();
    let sample = |k: usize| src.get(k).map_or(0.0, |v| f64::from(*v));
    // boxes[k]: the sum of src[k + 1 - n ..= k], up to n - 1 samples past the end.
    let mut boxes = Vec::with_capacity(len + n);
    let mut sum = 0.0f64;
    for k in 0..len + n {
        sum += sample(k);
        if k >= n {
            sum -= sample(k - n);
        }
        boxes.push(sum);
    }
    let norm = (n * n) as f64;
    let mut window: f64 = boxes.iter().take(n).sum();
    for (x, d) in dst.iter_mut().enumerate() {
        *d = (window / norm) as f32;
        window += boxes.get(x + n).copied().unwrap_or(0.0) - boxes[x];
    }
}

/// The blur of soft effects, along each axis: two box blurs `w` pixels wide (rounded up to whole
/// pixels, at most 250), half a pixel off center each way, so each tap weighs
/// `(n - |i|) / n²`. A width under 2 pixels doesn't blur.
fn tent(m: &mut Map, w: f32) {
    let n = w.ceil().min(250.0);
    if n < 2.0 || m.v.is_empty() {
        return;
    }
    let n = n as usize;
    let (mw, mh) = (m.w(), m.h());
    let pass = |src: &[f32], width: usize| {
        let mut out = vec![0.0f32; src.len()];
        for_rows(&mut out, width, |y, row| {
            tent_line(&src[y * width..(y + 1) * width], row, n);
        });
        out
    };
    let across = pass(&m.v, mw);
    let down = pass(&transposed(&across, mw, mh), mh);
    m.v = transposed(&down, mh, mw);
}

/// A Precise glow's ramp, 0 to 1 across the shape's edge: it rises by 0.5 over the `1 + size`
/// pixels on each side, by distances measured with a 5 × 5 chamfer, forward through the map and,
/// for sizes over 2 pixels, back. Partly covered pixels stand at their coverage, within a pixel of
/// the edge.
fn precise_ramp(shape: &Map, size: f32) -> Map {
    const R2: f32 = std::f32::consts::SQRT_2;
    const R5: f32 = 2.236_068;
    const R8: f32 = 2.828_427;
    const AROUND: [(i64, i64, f32); 24] = [
        (-2, -2, R8),
        (-1, -2, R5),
        (0, -2, 2.0),
        (1, -2, R5),
        (2, -2, R8),
        (-2, -1, R5),
        (-1, -1, R2),
        (0, -1, 1.0),
        (1, -1, R2),
        (2, -1, R5),
        (-2, 0, 2.0),
        (-1, 0, 1.0),
        (1, 0, 1.0),
        (2, 0, 2.0),
        (-2, 1, R5),
        (-1, 1, R2),
        (0, 1, 1.0),
        (1, 1, R2),
        (2, 1, R5),
        (-2, 2, R8),
        (-1, 2, R5),
        (0, 2, 2.0),
        (1, 2, R5),
        (2, 2, R8),
    ];
    let (w, h) = (shape.w() as i64, shape.h() as i64);
    let full = 1.0 + size;
    let coverage = |i: usize| (shape.v[i].clamp(0.0, 1.0) * 255.0).round() as u8;
    let mut d: Vec<f32> = (0..shape.v.len())
        .map(|i| match coverage(i) {
            0 => -full,
            255 => full,
            a => f32::from(a) / 255.0,
        })
        .collect();
    let update = |d: &mut Vec<f32>, x: i64, y: i64| {
        let i = (y * w + x) as usize;
        let mut v = d[i];
        if v == 0.0 || !matches!(coverage(i), 0 | 255) {
            return;
        }
        let inside = v > 0.0;
        for &(dx, dy, step) in &AROUND {
            let (nx, ny) = (x + dx, y + dy);
            if nx < 0 || ny < 0 || nx >= w || ny >= h {
                continue;
            }
            let n = d[(ny * w + nx) as usize];
            if inside {
                let c = if n > 0.0 { n + step } else { step };
                if c < full && c < v {
                    v = c;
                }
            } else {
                // Outside, a neighbor counts by its coverage, up to one pixel.
                let c = if n < 1.0 { n - step } else { 1.0 - step };
                if c > -full && c > v {
                    v = c;
                }
            }
        }
        d[i] = v;
    };
    for y in 0..h {
        for x in 0..w {
            update(&mut d, x, y);
        }
    }
    if size > 2.0 {
        for y in (0..h).rev() {
            for x in (0..w).rev() {
                update(&mut d, x, y);
            }
        }
    }
    Map {
        rect: shape.rect,
        v: d.iter()
            .map(|v| (0.5 + 0.5 * v / full).clamp(0.0, 1.0))
            .collect(),
    }
}

/// An anti-aliased contour: per pixel, the mean of table `t` at nine points, at thirds of the
/// way to the next pixels.
fn smooth_contour(m: &Map, t: &[f32]) -> Map {
    const THIRDS: [f32; 3] = [0.0, 0.33, 0.66];
    let mut out = vec![0.0; m.v.len()];
    for_rows(&mut out, m.w(), |y, row| {
        let y = y as i64;
        for (x, o) in row.iter_mut().enumerate() {
            let x = x as i64;
            let (a, b, c, d) = (
                m.get(x, y),
                m.get(x + 1, y),
                m.get(x, y + 1),
                m.get(x + 1, y + 1),
            );
            if a == b && a == c && a == d {
                *o = contour::at(t, a);
                continue;
            }
            let mut sum = 0.0;
            for s in THIRDS {
                let (p, q) = (a + (c - a) * s, b + (d - b) * s);
                for u in THIRDS {
                    sum += contour::at(t, p + (q - p) * u);
                }
            }
            *o = sum / 9.0;
        }
    });
    Map {
        rect: m.rect,
        v: out,
    }
}

/// A stroke's width inside the shape and outside it.
fn stroke_widths(s: &Stroke) -> (f32, f32) {
    match s.position {
        StrokePosition::Outside => (0.0, s.size),
        StrokePosition::Inside => (s.size, 0.0),
        StrokePosition::Center => (s.size / 2.0, s.size / 2.0),
    }
}

/// How far an enabled effect reaches past the layer's shape, before a shadow is moved.
fn reach(e: &Effect) -> f32 {
    match e {
        Effect::DropShadow(s) => s.size,
        Effect::OuterGlow(g) => g.size,
        Effect::Stroke(s) => s.size,
    }
}

/// An RGBA pixel of 8-bit values, as 0 to 1.
fn unit(p: &[u8]) -> [f32; 4] {
    std::array::from_fn(|i| f32::from(p.get(i).copied().unwrap_or(0)) / 255.0)
}

/// An RGB color as 0 to 1, opaque.
fn opaque(c: [u8; 3]) -> [f32; 4] {
    [
        f32::from(c[0]) / 255.0,
        f32::from(c[1]) / 255.0,
        f32::from(c[2]) / 255.0,
        1.0,
    ]
}

/// `image` with its enabled `effects` drawn in, over nothing, as Photoshop's Rasterize Layer
/// Style makes it: the layer's colors mixed in the space of `gamma`, the whole faded by
/// `opacity`, cropped to what isn't transparent. Fails as [`draw`] does, or when the image
/// would be over 64 megapixels.
pub(crate) fn bake(
    image: &Image,
    effects: &[Effect],
    light: &GlobalLight,
    opacity: f32,
    gamma: f32,
) -> Result<Image> {
    // What the effects reach: the layer grown by their size, and moved by each shadow.
    let region = own_rect(image).inflate(effects_reach(effects));
    let area = effects
        .iter()
        .filter_map(|e| match e {
            Effect::DropShadow(s) if s.enabled => Some(region.moved(shadow_offset(s, light))),
            _ => None,
        })
        .fold(region, |r, m| r.union(&m));
    if area.area() > MAX_PIXELS {
        return Err(Error::Invalid(format!(
            "a {} × {} layer with its effects would be {} × {} pixels, over the 64-megapixel \
             limit",
            image.width,
            image.height,
            area.width(),
            area.height()
        )));
    }
    let (width, height) = (area.width(), area.height());
    let mut canvas = Image {
        left: area.x0 as i32,
        top: area.y0 as i32,
        width: width as u32,
        height: height as u32,
        pixels: vec![0; width * height * 4],
    };
    draw(image, effects, light, opacity, gamma, &mut canvas)?;
    Ok(cropped(canvas))
}

/// `image` cropped to its pixels that aren't transparent; empty when none are.
pub(crate) fn cropped(image: Image) -> Image {
    let w = image.width as usize;
    let mut ink = (usize::MAX, usize::MAX, 0, 0);
    for (i, p) in image.pixels.chunks_exact(4).enumerate() {
        if p[3] > 0 {
            let (x, y) = (i % w, i / w);
            ink = (
                ink.0.min(x),
                ink.1.min(y),
                ink.2.max(x + 1),
                ink.3.max(y + 1),
            );
        }
    }
    let (x0, y0, x1, y1) = ink;
    if x1 == 0 {
        return Image::default();
    }
    if (x0, y0, x1, y1) == (0, 0, w, image.height as usize) {
        return image;
    }
    let pixels = (y0..y1)
        .flat_map(|y| {
            let row = image.pixels.get((y * w + x0) * 4..(y * w + x1) * 4);
            row.unwrap_or_default().iter().copied()
        })
        .collect();
    Image {
        left: image.left + x0 as i32,
        top: image.top + y0 as i32,
        width: (x1 - x0) as u32,
        height: (y1 - y0) as u32,
        pixels,
    }
}

/// The box `image` covers on the canvas.
fn own_rect(image: &Image) -> Rect {
    Rect {
        x0: i64::from(image.left),
        y0: i64::from(image.top),
        x1: i64::from(image.left) + i64::from(image.width),
        y1: i64::from(image.top) + i64::from(image.height),
    }
}

/// How far past the layer its enabled `effects` are computed: the largest size, and two more
/// pixels for the blur's edge.
fn effects_reach(effects: &[Effect]) -> i64 {
    let far = effects
        .iter()
        .filter(|e| e.enabled())
        .map(reach)
        .fold(0.0f32, f32::max);
    far.ceil() as i64 + 2
}

/// Draws the part of `image` that lies on `canvas`, with its enabled `effects` lit by `light`:
/// the layer's colors mixed in the space of `gamma` (the text gamma, or 1 for none), the whole
/// faded by `opacity`. The canvas is where its `left` and `top` say. Fails when an effect would
/// be computed over more than 64 megapixels.
pub(crate) fn draw(
    image: &Image,
    effects: &[Effect],
    light: &GlobalLight,
    opacity: f32,
    gamma: f32,
    canvas: &mut Image,
) -> Result<()> {
    let canvas_rect = own_rect(canvas);
    let width = i64::from(canvas.width);
    let canvas = &mut canvas.pixels;
    let own = own_rect(image);
    let enabled: Vec<&Effect> = effects.iter().filter(|e| e.enabled()).collect();
    let region = own.inflate(effects_reach(effects));
    if region.area() > MAX_PIXELS {
        return Err(Error::Invalid(format!(
            "the effects of a {} × {} layer would be computed over {} × {} pixels, over the \
             64-megapixel limit",
            image.width,
            image.height,
            region.width(),
            region.height()
        )));
    }
    let shape = Map {
        rect: region,
        v: region
            .pixels()
            .map(|(x, y)| {
                own.index(x, y)
                    .and_then(|i| image.pixels.get(i * 4 + 3))
                    .map_or(0.0, |&a| f32::from(a) / 255.0)
            })
            .collect(),
    };
    // The coverage of each shadow and glow (none for strokes), and how far strokes are from the
    // shape's edge, inside and out.
    let maps: Vec<Option<Map>> = enabled
        .iter()
        .map(|e| match e {
            Effect::DropShadow(s) => Some(shadow_map(&shape, s, light)),
            Effect::OuterGlow(g) => Some(glow_map(&shape, g)),
            Effect::Stroke(_) => None,
        })
        .collect();
    let stroked = enabled.iter().any(|e| matches!(e, Effect::Stroke(_)));
    let distances = stroked.then(|| {
        (
            Map {
                rect: region,
                v: distance_inside(&shape),
            },
            Map {
                rect: region,
                v: distance_outside(&shape),
            },
        )
    });

    let area = maps
        .iter()
        .flatten()
        .fold(region, |r, m| r.union(&m.rect))
        .intersect(&canvas_rect);
    if area.is_empty() {
        return Ok(());
    }
    let at = |x: i64, y: i64| ((y - canvas_rect.y0) * width + (x - canvas_rect.x0)) as usize * 4;
    let before: Vec<[f32; 4]> = area
        .pixels()
        .map(|(x, y)| unit(canvas.get(at(x, y)..at(x, y) + 4).unwrap_or(&[0; 4])))
        .collect();
    let layer: Vec<[f32; 4]> = area
        .pixels()
        .map(|(x, y)| {
            own.index(x, y)
                .and_then(|i| image.pixels.get(i * 4..i * 4 + 4))
                .map_or([0.0; 4], unit)
        })
        .collect();
    let alpha: Vec<f32> = layer.iter().map(|p| p[3]).collect();

    let strokes: Vec<&Stroke> = enabled
        .iter()
        .filter_map(|e| match e {
            Effect::Stroke(s) => Some(s),
            _ => None,
        })
        .collect();
    let outside = distances.as_ref().map(|(_, o)| o.crop(area, FAR));

    // What lies under the layer: the shadows, then the glows. Strokes blend with this minus the
    // shadows the layer knocks out.
    let under = |knocked: bool| {
        let mut work = before.clone();
        // Of several of a kind, the first listed is on top: paint the last first.
        for (e, m) in enabled.iter().zip(&maps).rev() {
            if let (Effect::DropShadow(s), Some(m)) = (e, m) {
                if !(knocked && s.knocks_out) {
                    paint(&mut work, &m.crop(area, 0.0), s.color, s.blend, s.opacity);
                }
            }
        }
        for (e, m) in enabled.iter().zip(&maps).rev() {
            if let (Effect::OuterGlow(g), Some(m)) = (e, m) {
                paint(&mut work, &m.crop(area, 0.0), g.color, g.blend, g.opacity);
            }
        }
        work
    };
    let mut work = under(false);
    let knocks = enabled
        .iter()
        .any(|e| matches!(e, Effect::DropShadow(s) if s.knocks_out));
    let base = if knocks && !strokes.is_empty() {
        under(true)
    } else {
        work.clone()
    };

    // The layer, opaque over its shape; its alpha applies after the inside of strokes.
    let mut lay: Vec<[f32; 4]> = layer
        .iter()
        .map(|p| [p[0], p[1], p[2], if p[3] > INSIDE { 1.0 } else { 0.0 }])
        .collect();
    if let Some((inside, _)) = &distances {
        inner_strokes(&strokes, &mut lay, &base, &alpha, &inside.crop(area, 0.0));
    }
    lay.iter_mut()
        .zip(&alpha)
        .for_each(|(p, a)| p[3] *= a.min(1.0));
    if let Some(outside) = &outside {
        outer_strokes(&strokes, &mut work, &base, &lay, &alpha, outside);
    }

    for (w, l) in work.iter_mut().zip(&lay) {
        if l[3] > 0.0 {
            *w = composite(BlendMode::Normal, *w, *l, 1.0, gamma);
        }
    }
    for ((x, y), (under, stack)) in area.pixels().zip(before.iter().zip(&work)) {
        let out = if opacity >= 1.0 {
            *stack
        } else {
            mix(*under, *stack, opacity, gamma)
        };
        if let Some(p) = canvas.get_mut(at(x, y)..at(x, y) + 4) {
            for (c, v) in p.iter_mut().zip(out) {
                *c = (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
    }
    Ok(())
}

/// Paints `color` through `coverage` onto `work`, in `mode`, at `opacity`.
fn paint(work: &mut [[f32; 4]], coverage: &[f32], color: [u8; 3], mode: BlendMode, opacity: f32) {
    let c = opaque(color);
    for (p, k) in work.iter_mut().zip(coverage) {
        let a = k * opacity;
        if a > 0.0 {
            *p = composite(mode, *p, [c[0], c[1], c[2], a], 1.0, 1.0);
        }
    }
}

/// The inside parts of `strokes`, the last listed first, over the layer `lay`: within its band a
/// stroke takes the layer's place, blending in its mode and at its opacity with `under`, what
/// lies beneath the layer less the shadows it knocks out, so a stroke at 50 % shows that, not the
/// layer. `inside` is the distance into the shape.
fn inner_strokes(
    strokes: &[&Stroke],
    lay: &mut [[f32; 4]],
    under: &[[f32; 4]],
    alpha: &[f32],
    inside: &[f32],
) {
    for s in strokes.iter().rev() {
        let width = stroke_widths(s).0;
        if width <= 0.0 {
            continue;
        }
        let ink = opaque(s.color);
        for (((p, b), &a), &d) in lay.iter_mut().zip(under).zip(alpha).zip(inside) {
            let band = if a > INSIDE {
                (width + 0.5 - d).clamp(0.0, 1.0)
            } else {
                0.0
            };
            if band > 0.0 {
                let stroke = composite(s.blend, *b, ink, s.opacity, 1.0);
                *p = mix(*p, stroke, band, 1.0);
            }
        }
    }
}

/// The outside parts of `strokes`, beneath the layer `lay`, painted onto `work`: each blends in
/// its own mode with `base`, what lies beneath less the shadows the layer knocks out. A stroke
/// covers those listed after it: each takes its coverage times its opacity of
/// what the strokes before it left, which for Normal strokes stacks them in order. `outside` is
/// the distance out of the shape.
fn outer_strokes(
    strokes: &[&Stroke],
    work: &mut [[f32; 4]],
    base: &[[f32; 4]],
    lay: &[[f32; 4]],
    alpha: &[f32],
    outside: &[f32],
) {
    let n = work.len();
    // Per pixel, the strokes' color times alpha and their alpha so far, and the share they took.
    let (mut paint, mut taken) = (vec![[0.0f32; 4]; n], vec![0.0f32; n]);
    for s in strokes {
        let width = stroke_widths(s).1;
        if width <= 0.0 {
            continue;
        }
        let ink = opaque(s.color);
        for i in 0..n {
            let a = alpha[i];
            let coverage = if a > INSIDE {
                // On the shape's edge, the stroke shows only through what the shape doesn't
                // cover, 1 - a; the layer over it covers `c` of that, so (1 - a) / (1 - c) is left
                // beneath.
                let c = lay[i][3].clamp(0.0, 1.0);
                if c >= 1.0 {
                    1.0
                } else {
                    ((1.0 - a.clamp(0.0, 1.0)) / (1.0 - c)).clamp(0.0, 1.0)
                }
            } else {
                (width + 0.5 - outside[i]).clamp(0.0, 1.0)
            };
            let share = coverage * s.opacity * (1.0 - taken[i]);
            if share <= 0.0 {
                continue;
            }
            taken[i] += share;
            let over = composite(s.blend, base[i], ink, 1.0, 1.0);
            for c in 0..3 {
                paint[i][c] += share * over[c] * over[3];
            }
            paint[i][3] += share * over[3];
        }
    }
    for ((p, s), &t) in work.iter_mut().zip(&paint).zip(&taken) {
        if t <= 0.0 {
            continue;
        }
        let left = 1.0 - t.min(1.0);
        let alpha = p[3] * left + s[3];
        if alpha > 0.0 {
            let channel = |c: usize| (p[c] * p[3] * left + s[c]) / alpha;
            *p = [channel(0), channel(1), channel(2), alpha.min(1.0)];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edge_row(a: f32, size: f32) -> Vec<f32> {
        // Empty, then one pixel of coverage `a`, then full.
        let w = 24;
        let v: Vec<f32> = (0..w * 5)
            .map(|i| match (i % w).cmp(&10) {
                std::cmp::Ordering::Less => 0.0,
                std::cmp::Ordering::Equal => a,
                std::cmp::Ordering::Greater => 1.0,
            })
            .collect();
        let rect = Rect {
            x0: 0,
            y0: 0,
            x1: w as i64,
            y1: 5,
        };
        let h = precise_ramp(&Map { rect, v }, size);
        h.v[2 * w..3 * w].to_vec()
    }

    #[test]
    fn a_precise_ramp_keeps_the_edge_pixel_at_its_coverage() {
        let r = edge_row(0.5, 9.0);
        // Rising by 0.5 over 1 + size pixels: 0.05 a pixel.
        assert!((r[10] - 0.525).abs() < 0.002, "{}", r[10]);
        assert!((r[11] - 0.575).abs() < 0.002, "{}", r[11]);
        // Outside, it counts by its coverage: half a pixel from the edge.
        assert!((r[9] - 0.475).abs() < 0.002, "{}", r[9]);
    }

    #[test]
    fn rows_land_in_place_on_every_thread() {
        let w = 300;
        let mut out = vec![0usize; w * 1000];
        for_rows(&mut out, w, |y, row| {
            row.iter_mut().enumerate().for_each(|(x, v)| *v = y * w + x);
        });
        assert!(out.iter().enumerate().all(|(i, v)| *v == i));
    }

    #[test]
    fn blur_weights_form_a_triangle_at_any_width() {
        for n in [2usize, 3, 4, 7] {
            let mut src = vec![0.0f32; 21];
            src[10] = 1.0;
            let mut out = vec![0.0f32; 21];
            tent_line(&src, &mut out, n);
            for (i, v) in out.iter().enumerate() {
                let d = (i as i32 - 10).unsigned_abs() as usize;
                let want = n.saturating_sub(d) as f32 / (n * n) as f32;
                assert!((v - want).abs() < 1e-6, "width {n}, tap {d}: {v} / {want}");
            }
        }
    }

    #[test]
    fn shadows_fall_away_from_the_light() {
        // Lit from 120° (up and left), a shadow falls down and right.
        assert_eq!(offset(120.0, 10.0), (5, 9));
        assert_eq!(offset(0.0, 4.0), (-4, 0));
    }

    #[test]
    fn spread_grows_the_shape_by_whole_pixels() {
        assert_eq!(spread_split(10.0, 0.25), (3.0, 7.0));
        assert_eq!(spread_split(5.0, 0.02), (0.0, 5.0));
    }
}
