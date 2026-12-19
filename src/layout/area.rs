//! Area type: text set in a closed shape (see [`Shape`]), whose outline cuts each line's room.
//!
//! * **Baselines** are a leading apart, from the first one below the top of the shape's bounds, as
//!   in a box, down to the shape's bottom (see Mixed sizes). A paragraph starts on a baseline of
//!   its own.
//! * **Slots.** A line has the room that is inside the shape both at its baseline and nine tenths
//!   of the height of `d` above it. Where the shape cuts that room in pieces, as between the arms
//!   of a U, each piece is a slot of its own: the text goes on from one to the next, left to
//!   right, or right to left in a right-to-left paragraph, aligned in each.
//! * **Indents** are measured from the outer edges: the start indent in the first slot of each
//!   baseline, the end indent in the last.
//! * **Empty slots.** A slot too narrow for the next word, and for any part of it that may end
//!   with a hyphen, stays empty when a later slot fits it. A word that fits none of the slots left
//!   is cut, in the first that one of its characters fits. With the every-line composer, a ragged
//!   paragraph of one word never runs past its slot, as other lines may (see `compose.rs`).
//! * **Mixed sizes.** A baseline goes by the characters on it, in all its slots: the largest of
//!   their leadings and heights of `d`. They depend on where the lines break, and the breaks on
//!   them: the paragraph is broken again until they agree (see `set_lines`).
//! * **Columns.** Vertical type is set as horizontal type would be in the shape turned a quarter
//!   turn clockwise: columns a leading apart from edge to edge, from the first inside the right
//!   edge of the shape's bounds, as in a box, leftward. A column has the room that is inside the
//!   shape across nine tenths of the largest height of `d`, centered on the column; its
//!   slots go top to bottom, the start indent at the top and the end indent at the bottom.

use crate::curves::{Point, Segment};
use crate::{Error, Result};

/// How far above its baseline a line's room is measured, as a share of the height of `d`.
pub(super) const BAND: f64 = 0.9;

/// How far a shape's curves may be from the straight lines they are measured by, in pixels.
const FLATNESS: f64 = 1.0 / 128.0;

/// The most curves a shape may have.
const MOST_CURVES: usize = 4096;

/// A closed shape text is set in (Photoshop's Area Type): an outline of cubic Bézier curves, each
/// starting where the one before ends, closed by a straight line if it doesn't end where it
/// starts. What is inside follows the nonzero winding rule: the middle of a five-pointed star drawn
/// in one stroke is inside.
///
/// Its points are in pixels, x rightward and y downward. Where they are doesn't matter: the text is
/// placed by the top left corner of the shape's bounds (see [`Shape::corner`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    curves: Vec<[(f32, f32); 4]>,
    bounds: [f32; 4],
}

impl Shape {
    /// The shape of `curves`, each its first point, its two control points and its last point.
    /// Fails when there are none or more than 4096, a point isn't finite, a curve doesn't start
    /// where the one before ends, or the shape has no width or no height.
    pub fn new(mut curves: Vec<[(f32, f32); 4]>) -> Result<Shape> {
        let bad = |why: &str| Err(Error::Invalid(format!("a shape {why}")));
        let (Some(first), Some(last)) = (curves.first(), curves.last()) else {
            return bad("needs at least one curve");
        };
        let (start, end) = (first[0], last[3]);
        if curves.len() > MOST_CURVES {
            return bad("can't have more than 4096 curves");
        }
        if !(curves.iter().flatten()).all(|p| p.0.is_finite() && p.1.is_finite()) {
            return bad("needs finite points");
        }
        if curves.windows(2).any(|w| w[0][3] != w[1][0]) {
            return bad("needs each curve to start where the one before ends");
        }
        if start != end {
            curves.push([end, end, start, start]);
        }
        let bounds = segments(&curves).map(|s| s.bounds()).reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        });
        let bounds = bounds.unwrap_or_default().map(|v| v as f32);
        let [left, top, right, bottom] = bounds;
        if !(right > left && bottom > top) {
            return bad("needs a width and a height");
        }
        Ok(Shape { curves, bounds })
    }

    /// The polygon through `corners`. Fails as [`Shape::new`] does.
    pub fn polygon(corners: &[(f32, f32)]) -> Result<Shape> {
        let next = corners.iter().cycle().skip(1);
        Shape::new(
            (corners.iter().zip(next))
                .map(|(&a, &b)| [a, a, b, b])
                .collect(),
        )
    }

    /// The ellipse `width` by `height` pixels whose bounds' top left corner is (0, 0). Fails as
    /// [`Shape::new`] does.
    pub fn ellipse(width: f32, height: f32) -> Result<Shape> {
        // How far a quarter circle's control points are along its sides.
        const HANDLE: f32 = 0.552_284_8;
        let (rx, ry) = (width / 2.0, height / 2.0);
        let (hx, hy) = (rx * HANDLE, ry * HANDLE);
        Shape::new(vec![
            [(rx, 0.0), (rx + hx, 0.0), (width, ry - hy), (width, ry)],
            [
                (width, ry),
                (width, ry + hy),
                (rx + hx, height),
                (rx, height),
            ],
            [(rx, height), (rx - hx, height), (0.0, ry + hy), (0.0, ry)],
            [(0.0, ry), (0.0, ry - hy), (rx - hx, 0.0), (rx, 0.0)],
        ])
    }

    /// The curves, the last one ending where the first starts.
    pub fn curves(&self) -> &[[(f32, f32); 4]] {
        &self.curves
    }

    /// The top left corner of its bounds, its control points left out: placed there, the text is
    /// inside the shape where its points are.
    pub fn corner(&self) -> (f32, f32) {
        (self.bounds[0], self.bounds[1])
    }

    /// The width and height of its bounds, its control points left out.
    pub fn size(&self) -> (f32, f32) {
        let [left, top, right, bottom] = self.bounds;
        (right - left, bottom - top)
    }

    /// The shape as the lines that are set in it see it: as it is, or for columns (when
    /// `vertical`) turned a quarter turn counterclockwise, its right edge on top.
    pub(super) fn area(&self, vertical: bool) -> Area {
        let [left, top, right, bottom] = self.bounds.map(f64::from);
        let mut edges = Vec::new();
        for segment in segments(&self.curves) {
            segment
                .map(|(x, y)| match vertical {
                    true => (y - top, right - x),
                    false => (x - left, y - top),
                })
                .flatten(FLATNESS, |a, b| edges.push((a, b)));
        }
        Area {
            edges,
            height: if vertical { right - left } else { bottom - top },
        }
    }
}

/// `curves` as segments.
fn segments(curves: &[[(f32, f32); 4]]) -> impl Iterator<Item = Segment> + '_ {
    let point = |p: (f32, f32)| (f64::from(p.0), f64::from(p.1));
    (curves.iter()).map(move |&[a, b, c, d]| Segment::Cubic(point(a), point(b), point(c), point(d)))
}

/// A shape as straight edges, the top left corner of its bounds at (0, 0).
#[derive(Clone, Debug)]
pub(super) struct Area {
    edges: Vec<(Point, Point)>,
    pub(super) height: f64,
}

/// A place for a line: its baseline, how many baselines of its paragraph are above it, and where
/// its room starts and how long it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Slot {
    pub(super) row: usize,
    pub(super) baseline: f64,
    pub(super) left: f64,
    pub(super) width: f64,
}

impl Area {
    /// The pieces inside it along the horizontal line at `y`, left to right.
    fn inside(&self, y: f64) -> Vec<(f64, f64)> {
        // Where the outline crosses the line, and whether it goes down there.
        let mut crossings: Vec<(f64, bool)> = (self.edges.iter())
            .filter(|(a, b)| (a.1 <= y) != (b.1 <= y))
            .map(|(a, b)| {
                let x = a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0);
                (x, a.1 <= y)
            })
            .collect();
        crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut out, mut winding, mut from) = (Vec::new(), 0, 0.0);
        for (x, down) in crossings {
            if winding == 0 {
                from = x;
            }
            winding += if down { 1 } else { -1 };
            if winding == 0 {
                out.push((from, x));
            }
        }
        out
    }

    /// The slots on `baseline`, its paragraph's `row`th, with the room that is inside from `band`
    /// above it to `band` below it, less the paragraph's start and end indents `indents`: from left
    /// to right, or from right to left when `right_to_left`.
    pub(super) fn slots(
        &self,
        row: usize,
        baseline: f64,
        (up, down): (f64, f64),
        (start, end): (f64, f64),
        right_to_left: bool,
    ) -> Vec<Slot> {
        let (above, below) = (self.inside(baseline - up), self.inside(baseline + down));
        let mut pieces: Vec<(f64, f64)> = (above.iter())
            .flat_map(|a| below.iter().map(|b| (a.0.max(b.0), a.1.min(b.1))))
            .filter(|(left, right)| right > left)
            .collect();
        pieces.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (on_left, on_right) = if right_to_left {
            (end, start)
        } else {
            (start, end)
        };
        if let Some(first) = pieces.first_mut() {
            first.0 += on_left;
        }
        if let Some(last) = pieces.last_mut() {
            last.1 -= on_right;
        }
        if right_to_left {
            pieces.reverse();
        }
        (pieces.into_iter())
            .filter(|(left, right)| right > left)
            .map(|(left, right)| Slot {
                row,
                baseline,
                left,
                width: right - left,
            })
            .collect()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// `x` to a millionth of a pixel.
    fn round(x: f64) -> f64 {
        (x * 1e6).round() / 1e6
    }

    /// The slots of a shape as (baseline, left, right).
    fn slots(shape: &Shape, first: f64, leading: f64, d_height: f64) -> Vec<(f64, f64, f64)> {
        let area = shape.area(false);
        (0..)
            .map(|row| (row, first + row as f64 * leading))
            .take_while(|(_, baseline)| *baseline <= area.height)
            .flat_map(|(row, y)| area.slots(row, y, (BAND * d_height, 0.0), (0.0, 0.0), false))
            .map(|s| (s.baseline, s.left, s.left + s.width))
            .map(|(y, left, right)| (y, round(left), round(right)))
            .collect()
    }

    #[test]
    fn a_line_has_the_room_inside_at_its_baseline_and_above_it() {
        // A triangle 100 by 100, its tip up: it is as wide as it is far from its top.
        let tip_up = Shape::polygon(&[(50.0, 0.0), (100.0, 100.0), (0.0, 100.0)]).unwrap();
        // Baselines at 30, 60 and 90, measured 18 above them.
        let found = slots(&tip_up, 30.0, 30.0, 20.0);
        let expected = [(30.0, 44.0, 56.0), (60.0, 29.0, 71.0), (90.0, 14.0, 86.0)];
        for (a, b) in found.iter().zip(expected) {
            assert!(
                (a.1 - b.1).abs() < 1e-9 && (a.2 - b.2).abs() < 1e-9,
                "{a:?} {b:?}"
            );
        }
        assert_eq!(found.len(), 3);
        // Tip down, at the baseline.
        let tip_down = Shape::polygon(&[(0.0, 0.0), (100.0, 0.0), (50.0, 100.0)]).unwrap();
        let (_, left, right) = slots(&tip_down, 30.0, 100.0, 20.0)[0];
        assert!((left - 15.0).abs() < 1e-9 && (right - 85.0).abs() < 1e-9);
    }

    #[test]
    fn each_arm_of_a_u_is_a_slot() {
        let corners = [
            (10.0, 5.0),
            (40.0, 5.0),
            (40.0, 55.0),
            (70.0, 55.0),
            (70.0, 5.0),
            (110.0, 5.0),
            (110.0, 105.0),
            (10.0, 105.0),
        ];
        let u = Shape::polygon(&corners).unwrap();
        assert_eq!((u.corner(), u.size()), ((10.0, 5.0), (100.0, 100.0)));
        let expected = [(40.0, 0.0, 30.0), (40.0, 60.0, 100.0), (80.0, 0.0, 100.0)];
        assert_eq!(slots(&u, 40.0, 40.0, 10.0), expected);
        // Right to left, the start indent is on the right, the end indent on the left.
        let backward = u.area(false).slots(0, 40.0, (9.0, 0.0), (7.0, 3.0), true);
        let found = backward.iter().map(|s| (round(s.left), round(s.width)));
        assert_eq!(found.collect::<Vec<_>>(), [(60.0, 33.0), (3.0, 27.0)]);
    }

    #[test]
    fn a_star_is_inside_in_its_middle() {
        let corner = |k: u32| {
            let angle = (f64::from(k) * 144.0 - 90.0).to_radians();
            let (x, y) = (angle.cos(), angle.sin());
            (100.0 + 100.0 * x as f32, 100.0 + 100.0 * y as f32)
        };
        let star = Shape::polygon(&[0, 1, 2, 3, 4].map(corner)).unwrap();
        // Through the pentagon in its middle, then through its two legs.
        assert_eq!(star.area(false).inside(100.0).len(), 1);
        assert_eq!(star.area(false).inside(160.0).len(), 2);
    }

    #[test]
    fn columns_see_the_shape_turned() {
        // A triangle, its tip on the left: turned, its tip is at the bottom.
        let tip_left = Shape::polygon(&[(0.0, 50.0), (100.0, 0.0), (100.0, 100.0)]).unwrap();
        let area = tip_left.area(true);
        assert_eq!(area.height, 100.0);
        // The column whose center is 20 left of the right edge, 10 wide: from 12.5 to 87.5 down.
        let found = area.slots(0, 20.0, (5.0, 5.0), (0.0, 0.0), false);
        let found: Vec<_> = found
            .iter()
            .map(|s| (round(s.left), round(s.width)))
            .collect();
        assert_eq!(found, [(12.5, 75.0)]);
    }

    #[test]
    fn an_ellipse_fills_its_box() {
        let e = Shape::ellipse(200.0, 100.0).unwrap();
        assert_eq!((e.corner(), e.size()), ((0.0, 0.0), (200.0, 100.0)));
        // At a quarter of its height, √3 / 2 of its width.
        let (_, left, right) = slots(&e, 25.0, 1000.0, 0.0)[0];
        assert!((right - left - 173.205).abs() < 0.1, "{left} {right}");
    }

    #[test]
    fn broken_shapes_are_refused_and_open_ones_closed() {
        let line = |a, b| [a, a, b, b];
        assert!(Shape::new(Vec::new()).is_err());
        assert!(Shape::polygon(&[(0.0, 0.0), (10.0, 0.0)]).is_err());
        assert!(Shape::polygon(&[(0.0, 0.0), (10.0, 0.0), (f32::NAN, 5.0)]).is_err());
        let apart = vec![line((0.0, 0.0), (9.0, 9.0)), line((8.0, 9.0), (0.0, 9.0))];
        assert!(Shape::new(apart).is_err());
        let open = vec![line((0.0, 0.0), (9.0, 9.0)), line((9.0, 9.0), (0.0, 9.0))];
        let closed = Shape::new(open).unwrap();
        assert_eq!(closed.curves()[2][3], (0.0, 0.0));
    }
}
