//! Outline geometry: the exact bounds of a glyph's curves.

use skrifa::outline::OutlinePen;

/// The exact bounds of an outline, drawn into it as a pen: the extremes of its lines and curves,
/// not of their control points (a curve's control points usually lie outside it).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Bounds {
    /// `[x_min, y_min, x_max, y_max]`; `None` until a point is drawn.
    rect: Option<[f64; 4]>,
    /// The pen's position.
    at: (f64, f64),
}

impl Bounds {
    /// `[x_min, y_min, x_max, y_max]`, or `None` for an empty outline.
    pub(crate) fn rect(&self) -> Option<[f64; 4]> {
        self.rect
    }

    fn add(&mut self, (x, y): (f64, f64)) {
        let r = self.rect.get_or_insert([x, y, x, y]);
        *r = [r[0].min(x), r[1].min(y), r[2].max(x), r[3].max(y)];
    }
}

impl OutlinePen for Bounds {
    fn move_to(&mut self, x: f32, y: f32) {
        self.at = (f64::from(x), f64::from(y));
        self.add(self.at);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.at = (f64::from(x), f64::from(y));
        self.add(self.at);
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (p0, p1, p2) = (
            self.at,
            (f64::from(cx), f64::from(cy)),
            (f64::from(x), f64::from(y)),
        );
        let point = |t: f64| {
            let u = 1.0 - t;
            let at = |a: f64, b: f64, c: f64| u * u * a + 2.0 * u * t * b + t * t * c;
            (at(p0.0, p1.0, p2.0), at(p0.1, p1.1, p2.1))
        };
        // Each coordinate's extreme, where its derivative 2((1-t)(b-a) + t(c-b)) is zero.
        for (a, b, c) in [(p0.0, p1.0, p2.0), (p0.1, p1.1, p2.1)] {
            let denom = a - 2.0 * b + c;
            if denom != 0.0 {
                let t = (a - b) / denom;
                if t > 0.0 && t < 1.0 {
                    self.add(point(t));
                }
            }
        }
        self.at = p2;
        self.add(p2);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let p = [
            self.at,
            (f64::from(cx0), f64::from(cy0)),
            (f64::from(cx1), f64::from(cy1)),
            (f64::from(x), f64::from(y)),
        ];
        let point = |t: f64| {
            let u = 1.0 - t;
            let at = |a: f64, b: f64, c: f64, d: f64| {
                u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
            };
            (
                at(p[0].0, p[1].0, p[2].0, p[3].0),
                at(p[0].1, p[1].1, p[2].1, p[3].1),
            )
        };
        // Each coordinate's extremes, where its derivative, a quadratic in t, is zero.
        for (a, b, c, d) in [
            (p[0].0, p[1].0, p[2].0, p[3].0),
            (p[0].1, p[1].1, p[2].1, p[3].1),
        ] {
            for t in quadratic_roots(-a + 3.0 * b - 3.0 * c + d, 2.0 * (a - 2.0 * b + c), b - a) {
                if t > 0.0 && t < 1.0 {
                    self.add(point(t));
                }
            }
        }
        self.at = p[3];
        self.add(p[3]);
    }

    fn close(&mut self) {}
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

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn a_curve_is_bounded_by_its_points_not_its_control_points() {
        // A quadratic arch from (0, 0) to (10, 0), its control point at (5, 10): top at 5.
        let mut b = Bounds::default();
        b.move_to(0.0, 0.0);
        b.quad_to(5.0, 10.0, 10.0, 0.0);
        assert_eq!(
            b.rect().map(|r| close(r[3], 5.0) && r[1] == 0.0),
            Some(true)
        );
        // A cubic arch, control points at height 8: top at 6 (3/4 of 8).
        let mut b = Bounds::default();
        b.move_to(0.0, 0.0);
        b.curve_to(0.0, 8.0, 10.0, 8.0, 10.0, 0.0);
        assert_eq!(b.rect().map(|r| close(r[3], 6.0)), Some(true));
        // An S-curve has both a top and a bottom inside it.
        let mut b = Bounds::default();
        b.move_to(0.0, 0.0);
        b.curve_to(3.0, 9.0, 6.0, -9.0, 9.0, 0.0);
        let r = b.rect().unwrap_or_default();
        assert!(r[3] > 0.0 && close(r[1], -r[3]), "{r:?}");
    }

    #[test]
    fn lines_and_flat_curves_are_bounded_by_their_ends() {
        assert_eq!(Bounds::default().rect(), None);
        let mut b = Bounds::default();
        b.move_to(1.0, 2.0);
        b.line_to(4.0, -3.0);
        // A cubic whose control points sit on its line: no extreme inside it.
        b.curve_to(5.0, -3.0, 6.0, -3.0, 7.0, -3.0);
        assert_eq!(b.rect(), Some([1.0, -3.0, 7.0, 2.0]));
    }
}
