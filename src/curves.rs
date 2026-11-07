//! Outline geometry: a glyph's outline recorded as lines and curves, their exact bounds, and the
//! chords a rasterizer measures them by.

use skrifa::outline::OutlinePen;

/// A point: x, y.
pub(crate) type Point = (f64, f64);

/// A piece of an outline: a line, or a quadratic or cubic Bézier curve, from its first point to
/// its last.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Segment {
    Line(Point, Point),
    Quad(Point, Point, Point),
    Cubic(Point, Point, Point, Point),
}

/// The most chords a curve is cut into, a safety limit: a curve thousands of pixels long is still
/// within a few hundredths of a pixel.
const MAX_CHORDS: f64 = 1024.0;

impl Segment {
    /// The segment with every point moved by `f`; exact for the affine maps (moves, scales,
    /// flips) rendering uses, which keep a Bézier curve a Bézier curve of the moved points.
    pub(crate) fn map(&self, f: impl Fn(Point) -> Point) -> Segment {
        match *self {
            Segment::Line(a, b) => Segment::Line(f(a), f(b)),
            Segment::Quad(a, b, c) => Segment::Quad(f(a), f(b), f(c)),
            Segment::Cubic(a, b, c, d) => Segment::Cubic(f(a), f(b), f(c), f(d)),
        }
    }

    /// The point at `t` (0 at the first point, 1 at the last).
    fn at(&self, t: f64) -> Point {
        let u = 1.0 - t;
        let mix = |ws: &[f64], ps: &[Point]| {
            ws.iter()
                .zip(ps)
                .fold((0.0, 0.0), |(x, y), (w, p)| (x + w * p.0, y + w * p.1))
        };
        match *self {
            Segment::Line(a, b) => mix(&[u, t], &[a, b]),
            Segment::Quad(a, b, c) => mix(&[u * u, 2.0 * u * t, t * t], &[a, b, c]),
            Segment::Cubic(a, b, c, d) => mix(
                &[u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t],
                &[a, b, c, d],
            ),
        }
    }

    /// `[x_min, y_min, x_max, y_max]`: the extremes of the segment itself, not of its control
    /// points (a curve's control points usually lie outside it).
    pub(crate) fn bounds(&self) -> [f64; 4] {
        let (first, last) = match *self {
            Segment::Line(a, b) | Segment::Quad(a, _, b) | Segment::Cubic(a, _, _, b) => (a, b),
        };
        let mut r = [
            first.0.min(last.0),
            first.1.min(last.1),
            first.0.max(last.0),
            first.1.max(last.1),
        ];
        // Each coordinate's extremes inside the curve, where its derivative is zero.
        let mut add = |t: f64| {
            if t > 0.0 && t < 1.0 {
                let (x, y) = self.at(t);
                r = [r[0].min(x), r[1].min(y), r[2].max(x), r[3].max(y)];
            }
        };
        match *self {
            Segment::Line(..) => {}
            Segment::Quad(a, b, c) => {
                // The derivative 2((1-t)(b-a) + t(c-b)) is zero at (a-b) / (a-2b+c).
                for (a, b, c) in [(a.0, b.0, c.0), (a.1, b.1, c.1)] {
                    let denom = a - 2.0 * b + c;
                    if denom != 0.0 {
                        add((a - b) / denom);
                    }
                }
            }
            Segment::Cubic(a, b, c, d) => {
                // The derivative is a quadratic in t.
                for (a, b, c, d) in [(a.0, b.0, c.0, d.0), (a.1, b.1, c.1, d.1)] {
                    let roots =
                        quadratic_roots(-a + 3.0 * b - 3.0 * c + d, 2.0 * (a - 2.0 * b + c), b - a);
                    roots.into_iter().for_each(&mut add);
                }
            }
        }
        r
    }

    /// Cuts the segment into straight chords, each within `tolerance` of the curve, and gives
    /// each to `chord` in order. The chords' ends lie on the curve, evenly spaced in t.
    pub(crate) fn flatten(&self, tolerance: f64, mut chord: impl FnMut(Point, Point)) {
        // A chord over a span h of t is within h² / 8 times the curve's largest second derivative
        // of it: 2|a - 2b + c| for a quadratic, at most 6 times the larger of the two such
        // differences for a cubic.
        let norm =
            |a: Point, b: Point, c: Point| (a.0 - 2.0 * b.0 + c.0).hypot(a.1 - 2.0 * b.1 + c.1);
        let second = match *self {
            Segment::Line(a, b) => return chord(a, b),
            Segment::Quad(a, b, c) => 2.0 * norm(a, b, c),
            Segment::Cubic(a, b, c, d) => 6.0 * norm(a, b, c).max(norm(b, c, d)),
        };
        let chords = (second / (8.0 * tolerance)).sqrt().ceil();
        let n = if chords.is_finite() {
            chords.clamp(1.0, MAX_CHORDS) as u32
        } else {
            1
        };
        let mut from = self.at(0.0);
        for i in 1..=n {
            let to = self.at(f64::from(i) / f64::from(n));
            chord(from, to);
            from = to;
        }
    }
}

/// The real roots of `a t² + b t + c`, none when every t is (or none is) one.
fn quadratic_roots(a: f64, b: f64, c: f64) -> Vec<f64> {
    // A near-zero `a`, relative to the others, is a linear equation: the quadratic formula would
    // lose its precision there.
    if a.abs() <= 1e-12 * (b.abs() + c.abs()) {
        return if b == 0.0 { Vec::new() } else { vec![-c / b] };
    }
    let disc = b * b - 4.0 * a * c;
    if disc < 0.0 {
        return Vec::new();
    }
    let sq = disc.sqrt();
    vec![(-b + sq) / (2.0 * a), (-b - sq) / (2.0 * a)]
}

/// An outline drawn into it as a pen, recorded as segments; each contour closed by a line back
/// to its start when it doesn't end there.
#[derive(Clone, Debug, Default)]
pub(crate) struct Path {
    segments: Vec<Segment>,
    /// The current contour's first point, `None` when no contour is open.
    start: Option<Point>,
    /// The pen's position.
    at: Point,
}

impl Path {
    /// The segments, contour after contour.
    pub(crate) fn segments(&self) -> &[Segment] {
        &self.segments
    }

    /// `[x_min, y_min, x_max, y_max]`, exact for curves; `None` for an empty outline.
    pub(crate) fn bounds(&self) -> Option<[f64; 4]> {
        self.segments.iter().map(Segment::bounds).reduce(|r, b| {
            [
                r[0].min(b[0]),
                r[1].min(b[1]),
                r[2].max(b[2]),
                r[3].max(b[3]),
            ]
        })
    }

    /// The path with every point moved by `f` (see [`Segment::map`]).
    pub(crate) fn map(&self, f: impl Fn(Point) -> Point) -> Path {
        Path {
            segments: self.segments.iter().map(|s| s.map(&f)).collect(),
            start: self.start.map(&f),
            at: f(self.at),
        }
    }

    fn push(&mut self, segment: Segment, to: Point) {
        self.segments.push(segment);
        self.at = to;
    }
}

impl OutlinePen for Path {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close();
        self.at = (f64::from(x), f64::from(y));
        self.start = Some(self.at);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let to = (f64::from(x), f64::from(y));
        self.push(Segment::Line(self.at, to), to);
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let to = (f64::from(x), f64::from(y));
        let control = (f64::from(cx), f64::from(cy));
        self.push(Segment::Quad(self.at, control, to), to);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let to = (f64::from(x), f64::from(y));
        let (c0, c1) = (
            (f64::from(cx0), f64::from(cy0)),
            (f64::from(cx1), f64::from(cy1)),
        );
        self.push(Segment::Cubic(self.at, c0, c1, to), to);
    }

    fn close(&mut self) {
        if let Some(start) = self.start.take() {
            if self.at != start {
                self.push(Segment::Line(self.at, start), start);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn a_curve_is_bounded_by_its_points_not_its_control_points() {
        // A quadratic arch from (0, 0) to (10, 0), its control point at (5, 10): top at 5.
        let r = Segment::Quad((0.0, 0.0), (5.0, 10.0), (10.0, 0.0)).bounds();
        assert!(close(r[3], 5.0) && r[1] == 0.0, "{r:?}");
        // A cubic arch, control points at height 8: top at 6 (3/4 of 8).
        let r = Segment::Cubic((0.0, 0.0), (0.0, 8.0), (10.0, 8.0), (10.0, 0.0)).bounds();
        assert!(close(r[3], 6.0), "{r:?}");
        // An S-curve has both a top and a bottom inside it.
        let r = Segment::Cubic((0.0, 0.0), (3.0, 9.0), (6.0, -9.0), (9.0, 0.0)).bounds();
        assert!(r[3] > 0.0 && close(r[1], -r[3]), "{r:?}");
    }

    #[test]
    fn a_path_records_closed_contours() {
        let mut p = Path::default();
        assert_eq!(p.bounds(), None);
        p.move_to(1.0, 2.0);
        p.line_to(4.0, -3.0);
        // A cubic whose control points sit on its line: no extreme inside it.
        p.curve_to(5.0, -3.0, 6.0, -3.0, 7.0, -3.0);
        // The next contour closes this one, back to (1, 2).
        p.move_to(0.0, 0.0);
        p.close();
        assert_eq!(p.segments().len(), 3);
        assert_eq!(p.segments()[2], Segment::Line((7.0, -3.0), (1.0, 2.0)));
        assert_eq!(p.bounds(), Some([1.0, -3.0, 7.0, 2.0]));
    }

    #[test]
    fn curves_are_cut_into_chords_within_the_tolerance() {
        // A quadratic arch 5 high: its chords' middles stay within 0.01 of the curve.
        let arch = Segment::Quad((0.0, 0.0), (5.0, 10.0), (10.0, 0.0));
        let mut chords = Vec::new();
        arch.flatten(0.01, |a, b| chords.push((a, b)));
        assert!(chords.len() > 1 && chords.len() < 64, "{}", chords.len());
        assert_eq!(
            (chords[0].0, chords[chords.len() - 1].1),
            ((0.0, 0.0), (10.0, 0.0))
        );
        for (a, b) in chords {
            // The arch is y = 2x - x²/5; a chord lies under it.
            let x = (a.0 + b.0) / 2.0;
            let gap = 2.0 * x - x * x / 5.0 - (a.1 + b.1) / 2.0;
            assert!((0.0..=0.01).contains(&gap), "{gap}");
        }
        // A line is one chord.
        let mut n = 0;
        Segment::Line((0.0, 0.0), (3.0, 4.0)).flatten(0.01, |_, _| n += 1);
        assert_eq!(n, 1);
    }
}
