//! Type on a path: one line of text along an open or closed path (see [`Path`]).
//!
//! * **Glyphs** are moved whole, each to the point of the path under the middle of its
//!   character's advance, and turned as the path runs there: a horizontal line's baseline, or a
//!   column's center, lies along the path.
//! * **One line.** Only the first line is set on the path: the text after the first return is
//!   hidden.
//! * **Markers.** The text runs from its start marker toward its end marker, both distances along
//!   the path from its first point; round a closed path, once round from the start. Flipped, it
//!   runs from the end marker back toward the start, on the other side of the path.
//! * **Alignment** puts the text between the markers: at the start, in the middle or at the end.
//!   Text longer than the room between them starts at the start marker, and a character whose
//!   advance runs more than a sixth of the first character's size past the end marker isn't
//!   drawn.
//! * **Text a little too long** for the room between the markers, whose line fits there at 98 %
//!   of its length, is squeezed to fill the room with its paragraph's return, as wide as a space,
//!   after it: first its word spaces, by up to four fifths of their width, then the advances of
//!   all its characters but the last, and the return's, all by the same amount. Longer text is
//!   cut instead, and columns are never squeezed.
//! * **The open ends.** An open path's text ends where its last curve is 0.999 of the way along,
//!   not at its last point, as Photoshop's range of the path stops there. Flipped, it also stops
//!   where its first curve is 0.001 of the way along.

use super::{Kind, Line, Measure};
use crate::curves::{Point, Segment};
use crate::{Error, Result};

/// The most curves a path may have.
const MOST_CURVES: usize = 4096;

/// How many steps each curve is measured in.
const STEPS: usize = 256;

/// How far short of its last point an open path's text ends, in the path's parameter: the share
/// of its last curve.
pub(crate) const OPEN_END: f64 = 0.001;

/// How far a character's advance may run past the end marker and the character still be drawn,
/// as a share of the first character's size.
const OVERRUN: f64 = 1.0 / 6.0;

/// The share of its length a line on a path must fit its room at to be squeezed, its return left
/// out.
const SQUEEZED: f64 = 0.98;

/// How much shorter than [`SQUEEZED`] of its line the room may be, in pixels, for the line still
/// to be squeezed: Photoshop squeezes a line whose room on a curve is that little short.
const SQUEEZE_SLACK: f64 = 0.25;

/// The largest share of a word space's width that squeezing takes.
const SPACE_SQUEEZE: f64 = 0.8;

/// How far past a marker a character may be from rounding, in pixels.
const ROUNDING: f64 = 0.01;

/// A path text is set along (Photoshop's Type on a Path): cubic Bézier curves, each starting where
/// the one before ends. It is closed when its last curve ends where its first starts.
///
/// Its points are in pixels, x rightward and y downward. Where they are doesn't matter: the text is
/// placed by the top left corner of the path's bounds (see [`Path::corner`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    curves: Vec<[(f32, f32); 4]>,
    bounds: [f32; 4],
}

impl Path {
    /// The path of `curves`, each its first point, its two control points and its last point.
    /// Fails when there are none or more than 4096, a point isn't finite, a curve doesn't start
    /// where the one before ends, or the path has no length.
    pub fn new(curves: Vec<[(f32, f32); 4]>) -> Result<Path> {
        let bad = |why: &str| Err(Error::Invalid(format!("a path {why}")));
        if curves.is_empty() {
            return bad("needs at least one curve");
        }
        if curves.len() > MOST_CURVES {
            return bad("can't have more than 4096 curves");
        }
        if !(curves.iter().flatten()).all(|p| p.0.is_finite() && p.1.is_finite()) {
            return bad("needs finite points");
        }
        if curves.windows(2).any(|w| w[0][3] != w[1][0]) {
            return bad("needs each curve to start where the one before ends");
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
        let path = Path { curves, bounds };
        if path.measured(false).length() <= 0.0 {
            return bad("needs a length");
        }
        Ok(path)
    }

    /// The straight lines through `points`, back to the first when `closed`. Fails as
    /// [`Path::new`] does.
    pub fn polyline(points: &[(f32, f32)], closed: bool) -> Result<Path> {
        let mut curves: Vec<[(f32, f32); 4]> = points
            .windows(2)
            .map(|w| [w[0], w[0], w[1], w[1]])
            .collect();
        if let (true, Some(&first), Some(&last)) = (closed, points.first(), points.last()) {
            if first != last {
                curves.push([last, last, first, first]);
            }
        }
        Path::new(curves)
    }

    /// The closed ellipse `width` by `height` pixels whose bounds' top left corner is (0, 0), from
    /// its top, clockwise. Fails as [`Path::new`] does.
    pub fn ellipse(width: f32, height: f32) -> Result<Path> {
        // How far a quarter circle's control points are along its sides.
        const HANDLE: f32 = 0.552_284_8;
        let (rx, ry) = (width / 2.0, height / 2.0);
        let (hx, hy) = (rx * HANDLE, ry * HANDLE);
        Path::new(vec![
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

    /// The curves.
    pub fn curves(&self) -> &[[(f32, f32); 4]] {
        &self.curves
    }

    /// Whether its last curve ends where its first starts.
    pub fn is_closed(&self) -> bool {
        match (self.curves.first(), self.curves.last()) {
            (Some(first), Some(last)) => first[0] == last[3],
            _ => false,
        }
    }

    /// The top left corner of its bounds, its control points left out: placed there, the text
    /// runs along the path where its points are.
    pub fn corner(&self) -> (f32, f32) {
        (self.bounds[0], self.bounds[1])
    }

    /// The width and height of its bounds, its control points left out.
    pub fn size(&self) -> (f32, f32) {
        let [left, top, right, bottom] = self.bounds;
        (right - left, bottom - top)
    }

    /// The path measured along its length, its bounds' top left corner at (0, 0), turned around
    /// when `flip`.
    fn measured(&self, flip: bool) -> Measured {
        let (left, top) = self.corner();
        let moved = |p: (f32, f32)| (f64::from(p.0 - left), f64::from(p.1 - top));
        let mut curves: Vec<Segment> = (self.curves.iter())
            .map(|&[a, b, c, d]| Segment::Cubic(moved(a), moved(b), moved(c), moved(d)))
            .collect();
        if flip {
            curves = (curves.iter().rev())
                .map(|s| match *s {
                    Segment::Cubic(a, b, c, d) => Segment::Cubic(d, c, b, a),
                    other => other,
                })
                .collect();
        }
        Measured::new(curves)
    }

    /// The path's parameter at `length` along it from its first point, as a PSD stores where text
    /// on a path runs: the index of the curve, plus how far along that curve its Bézier
    /// parameter is. Round a closed path, the length is taken within one lap.
    pub(crate) fn parameter(&self, length: f64) -> f64 {
        let measured = self.measured(false);
        let lap = measured.length();
        let length = if self.is_closed() {
            length.rem_euclid(lap)
        } else {
            length.clamp(0.0, lap)
        };
        measured.parameter(length)
    }

    /// Where the text runs along the path from its start marker `start` to its end marker `end`
    /// (`None` for the end of an open path, or once round a closed one), in the path's parameter
    /// (see [`Path::parameter`]): round a closed path, the end is a lap later when it comes before
    /// the start.
    pub(crate) fn range(&self, start: f64, end: Option<f64>) -> (f64, f64) {
        let n = self.curves.len() as f64;
        let from = self.parameter(start);
        let to = match end.map(|end| self.parameter(end)) {
            None if self.is_closed() => from + n,
            None => n - OPEN_END,
            Some(to) if self.is_closed() && to <= from => to + n,
            Some(to) if self.is_closed() => to,
            Some(to) => to.min(n - OPEN_END),
        };
        (from, to)
    }

    /// How long the room is between start marker `start` and end marker `end` (`None` for the
    /// end of an open path, or once round a closed one), in pixels: open paths' ends included.
    pub(crate) fn room(&self, start: f64, end: Option<f64>) -> f64 {
        let lap = self.measured(false).length();
        match end {
            None if self.is_closed() => lap,
            Some(end) if self.is_closed() => match (end - start).rem_euclid(lap) {
                0.0 => lap,
                room => room,
            },
            end => (end.unwrap_or(lap).min(lap) - start).max(0.0),
        }
    }
}

/// Squeezes `line`, set horizontally with its characters' `measures`, to fill `room` with its
/// paragraph's return after it, when the two run past the room but the line alone fits it at
/// [`SQUEEZED`] of its length (see [`SQUEEZE_SLACK`]). The line is then as long as the room.
pub(super) fn squeeze(line: &mut Line, measures: &[Measure], room: f64) {
    let Some(last) = measures.iter().max_by(|a, b| a.start.total_cmp(&b.start)) else {
        return;
    };
    // The line with the last character's tracking, then the return, as wide as a space.
    let over = line.width + last.after + last.unit - room;
    if over <= 0.0 || line.width * SQUEEZED > room + SQUEEZE_SLACK {
        return;
    }
    // The word spaces first, then every advance but the last character's, and the return's.
    let spaces: f64 = (measures.iter())
        .filter(|m| m.kind == Kind::Space)
        .map(|m| m.width)
        .sum();
    let share = match spaces > 0.0 {
        true => (over / spaces).min(SPACE_SQUEEZE),
        false => 0.0,
    };
    let each = (over - share * spaces) / measures.len() as f64;
    let mut order: Vec<&Measure> = measures.iter().collect();
    order.sort_by(|a, b| a.start.total_cmp(&b.start));
    // Each character's start, and how much shorter the line is before it and with it.
    let mut cuts = Vec::with_capacity(order.len());
    let mut before = 0.0;
    for (i, m) in order.iter().enumerate() {
        let mut own = if m.kind == Kind::Space {
            share * m.width
        } else {
            0.0
        };
        if i + 1 < order.len() {
            own += each;
        }
        cuts.push((m.start, before, before + own));
        before += own;
    }
    // How much shorter the line is before `x`.
    let shorter = |x: f64| {
        (cuts.iter())
            .take_while(|(start, ..)| *start < x - ROUNDING)
            .last()
            .map_or(0.0, |&(_, _, with)| with)
    };
    for g in &mut line.glyphs {
        let Some(&(_, before, with)) = (cuts.iter())
            .take_while(|(start, ..)| *start <= g.along.0 + ROUNDING)
            .last()
        else {
            continue;
        };
        g.x -= before;
        g.along = (g.along.0 - before, g.along.1 - with);
    }
    for reach in line.reach.iter_mut().flatten() {
        *reach = (reach.0 - shorter(reach.0), reach.1 - shorter(reach.1));
    }
    line.width = room;
}

/// `curves` as segments.
fn segments(curves: &[[(f32, f32); 4]]) -> impl Iterator<Item = Segment> + '_ {
    let point = |p: (f32, f32)| (f64::from(p.0), f64::from(p.1));
    (curves.iter()).map(move |&[a, b, c, d]| Segment::Cubic(point(a), point(b), point(c), point(d)))
}

/// A point of a measured path: its curve, the curve's parameter there and the length to it.
#[derive(Clone, Copy, Debug)]
struct Step {
    curve: usize,
    t: f64,
    length: f64,
}

/// Curves measured along their length, in steps.
#[derive(Clone, Debug)]
struct Measured {
    curves: Vec<Segment>,
    steps: Vec<Step>,
}

impl Measured {
    fn new(curves: Vec<Segment>) -> Measured {
        let mut steps = Vec::with_capacity(curves.len() * STEPS + 1);
        let mut length = 0.0;
        let mut previous: Option<Point> = None;
        for (i, curve) in curves.iter().enumerate() {
            for k in 0..=STEPS {
                let t = k as f64 / STEPS as f64;
                let p = curve.at(t);
                if let Some(q) = previous {
                    length += (p.0 - q.0).hypot(p.1 - q.1);
                }
                previous = Some(p);
                steps.push(Step {
                    curve: i,
                    t,
                    length,
                });
            }
        }
        Measured { curves, steps }
    }

    fn length(&self) -> f64 {
        self.steps.last().map_or(0.0, |s| s.length)
    }

    /// The curve and its parameter at `length` along, within the path.
    fn locate(&self, length: f64) -> (usize, f64) {
        let at = self.steps.partition_point(|s| s.length < length);
        match (
            at.checked_sub(1).and_then(|i| self.steps.get(i)),
            self.steps.get(at),
        ) {
            (Some(a), Some(b)) if a.curve == b.curve && b.length > a.length => {
                let share = (length - a.length) / (b.length - a.length);
                (a.curve, a.t + share * (b.t - a.t))
            }
            (_, Some(b)) => (b.curve, b.t),
            (Some(a), None) => (a.curve, a.t),
            (None, None) => (0, 0.0),
        }
    }

    /// The path's parameter at `length` along it (see [`Path::parameter`]).
    fn parameter(&self, length: f64) -> f64 {
        if length >= self.length() {
            return self.curves.len() as f64;
        }
        let (curve, t) = self.locate(length);
        curve as f64 + t
    }

    /// The length along the path at parameter `parameter`.
    fn length_at(&self, parameter: f64) -> f64 {
        let curve = (parameter.floor().max(0.0) as usize).min(self.curves.len().saturating_sub(1));
        let t = (parameter - curve as f64).clamp(0.0, 1.0);
        let first = curve * (STEPS + 1);
        let k = ((t * STEPS as f64).floor() as usize).min(STEPS - 1);
        let (a, b) = (self.steps[first + k], self.steps[first + k + 1]);
        a.length + (t - a.t) / (b.t - a.t) * (b.length - a.length)
    }

    /// The point at `length` along the path and the unit direction it runs there; past either
    /// end, the path goes on straight.
    fn at(&self, length: f64) -> (Point, Point) {
        let total = self.length();
        let inside = length.clamp(0.0, total);
        let (curve, t) = self.locate(inside);
        let direction = self.direction(curve, t);
        let p = self.curves[curve].at(t);
        let past = length - inside;
        (
            (p.0 + past * direction.0, p.1 + past * direction.1),
            direction,
        )
    }

    /// The unit direction of curve `curve` at `t`: where its handle is on its end point, that of
    /// the steps around it.
    fn direction(&self, curve: usize, t: f64) -> Point {
        let Segment::Cubic(a, b, c, d) = self.curves[curve] else {
            return (1.0, 0.0);
        };
        let u = 1.0 - t;
        let w = [3.0 * u * u, 6.0 * u * t, 3.0 * t * t];
        let dx = w[0] * (b.0 - a.0) + w[1] * (c.0 - b.0) + w[2] * (d.0 - c.0);
        let dy = w[0] * (b.1 - a.1) + w[1] * (c.1 - b.1) + w[2] * (d.1 - c.1);
        let (dx, dy) = match dx.hypot(dy) > 1e-9 {
            true => (dx, dy),
            false => {
                let h = 1.0 / STEPS as f64;
                let (p, q) = (
                    self.curves[curve].at((t - h).max(0.0)),
                    self.curves[curve].at((t + h).min(1.0)),
                );
                (q.0 - p.0, q.1 - p.1)
            }
        };
        let norm = dx.hypot(dy);
        if norm > 0.0 {
            (dx / norm, dy / norm)
        } else {
            (1.0, 0.0)
        }
    }
}

/// Where text goes along a path: see the module's notes.
#[derive(Clone, Debug)]
pub(crate) struct Along {
    /// The path, turned around when flipped, followed twice when closed.
    measured: Measured,
    /// Where the text may start and end, as lengths along `measured`.
    start: f64,
    end: f64,
    /// Where the text's origin is along `measured`.
    origin: f64,
    /// How far a character's advance may run past `end`.
    overrun: f64,
    /// Whether the lines are columns.
    vertical: bool,
}

impl Along {
    /// The text along `path` from its start marker `start` to its end marker `end` (see
    /// [`Path::range`]), turned around when `flip`, its lines `vertical` or not. A line of
    /// `width` placed at the text's origin by `anchor` (0 at its start, 1 at its end) sits between
    /// the markers so; the first character is `size` pixels.
    pub(crate) fn new(
        path: &Path,
        (start, end, flip): (f64, Option<f64>, bool),
        (width, anchor, size): (f64, f64, f64),
        vertical: bool,
    ) -> Along {
        let (from, to) = path.range(start, end);
        let drawn = path.measured(false);
        let lap = drawn.length();
        let n = path.curves.len() as f64;
        // The range as lengths along the path as drawn.
        let length = |parameter: f64| {
            let laps = (parameter / n).floor().max(0.0);
            drawn.length_at(parameter - laps * n) + laps * lap
        };
        let (from, to) = (length(from), length(to));
        let mut measured = path.measured(flip);
        if path.is_closed() {
            let mut twice = measured.curves.clone();
            twice.extend(measured.curves.clone());
            measured = Measured::new(twice);
        }
        // Flipped, the text starts at the end marker.
        let begin = match flip {
            true if path.is_closed() => (lap - to).rem_euclid(lap),
            true => lap - to,
            false => from,
        };
        let (start, mut end) = (begin, begin + (to - from).max(0.0));
        // Flipped, an open path's text stops short of its first point too.
        if flip && !path.is_closed() {
            end = end.min(lap - drawn.length_at(OPEN_END));
        }
        let room = end.min(measured.length()) - start;
        let origin = match width <= room {
            true => start + room * anchor,
            false => start + width * anchor,
        };
        Along {
            measured,
            start,
            end,
            origin,
            overrun: size * OVERRUN,
            vertical,
        }
    }

    /// Where text-space point (`x`, `y`) of a line goes, bent with the path: as far along the path
    /// as it is along the line, and as far from the path as it is from the line's middle (its
    /// baseline, or a column's center).
    pub(crate) fn bend(&self, (x, y): Point) -> Point {
        let (along, across) = if self.vertical { (y, x) } else { (x, y) };
        let ((px, py), (dx, dy)) = self.measured.at(self.origin + along);
        if self.vertical {
            (px + across * dy, py - across * dx)
        } else {
            (px - across * dy, py + across * dx)
        }
    }

    /// Where a glyph whose character's advance runs from `along.0` to `along.1` along its line
    /// goes: a map of text space that moves it whole to the path, as `[a, b, c, d, e, f]` taking
    /// (x, y) to (a x + c y + e, b x + d y + f). `None` when it isn't drawn.
    pub(crate) fn place(&self, along: (f64, f64)) -> Option<[f64; 6]> {
        let (from, to) = (self.origin + along.0, self.origin + along.1);
        let last = self.end.min(self.measured.length());
        if from < self.start - ROUNDING || to > last + self.overrun + ROUNDING {
            return None;
        }
        let middle = (along.0 + along.1) / 2.0;
        let ((x, y), (dx, dy)) = self.measured.at(self.origin + middle);
        // A horizontal line's x runs along the path and its y to the path's right; a column's y
        // runs along it and its x to its left.
        Some(if self.vertical {
            [dy, -dx, dx, dy, x - dx * middle, y - dy * middle]
        } else {
            [dx, dy, -dy, dx, x - dx * middle, y - dy * middle]
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-3
    }

    fn square() -> Path {
        Path::polyline(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)], true).unwrap()
    }

    #[test]
    fn a_closed_path_is_measured_round_one_lap() {
        let square = square();
        assert!(square.is_closed() && square.curves().len() == 4);
        assert!(near(square.parameter(15.0), 1.5) && near(square.parameter(55.0), 1.5));
        assert!(near(square.parameter(-5.0), 3.5));
        let (from, to) = square.range(15.0, None);
        assert!(near(from, 1.5) && near(to, 5.5), "{from} {to}");
        // An end before the start is a lap later.
        let (from, to) = square.range(25.0, Some(5.0));
        assert!(near(from, 2.5) && near(to, 4.5), "{from} {to}");
    }

    #[test]
    fn an_open_path_ends_short_of_its_last_point() {
        let open = Path::polyline(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)], false).unwrap();
        assert!(!open.is_closed());
        assert!(near(open.parameter(-5.0), 0.0) && near(open.parameter(25.0), 2.0));
        let (from, to) = open.range(5.0, None);
        assert!(near(from, 0.5) && near(to, 1.999), "{from} {to}");
    }

    #[test]
    fn glyphs_turn_with_the_path() {
        // Down the right side of the square, a glyph's x runs down.
        let along = Along::new(&square(), (10.0, None, false), (4.0, 0.0, 10.0), false);
        let [a, b, c, d, e, f] = along.place((2.0, 4.0)).unwrap();
        let map = |x: f64, y: f64| (a * x + c * y + e, b * x + d * y + f);
        let (x, y) = map(3.0, 0.0);
        assert!(near(x, 10.0) && near(y, 3.0), "{x} {y}");
        // Below the baseline is right of the path as it runs: inside the square.
        let (x, y) = map(3.0, 2.0);
        assert!(near(x, 8.0) && near(y, 3.0), "{x} {y}");
    }

    #[test]
    fn text_is_aligned_between_its_markers() {
        let line = Path::polyline(&[(0.0, 0.0), (100.0, 0.0)], false).unwrap();
        let middle = |anchor: f64, flip: bool| {
            let along = Along::new(&line, (20.0, Some(60.0), flip), (10.0, anchor, 10.0), false);
            let [_, _, _, _, e, _] = along.place((0.0, 0.0)).unwrap();
            e
        };
        assert!(near(middle(0.0, false), 20.0) && near(middle(1.0, false), 60.0));
        assert!(near(middle(0.5, false), 40.0));
        // Flipped, it runs from the end marker back: x = 0 is at 60, going left.
        assert!(near(middle(0.0, true), 60.0), "{}", middle(0.0, true));
    }

    #[test]
    fn a_character_past_the_end_is_hidden() {
        let line = Path::polyline(&[(0.0, 0.0), (100.0, 0.0)], false).unwrap();
        let along = Along::new(&line, (0.0, Some(50.0), false), (200.0, 0.0, 12.0), false);
        assert!(along.place((40.0, 51.9)).is_some());
        assert!(along.place((45.0, 52.1)).is_none());
        assert!(along.place((-1.0, 5.0)).is_none());
    }

    #[test]
    fn broken_paths_are_refused() {
        let line = |a, b| [a, a, b, b];
        assert!(Path::new(Vec::new()).is_err());
        assert!(Path::polyline(&[(1.0, 1.0), (1.0, 1.0)], false).is_err());
        assert!(Path::polyline(&[(0.0, 0.0), (f32::NAN, 5.0)], false).is_err());
        let apart = vec![line((0.0, 0.0), (9.0, 9.0)), line((8.0, 9.0), (0.0, 9.0))];
        assert!(Path::new(apart).is_err());
    }
}
