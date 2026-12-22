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

    /// The first point, and the others in order: control points, then the last.
    fn points(&self) -> (Point, Vec<Point>) {
        match *self {
            Segment::Line(a, b) => (a, vec![b]),
            Segment::Quad(a, b, c) => (a, vec![b, c]),
            Segment::Cubic(a, b, c, d) => (a, vec![b, c, d]),
        }
    }

    /// The point at `t` (0 at the first point, 1 at the last).
    pub(crate) fn at(&self, t: f64) -> Point {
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

/// The real roots of `a t² + b t + c`; none when every t is a root, or none is.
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

/// An outline recorded as segments by drawing into it as a pen; each contour is closed by a line
/// back to its start when it doesn't end there.
#[derive(Clone, Debug, Default)]
pub(crate) struct Path {
    segments: Vec<Segment>,
    /// Where each contour starts in `segments`.
    contours: Vec<usize>,
    /// The current contour's first point, `None` when no contour is open.
    start: Option<Point>,
    /// The pen's position.
    at: Point,
}

/// The longest move of a point when an outline grows, in radii: a square corner moves √2, and
/// sharper tips are held to this so they don't spike.
const MITER_LIMIT: f64 = 2.0;

impl Path {
    /// A rectangle from (`x0`, `y0`) to (`x1`, `y1`).
    pub(crate) fn rectangle(x0: f64, y0: f64, x1: f64, y1: f64) -> Path {
        let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
        Path {
            segments: (0..4)
                .map(|i| Segment::Line(corners[i], corners[(i + 1) % 4]))
                .collect(),
            contours: vec![0],
            start: None,
            at: (x0, y0),
        }
    }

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
            contours: self.contours.clone(),
            start: self.start.map(&f),
            at: f(self.at),
        }
    }

    /// The path as straight chords at most `longest` long, its curves cut within `tolerance` (see
    /// [`Segment::flatten`]).
    pub(crate) fn chords(&self, tolerance: f64, longest: f64) -> Path {
        let mut out = Path {
            segments: Vec::new(),
            contours: Vec::new(),
            ..self.clone()
        };
        for range in self.contour_ranges() {
            out.contours.push(out.segments.len());
            for segment in &self.segments[range] {
                segment.flatten(tolerance, |a, b| {
                    let pieces = ((b.0 - a.0).hypot(b.1 - a.1) / longest).ceil();
                    let n = pieces.clamp(1.0, MAX_CHORDS) as u32;
                    let at = |i: u32| Segment::Line(a, b).at(f64::from(i) / f64::from(n));
                    out.segments
                        .extend((0..n).map(|i| Segment::Line(at(i), at(i + 1))));
                });
            }
        }
        out
    }

    /// The signed area within its points, on and off the curves, holes taken off: positive when it
    /// runs as [`Path::rectangle`] does, negative the other way round.
    fn area(&self) -> f64 {
        let doubled: f64 = (self.segments.iter())
            .map(|segment| {
                let (mut from, rest) = segment.points();
                rest.into_iter()
                    .map(|to| {
                        let cross = from.0 * to.1 - to.0 * from.1;
                        from = to;
                        cross
                    })
                    .sum::<f64>()
            })
            .sum();
        doubled / 2.0
    }

    /// The outline run as [`Path::rectangle`] runs, whichever way round it was, so that the two
    /// add up where they overlap: run opposite ways, they would cancel out. Fonts draw their
    /// glyphs either way round.
    pub(crate) fn wound(mut self) -> Path {
        if self.area() < 0.0 {
            for range in self.contour_ranges().collect::<Vec<_>>() {
                let contour = &mut self.segments[range];
                contour.reverse();
                for segment in contour {
                    *segment = match *segment {
                        Segment::Line(a, b) => Segment::Line(b, a),
                        Segment::Quad(a, b, c) => Segment::Quad(c, b, a),
                        Segment::Cubic(a, b, c, d) => Segment::Cubic(d, c, b, a),
                    };
                }
            }
        }
        self
    }

    /// The outline grown by `radius` on every side, as FreeType's `FT_Outline_EmboldenXY` grows
    /// one: each point, on or off the curve, moves outward along the bisector of the edges to its
    /// neighbors, so straight edges move by the radius and curves stay curves. Outward is told
    /// by the whole outline's direction, so holes shrink as the ink grows. A sharp tip moves at
    /// most twice the radius.
    pub(crate) fn embolden(&self, radius: f64) -> Path {
        self.embolden_xy(radius, radius)
    }

    /// The outline grown as [`Path::embolden`] grows it, by `rx` across and `ry` down.
    pub(crate) fn embolden_xy(&self, rx: f64, ry: f64) -> Path {
        let mut out = self.clone();
        let fine = |r: f64| r.is_finite() && r >= 0.0;
        if !(fine(rx) && fine(ry) && rx.max(ry) > 0.0) {
            return out;
        }
        // Each contour's points in order: its start, then each segment's other points. The
        // closing point, back at the start, isn't repeated.
        let contours: Vec<(std::ops::Range<usize>, Vec<Point>)> = self
            .contour_ranges()
            .map(|range| {
                let mut points = Vec::new();
                for segment in &self.segments[range.clone()] {
                    let (first, rest) = segment.points();
                    if points.is_empty() {
                        points.push(first);
                    }
                    points.extend(rest);
                }
                if points.len() > 1 && points.first() == points.last() {
                    points.pop();
                }
                (range, points)
            })
            .collect();
        // Its sign tells which side is outside.
        let area = self.area();
        if !(area.is_finite() && area != 0.0) {
            return out;
        }
        let sign = area.signum();
        for (range, points) in &contours {
            let n = points.len();
            let moved: Vec<Point> = (0..n)
                .map(|k| {
                    let (dx, dy) = grow(points, k, sign);
                    (points[k].0 + dx * rx, points[k].1 + dy * ry)
                })
                .collect();
            // The segments again, through the moved points.
            let mut next = 0;
            let mut take = || {
                let p = moved[next % n];
                next += 1;
                p
            };
            let mut from = take();
            for segment in &mut out.segments[range.clone()] {
                *segment = match *segment {
                    Segment::Line(..) => Segment::Line(from, take()),
                    Segment::Quad(..) => {
                        let c = take();
                        Segment::Quad(from, c, take())
                    }
                    Segment::Cubic(..) => {
                        let (c0, c1) = (take(), take());
                        Segment::Cubic(from, c0, c1, take())
                    }
                };
                from = segment.points().1.last().copied().unwrap_or(from);
            }
        }
        out
    }

    /// Each contour's range in `segments`, empty ones left out.
    fn contour_ranges(&self) -> impl Iterator<Item = std::ops::Range<usize>> + '_ {
        let ends = self
            .contours
            .iter()
            .skip(1)
            .copied()
            .chain([self.segments.len()]);
        self.contours
            .iter()
            .copied()
            .zip(ends)
            .filter(|(a, b)| a < b)
            .map(|(a, b)| a..b)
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
        self.contours.push(self.segments.len());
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

/// How point `k` of a closed contour moves when it grows by 1: along the bisector of the edges
/// from the previous and to the next distinct points, `1 / cos(half the turn)` long, held to
/// [`MITER_LIMIT`]. `sign` is the sign of the outline's area: outward is right of the direction
/// of travel when it is positive.
fn grow(points: &[Point], k: usize, sign: f64) -> (f64, f64) {
    let n = points.len();
    let at = points[k];
    let apart = |q: &Point| (q.0 - at.0).hypot(q.1 - at.1) > 1e-9;
    let prev = (1..n).map(|i| points[(k + n - i) % n]).find(apart);
    let next = (1..n).map(|i| points[(k + i) % n]).find(apart);
    let (Some(a), Some(b)) = (prev, next) else {
        return (0.0, 0.0);
    };
    let unit = |(x, y): (f64, f64)| {
        let l = x.hypot(y);
        (x / l, y / l)
    };
    let (e0, e1) = (
        unit((at.0 - a.0, at.1 - a.1)),
        unit((b.0 - at.0, b.1 - at.1)),
    );
    let normal = |e: (f64, f64)| (sign * e.1, -sign * e.0);
    let (n0, n1) = (normal(e0), normal(e1));
    let d = 1.0 + n0.0 * n1.0 + n0.1 * n1.1;
    if d < 1e-9 {
        return (0.0, 0.0);
    }
    let (x, y) = ((n0.0 + n1.0) / d, (n0.1 + n1.1) / d);
    let len = x.hypot(y);
    if len > MITER_LIMIT {
        (x * MITER_LIMIT / len, y * MITER_LIMIT / len)
    } else {
        (x, y)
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

    /// A closed contour through `points`, drawn as a pen draws it.
    fn polygon(points: &[(f32, f32)]) -> Path {
        let mut p = Path::default();
        p.move_to(points[0].0, points[0].1);
        for &(x, y) in &points[1..] {
            p.line_to(x, y);
        }
        p.close();
        p
    }

    #[test]
    fn an_outline_grows_by_the_radius_either_way_round() {
        let square = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
        let mut reversed = square;
        reversed.reverse();
        for points in [square, reversed] {
            let grown = polygon(&points).embolden(0.5).bounds();
            assert_eq!(grown, Some([-0.5, -0.5, 10.5, 10.5]), "{points:?}");
        }
        // A square with a square hole, drawn the other way round: the hole shrinks.
        let mut p = polygon(&square);
        let hole = polygon(&[(3.0, 3.0), (3.0, 7.0), (7.0, 7.0), (7.0, 3.0)]);
        p.segments.extend(hole.segments.iter().copied());
        p.contours.push(4);
        let grown = p.embolden(0.5);
        let inner = Path {
            segments: grown.segments[4..].to_vec(),
            contours: vec![0],
            ..Path::default()
        };
        assert_eq!(inner.bounds(), Some([3.5, 3.5, 6.5, 6.5]));
    }

    #[test]
    fn an_outline_is_wound_as_a_rectangle_is() {
        let square = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
        let mut reversed = square;
        reversed.reverse();
        let (kept, turned) = (polygon(&square), polygon(&reversed));
        assert!(close(kept.area().abs(), 100.0) && close(turned.area(), -kept.area()));
        assert!(Path::rectangle(0.0, 0.0, 10.0, 10.0).area() > 0.0);
        for path in [kept, turned] {
            let wound = path.wound();
            assert!(close(wound.area(), 100.0));
            // Each segment still starts where the one before it ends.
            let segments = wound.segments();
            for (a, b) in segments.iter().zip(segments.iter().cycle().skip(1)) {
                assert_eq!(a.at(1.0), b.at(0.0));
            }
        }
    }

    #[test]
    fn a_sharp_tip_moves_no_further_than_twice_the_radius() {
        let grown = polygon(&[(0.0, 0.0), (10.0, 0.0), (5.0, 100.0)]).embolden(1.0);
        let top = grown.bounds().map(|b| b[3]);
        assert!(top.is_some_and(|t| close(t, 102.0)), "{top:?}");
    }

    #[test]
    fn curves_stay_curves_when_an_outline_grows() {
        let mut p = Path::default();
        p.move_to(0.0, 0.0);
        p.quad_to(5.0, 10.0, 10.0, 0.0);
        p.close();
        let grown = p.embolden(1.0);
        assert!(matches!(grown.segments()[0], Segment::Quad(..)));
        assert!(grown.bounds().is_some_and(|b| b[3] > 5.0 && b[1] < 0.0));
    }
}
