//! Coverage: area coverage, where each pixel takes the exact share of its square inside the
//! outline ([`Area`]), and bilevel, where a pixel is on when its center is inside ([`Centers`]);
//! both by the non-zero winding rule.
//!
//! For area coverage, each edge, cut into chords, adds to every pixel row it crosses the signed
//! area between it and the row's right end, pixel by pixel; summing a row from the left then
//! gives each pixel's winding area. Overlapping contours count once, and a contour drawn the
//! other way round cuts a hole (the counter of an `o`).

use crate::curves::{Point, Segment};

/// The largest distance between a curve and the chords it is measured by, in pixels. The chords
/// lie inside the curve, so the ink loses about two thirds of this along curved edges: 0.005 px.
const FLATNESS: f64 = 1.0 / 128.0;

/// A box of pixels taking coverage, its top left at (0, 0), x rightward and y downward.
#[derive(Clone, Debug)]
pub(crate) struct Area {
    width: usize,
    height: usize,
    /// Per row, the signed area changes: `width + 2` values, the last two past the right edge.
    acc: Vec<f32>,
}

impl Area {
    /// An empty box of `width` × `height` pixels; `None` when its memory can't be allocated (a
    /// huge box fails instead of aborting the process).
    pub(crate) fn new(width: usize, height: usize) -> Option<Area> {
        let len = width.checked_add(2)?.checked_mul(height)?;
        let mut acc = Vec::new();
        acc.try_reserve_exact(len).ok()?;
        acc.resize(len, 0.0);
        Some(Area { width, height, acc })
    }

    /// Adds an outline segment, in the box's pixels.
    pub(crate) fn segment(&mut self, segment: &Segment) {
        segment.flatten(FLATNESS, |a, b| self.edge(a, b));
    }

    /// Adds a straight edge, in the box's pixels; the part left or right of the box is moved onto
    /// its edge, where it covers the same rows.
    fn edge(&mut self, a: Point, b: Point) {
        let finite = [a.0, a.1, b.0, b.1].iter().all(|v| v.is_finite());
        if !finite || a.1 == b.1 {
            return;
        }
        // Downward from (x0, y0) to y1; `dir` is 1 for an edge drawn down, -1 up.
        let (dir, (x0, y0), y1) = if a.1 < b.1 {
            (1.0, a, b.1)
        } else {
            (-1.0, b, a.1)
        };
        let dxdy = (b.0 - a.0) / (b.1 - a.1);
        let stride = self.width + 2;
        let right = self.width as f64;
        let first = y0.max(0.0).floor() as usize;
        let last = (y1.ceil().max(0.0) as usize).min(self.height);
        for row in first..last {
            let top = (row as f64).max(y0);
            let bottom = ((row + 1) as f64).min(y1);
            if bottom <= top {
                continue;
            }
            let d = dir * (bottom - top);
            // Where the edge enters and leaves the row, kept inside the box.
            let xa = (x0 + (top - y0) * dxdy).clamp(0.0, right);
            let xb = (x0 + (bottom - y0) * dxdy).clamp(0.0, right);
            let Some(line) = self.acc.get_mut(row * stride..(row + 1) * stride) else {
                continue;
            };
            spread(line, xa.min(xb), xa.max(xb), d);
        }
    }

    /// The coverage, row by row from the top: 0 outside, 255 inside.
    pub(crate) fn coverage(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.width * self.height);
        for line in self.acc.chunks_exact(self.width + 2) {
            let mut sum = 0.0f32;
            for a in &line[..self.width] {
                sum += a;
                out.push((sum.abs().min(1.0) * 255.0).round() as u8);
            }
        }
        out
    }
}

/// Bilevel coverage, TrueType's scan conversion: a pixel is on when its center is inside the
/// outline (non-zero winding). Where a stroke thinner than a pixel passes between two centers,
/// dropout control turns on the pixel at its middle, along rows and columns alike, so that thin
/// strokes don't break.
#[derive(Clone, Debug)]
pub(crate) struct Centers {
    width: usize,
    height: usize,
    /// Per row, where edges cross the row's line of centers, and which way (1 down, -1 up).
    rows: Vec<Vec<(f64, i32)>>,
    /// Per column, the same down the column's line of centers (1 rightward, -1 leftward).
    columns: Vec<Vec<(f64, i32)>>,
}

impl Centers {
    /// An empty box of `width` × `height` pixels; `None` when its memory can't be allocated.
    pub(crate) fn new(width: usize, height: usize) -> Option<Centers> {
        let mut rows = Vec::new();
        rows.try_reserve_exact(height).ok()?;
        rows.resize(height, Vec::new());
        let mut columns = Vec::new();
        columns.try_reserve_exact(width).ok()?;
        columns.resize(width, Vec::new());
        Some(Centers {
            width,
            height,
            rows,
            columns,
        })
    }

    /// Adds an outline segment, in the box's pixels.
    pub(crate) fn segment(&mut self, segment: &Segment) {
        segment.flatten(FLATNESS, |a, b| self.edge(a, b));
    }

    /// Adds a straight edge, in the box's pixels.
    fn edge(&mut self, a: Point, b: Point) {
        if ![a.0, a.1, b.0, b.1].iter().all(|v| v.is_finite()) {
            return;
        }
        crossings(&mut self.rows, a, b);
        crossings(&mut self.columns, (a.1, a.0), (b.1, b.0));
    }

    /// The coverage, row by row from the top: 255 on, 0 off.
    pub(crate) fn coverage(&self) -> Vec<u8> {
        let w = self.width;
        let mut out = vec![0; w * self.height];
        for (r, list) in self.rows.iter().enumerate() {
            spans(list, w, |i| out[r * w + i] = 255);
        }
        for (c, list) in self.columns.iter().enumerate() {
            dropouts(list, self.height, |i| out[i * w + c] = 255);
        }
        out
    }
}

/// Records where the edge from `a` to `b` crosses each line of centers `v + 0.5` (`v` along y),
/// at its x.
fn crossings(lines: &mut [Vec<(f64, i32)>], a: Point, b: Point) {
    if a.1 == b.1 {
        return;
    }
    let (dir, (x0, y0), (x1, y1)) = if a.1 < b.1 { (1, a, b) } else { (-1, b, a) };
    let first = (y0 - 0.5).ceil().max(0.0) as usize;
    for (v, line) in lines.iter_mut().enumerate().skip(first) {
        let c = v as f64 + 0.5;
        if c >= y1 {
            break;
        }
        line.push((x0 + (c - y0) * (x1 - x0) / (y1 - y0), dir));
    }
}

/// The stretches of a line of centers inside the outline, from its crossings: start and end.
fn inside(list: &[(f64, i32)]) -> Vec<(f64, f64)> {
    let mut sorted = list.to_vec();
    sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut out, mut winding, mut start) = (Vec::new(), 0, 0.0);
    for (x, d) in sorted {
        let was = winding != 0;
        winding += d;
        if !was && winding != 0 {
            start = x;
        } else if was && winding == 0 {
            out.push((start, x));
        }
    }
    out
}

/// Turns on, along a line of `n` pixels, those whose center is inside, and for a stretch that
/// holds no center, the pixel at its middle.
fn spans(list: &[(f64, i32)], n: usize, mut on: impl FnMut(usize)) {
    for (a, b) in inside(list) {
        let first = ((a - 0.5).ceil().max(0.0) as usize).min(n);
        let end = ((b - 0.5).ceil().max(0.0) as usize).min(n);
        if end > first {
            (first..end).for_each(&mut on);
        } else {
            middle(a, b, n, &mut on);
        }
    }
}

/// Turns on only the middle pixel of each stretch that holds no center: the dropouts across a
/// row's direction.
fn dropouts(list: &[(f64, i32)], n: usize, mut on: impl FnMut(usize)) {
    for (a, b) in inside(list) {
        if (a - 0.5).ceil() >= (b - 0.5).ceil() {
            middle(a, b, n, &mut on);
        }
    }
}

/// Turns on the pixel at the middle of `a..b`, when it is one of the `n`.
fn middle(a: f64, b: f64, n: usize, on: &mut impl FnMut(usize)) {
    let m = (0.5 * (a + b)).floor();
    if m >= 0.0 && (m as usize) < n {
        on(m as usize);
    }
}

/// Adds to `line` an edge's share of one row, `d` high (signed), running across `lo..hi`: in each
/// pixel, the part of `d` right of the edge, so that the sum from the left is the area covered.
fn spread(line: &mut [f32], lo: f64, hi: f64, d: f64) {
    let (i0, i1) = (lo.floor() as usize, hi.ceil() as usize);
    if i1 <= i0 + 1 {
        // Within one pixel: the share right of the edge's mean x.
        let mid = (lo + hi) / 2.0 - i0 as f64;
        add(line, i0, d * (1.0 - mid));
        add(line, i0 + 1, d * mid);
        return;
    }
    // Across several pixels, the edge covers a triangle in the first and the last, and a
    // trapezoid in each between: `s` is its height's share per pixel across.
    let s = 1.0 / (hi - lo);
    let f0 = lo - i0 as f64;
    let first = s * (1.0 - f0) * (1.0 - f0) / 2.0;
    let f1 = hi - (i1 - 1) as f64;
    let last = s * f1 * f1 / 2.0;
    add(line, i0, d * first);
    if i1 == i0 + 2 {
        add(line, i0 + 1, d * (1.0 - first - last));
    } else {
        let second = s * (1.5 - f0);
        add(line, i0 + 1, d * (second - first));
        for i in i0 + 2..i1 - 1 {
            add(line, i, d * s);
        }
        let before_last = second + (i1 - i0 - 3) as f64 * s;
        add(line, i1 - 1, d * (1.0 - before_last - last));
    }
    add(line, i1, d * last);
}

/// Adds `v` to `line[i]`; nothing when `i` is past the end.
fn add(line: &mut [f32], i: usize, v: f64) {
    if let Some(a) = line.get_mut(i) {
        *a += v as f32;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// The coverage, 0 to 1, of the closed polygons `shapes` in a `w` × `h` box.
    fn cover(w: usize, h: usize, shapes: &[&[Point]]) -> Vec<f64> {
        let mut area = Area::new(w, h).unwrap();
        for points in shapes {
            for (i, &a) in points.iter().enumerate() {
                area.segment(&Segment::Line(a, points[(i + 1) % points.len()]));
            }
        }
        area.coverage()
            .iter()
            .map(|&v| f64::from(v) / 255.0)
            .collect()
    }

    fn total(coverage: &[f64]) -> f64 {
        coverage.iter().sum()
    }

    #[test]
    fn each_pixel_takes_its_share_of_the_square() {
        // A rectangle from x 0.25 to 3.25 and y 0.5 to 3: 7.5 pixels' worth. Its top left pixel
        // is covered three quarters across and half down, the one below and right of it fully.
        let c = cover(
            5,
            4,
            &[&[(0.25, 0.5), (3.25, 0.5), (3.25, 3.0), (0.25, 3.0)]],
        );
        assert!((total(&c) - 7.5).abs() < 0.02, "{}", total(&c));
        assert!(
            (c[0] - 0.375).abs() < 0.003 && (c[5 + 1] - 1.0).abs() < 1e-9,
            "{c:?}"
        );
        // A diamond: 8 pixels' worth, exactly where its sloped edges cut the pixels.
        let c = cover(7, 7, &[&[(3.0, 1.0), (5.0, 3.0), (3.0, 5.0), (1.0, 3.0)]]);
        assert!((total(&c) - 8.0).abs() < 0.02, "{}", total(&c));
        assert!((c[7 + 2] - 0.5).abs() < 0.003, "{}", c[7 + 2]);
    }

    #[test]
    fn overlaps_count_once_and_holes_are_cut() {
        // Two squares overlapping by one pixel: 7, not 8.
        let a: &[Point] = &[(0.0, 0.0), (2.0, 0.0), (2.0, 2.0), (0.0, 2.0)];
        let b: &[Point] = &[(1.0, 1.0), (3.0, 1.0), (3.0, 3.0), (1.0, 3.0)];
        assert!((total(&cover(4, 4, &[a, b])) - 7.0).abs() < 1e-9);
        // A square with a square hole drawn the other way round.
        let outer: &[Point] = &[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)];
        let hole: &[Point] = &[(1.0, 1.0), (1.0, 3.0), (3.0, 3.0), (3.0, 1.0)];
        let c = cover(4, 4, &[outer, hole]);
        assert!((total(&c) - 12.0).abs() < 1e-9 && c[4 + 1] == 0.0, "{c:?}");
    }

    #[test]
    fn a_shape_past_the_box_keeps_its_visible_part() {
        // A diamond centered on the box's top left corner: the quarter inside, 8 pixels' worth.
        let c = cover(6, 6, &[&[(0.0, -4.0), (4.0, 0.0), (0.0, 4.0), (-4.0, 0.0)]]);
        assert!((total(&c) - 8.0).abs() < 0.02, "{}", total(&c));
    }

    #[test]
    fn a_circle_covers_pi_r_squared() {
        // Four cubics, radius 10, centered in a 24 × 24 box.
        let (r, k, o) = (10.0, 0.552_284_75 * 10.0, 12.0);
        let mut area = Area::new(24, 24).unwrap();
        let p = |x: f64, y: f64| (o + x, o + y);
        for s in [
            Segment::Cubic(p(r, 0.0), p(r, k), p(k, r), p(0.0, r)),
            Segment::Cubic(p(0.0, r), p(-k, r), p(-r, k), p(-r, 0.0)),
            Segment::Cubic(p(-r, 0.0), p(-r, -k), p(-k, -r), p(0.0, -r)),
            Segment::Cubic(p(0.0, -r), p(k, -r), p(r, -k), p(r, 0.0)),
        ] {
            area.segment(&s);
        }
        let sum: f64 = area.coverage().iter().map(|&v| f64::from(v) / 255.0).sum();
        let exact = std::f64::consts::PI * r * r;
        assert!((sum - exact).abs() / exact < 2e-3, "{sum} vs {exact}");
    }

    /// The pixels the closed polygon `points` turns on in a `w` × `h` box, row by row.
    fn on(w: usize, h: usize, points: &[Point]) -> Vec<u8> {
        let mut centers = Centers::new(w, h).unwrap();
        for (i, &a) in points.iter().enumerate() {
            centers.segment(&Segment::Line(a, points[(i + 1) % points.len()]));
        }
        centers.coverage().iter().map(|&v| v / 255).collect()
    }

    #[test]
    fn a_pixel_is_on_when_its_center_is_inside() {
        // A square from (0.4, 0.4) to (2.6, 2.6) holds the centers of pixels 0 to 2 each way.
        let square = [(0.4, 0.4), (2.6, 0.4), (2.6, 2.6), (0.4, 2.6)];
        assert_eq!(on(4, 3, &square), [1, 1, 1, 0, 1, 1, 1, 0, 1, 1, 1, 0]);
    }

    #[test]
    fn a_stroke_between_centers_keeps_its_middle_pixel() {
        // A bar 0.3 px wide between the centers of columns 1 and 2: column 1, at its middle,
        // is on all the way down; so is row 1 of a bar as thin across.
        let upright = [(1.55, 0.0), (1.85, 0.0), (1.85, 3.0), (1.55, 3.0)];
        assert_eq!(on(3, 3, &upright), [0, 1, 0, 0, 1, 0, 0, 1, 0]);
        let across = [(0.0, 1.55), (3.0, 1.55), (3.0, 1.85), (0.0, 1.85)];
        assert_eq!(on(3, 3, &across), [0, 0, 0, 1, 1, 1, 0, 0, 0]);
    }
}
