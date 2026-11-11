//! Contour curves, sampled into tables: natural cubic splines through a contour's points, a new
//! spline starting at each corner.

use super::{Contour, ContourPoint};

/// The entries of a table, over inputs 0 to 1.
pub(super) const ENTRIES: usize = 4096;

/// The input of entry `k`.
fn input(k: usize) -> f32 {
    k as f32 / (ENTRIES - 1) as f32
}

/// A natural cubic spline in Hermite form: the points and the curve's slope at each.
struct Spline {
    x: Vec<f64>,
    y: Vec<f64>,
    slope: Vec<f64>,
}

impl Spline {
    /// The spline through `points`, at least two, with distinct inputs in increasing order: the
    /// slopes solve the tridiagonal system that keeps the second derivative continuous, and 0 at
    /// both ends.
    fn new(points: &[(f64, f64)]) -> Spline {
        let x: Vec<f64> = points.iter().map(|p| p.0).collect();
        let y: Vec<f64> = points.iter().map(|p| p.1).collect();
        let n = x.len();
        let h: Vec<f64> = x.windows(2).map(|w| w[1] - w[0]).collect();
        let d: Vec<f64> = (0..n - 1).map(|i| (y[i + 1] - y[i]) / h[i]).collect();
        // Row i: lower × k[i - 1] + diagonal × k[i] + upper × k[i + 1] = rhs.
        let (mut lower, mut diagonal, mut upper, mut rhs) =
            (vec![0.0; n], vec![0.0; n], vec![0.0; n], vec![0.0; n]);
        (diagonal[0], upper[0], rhs[0]) = (2.0, 1.0, 3.0 * d[0]);
        for i in 1..n - 1 {
            (lower[i], diagonal[i], upper[i]) = (h[i], 2.0 * (h[i - 1] + h[i]), h[i - 1]);
            rhs[i] = 3.0 * (h[i] * d[i - 1] + h[i - 1] * d[i]);
        }
        (lower[n - 1], diagonal[n - 1], rhs[n - 1]) = (1.0, 2.0, 3.0 * d[n - 2]);
        // The Thomas algorithm: eliminate below the diagonal, then substitute back.
        for i in 1..n {
            let w = lower[i] / diagonal[i - 1];
            diagonal[i] -= w * upper[i - 1];
            rhs[i] -= w * rhs[i - 1];
        }
        let mut slope = vec![0.0; n];
        slope[n - 1] = rhs[n - 1] / diagonal[n - 1];
        for i in (0..n - 1).rev() {
            slope[i] = (rhs[i] - upper[i] * slope[i + 1]) / diagonal[i];
        }
        Spline { x, y, slope }
    }

    /// The curve at `v`: flat past the end points, a cubic Hermite curve between them.
    fn at(&self, v: f64) -> f64 {
        let n = self.x.len();
        if v <= self.x[0] {
            return self.y[0];
        }
        if v >= self.x[n - 1] {
            return self.y[n - 1];
        }
        let i = self.x[1..]
            .iter()
            .position(|&right| v <= right)
            .unwrap_or(n - 2);
        let h = self.x[i + 1] - self.x[i];
        let t = (v - self.x[i]) / h;
        let (t2, t3) = (t * t, t * t * t);
        (2.0 * t3 - 3.0 * t2 + 1.0) * self.y[i]
            + (t3 - 2.0 * t2 + t) * h * self.slope[i]
            + (-2.0 * t3 + 3.0 * t2) * self.y[i + 1]
            + (t3 - t2) * h * self.slope[i + 1]
    }
}

/// A smooth curve through `points` (sorted, distinct inputs, at least two), clamped to 0 to 1.
fn smooth(points: &[ContourPoint]) -> Vec<f32> {
    let pts: Vec<(f64, f64)> = points
        .iter()
        .map(|p| (f64::from(p.input), f64::from(p.output)))
        .collect();
    let s = Spline::new(&pts);
    (0..ENTRIES)
        .map(|k| (s.at(f64::from(input(k))) as f32).clamp(0.0, 1.0))
        .collect()
}

/// The table of `contour`; `None` for a linear one, which changes nothing.
pub(super) fn table(contour: &Contour) -> Option<Vec<f32>> {
    let Contour::Custom { points, .. } = contour else {
        return None;
    };
    let mut pts = points.clone();
    pts.sort_by(|a, b| a.input.total_cmp(&b.input));
    if pts.len() < 2 {
        return None;
    }
    // A run of points ends at each corner and at the last point; each run takes over from its
    // first point.
    let mut runs: Vec<(f32, Vec<f32>)> = Vec::new();
    let mut start = 0;
    for i in 1..pts.len() {
        if pts[i].corner || i == pts.len() - 1 {
            runs.push((pts[start].input, smooth(&pts[start..=i])));
            start = i;
        }
    }
    Some(
        (0..ENTRIES)
            .map(|k| {
                let run = runs[1..]
                    .iter()
                    .rev()
                    .find(|(from, _)| input(k) >= *from)
                    .or(runs.first());
                run.map_or(input(k), |r| r.1[k])
            })
            .collect(),
    )
}

/// Table `t` at `v`, interpolated between its two nearest entries.
pub(super) fn at(t: &[f32], v: f32) -> f32 {
    let last = t.len().saturating_sub(1);
    let pos = v.clamp(0.0, 1.0) * last as f32;
    let below = (pos.floor() as usize).min(last);
    let above = (below + 1).min(last);
    match (t.get(below), t.get(above)) {
        (Some(&a), Some(&b)) => a + (b - a) * (pos - below as f32),
        _ => v,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn p(input: f32, output: f32, corner: bool) -> ContourPoint {
        ContourPoint {
            input,
            output,
            corner,
        }
    }

    fn custom(points: Vec<ContourPoint>) -> Contour {
        Contour::Custom {
            name: "Test".into(),
            points,
        }
    }

    /// Three points against the second-derivative form of the same natural spline.
    #[test]
    fn contours_are_natural_splines() {
        let (x, y) = ([0.0f64, 0.25, 1.0], [0.0f64, 0.6, 1.0]);
        let (h0, h1) = (x[1] - x[0], x[2] - x[1]);
        // The middle second derivative; it is 0 at both ends.
        let m = 6.0 * ((y[2] - y[1]) / h1 - (y[1] - y[0]) / h0) / (2.0 * (h0 + h1));
        let cubic = |v: f64| {
            let (i, h, ml, mr) = if v < x[1] {
                (0, h0, 0.0, m)
            } else {
                (1, h1, m, 0.0)
            };
            let (a, b) = ((x[i + 1] - v) / h, (v - x[i]) / h);
            a * y[i] + b * y[i + 1] + ((a * a * a - a) * ml + (b * b * b - b) * mr) * h * h / 6.0
        };
        let t = table(&custom(vec![
            p(0.0, 0.0, false),
            p(0.25, 0.6, false),
            p(1.0, 1.0, false),
        ]))
        .unwrap();
        for i in 1..20 {
            let v = f64::from(i) / 20.0;
            let ours = f64::from(at(&t, v as f32));
            assert!((ours - cubic(v).clamp(0.0, 1.0)).abs() < 1e-3, "{v}");
        }
    }

    #[test]
    fn a_corner_splits_the_curve() {
        let t = table(&custom(vec![
            p(0.0, 0.0, false),
            p(0.5, 1.0, true),
            p(1.0, 0.0, false),
        ]))
        .unwrap();
        assert!((at(&t, 0.25) - 0.5).abs() < 1e-3);
        assert!((at(&t, 0.75) - 0.5).abs() < 1e-3);
    }

    #[test]
    fn a_linear_contour_has_no_table() {
        assert!(table(&Contour::Linear).is_none());
    }
}
