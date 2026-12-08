//! Warp Text (Photoshop's Type > Warp Text): type bent through one of fifteen styles.
//!
//! * **Patch.** Each style is a Bézier patch over the text box: a grid of control points that, at
//!   rest, leaves the box as it is. Each point of an outline goes where the patch takes it, so
//!   letters bend with the line.
//! * **Bend.** A style moves its control points by the bend. The Arc, Arch, Bulge and Shell styles
//!   bend edges of the box into circular arcs of up to half a turn; the others move points by a
//!   multiple of the bend. A negative bend goes the other way. On a wide box a strong one can
//!   make two edges cross, the text between them folding over.
//! * **Orientation.** A vertical warp is the same grid with its axes swapped: what ran along the
//!   box's width runs down its height. Twist is the same both ways.
//! * **Distortions.** They scale each row of control points, then each column, about its middle.
//!   What they do depends on how many rows and columns the style has (see [`patch_size`]).
//!   Every patch is then held as 4 × 4 points.

use std::f64::consts::PI;

use crate::curves::{Path, Point};
use crate::{Error, Orientation, Result};

/// How type is warped (Photoshop's Warp Text dialog): a style, and how strongly it is applied.
///
/// The warp bends the whole text box, underlines and strikethroughs with it. As in Photoshop,
/// text with faux bold can't be warped.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Warp {
    /// The shape the text is bent into.
    pub style: WarpStyle,
    /// How far it is bent, in percent: -100 to 100. Negative values bend it the other way.
    pub bend: f32,
    /// Horizontal distortion, in percent: -100 to 100. The text's right side grows and its left
    /// side shrinks, or the reverse when negative.
    pub horizontal_distortion: f32,
    /// Vertical distortion, in percent: -100 to 100. The text's bottom grows and its top shrinks,
    /// or the reverse when negative.
    pub vertical_distortion: f32,
    /// Whether the style runs across the text box or down it, whatever the text's own
    /// orientation.
    pub orientation: Orientation,
}

/// A warp's shape, as the Warp Text dialog lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WarpStyle {
    /// Arc: the box bent around a circle.
    Arc,
    /// Arc Lower: its bottom edge bent into an arc.
    ArcLower,
    /// Arc Upper: its top edge bent into an arc.
    ArcUpper,
    /// Arch: both edges bent the same way, letters staying upright.
    Arch,
    /// Bulge: both edges bent outward.
    Bulge,
    /// Shell Lower: the bottom fanned out.
    ShellLower,
    /// Shell Upper: the top fanned out.
    ShellUpper,
    /// Flag: both edges in a wave.
    Flag,
    /// Wave: a wave inside straight edges.
    Wave,
    /// Fish: the edges crossing toward one end.
    Fish,
    /// Rise: one end higher than the other.
    Rise,
    /// Fisheye: the middle magnified, the edges straight.
    Fisheye,
    /// Inflate: every side bent outward.
    Inflate,
    /// Squeeze: the top and bottom bent outward, the sides inward.
    Squeeze,
    /// Twist: the middle turned.
    Twist,
}

impl Warp {
    /// `style` bent by `bend` percent, across the text box, without distortion.
    pub fn new(style: WarpStyle, bend: f32) -> Warp {
        Warp {
            style,
            bend,
            horizontal_distortion: 0.0,
            vertical_distortion: 0.0,
            orientation: Orientation::Horizontal,
        }
    }

    /// Whether it leaves the text as it is: its bend and distortions are all 0.
    pub(crate) fn is_flat(&self) -> bool {
        self.bend == 0.0 && self.horizontal_distortion == 0.0 && self.vertical_distortion == 0.0
    }

    /// Checks every percentage is from -100 to 100.
    pub(crate) fn check(&self) -> Result<()> {
        for (what, v) in [
            ("bend", self.bend),
            ("horizontal distortion", self.horizontal_distortion),
            ("vertical distortion", self.vertical_distortion),
        ] {
            if !(-100.0..=100.0).contains(&v) {
                return Err(Error::Invalid(format!(
                    "a warp's {what} must be -100 to 100 percent, not {v}"
                )));
            }
        }
        Ok(())
    }
}

/// A grid of control points, `[row][column]`, in shares of the text box: x rightward and y
/// downward, 0 to 1.
type Grid = [[Point; 4]; 4];

/// A warp over one text box.
#[derive(Clone, Debug)]
pub(crate) struct Patch {
    grid: Grid,
    origin: Point,
    size: Point,
}

/// How far the chords an outline is cut into before it is bent may be from its curves, in
/// pixels.
const FLATNESS: f64 = 1.0 / 64.0;

/// How long those chords may be: a share of the box's shorter side, and at least this many
/// pixels.
const CHORD_SHARE: f64 = 1.0 / 32.0;
const SHORTEST_CHORD: f64 = 0.5;

/// How much warped outlines grow on every side once bent, in pixels, whatever the size and the
/// anti-aliasing: measured against the weight Photoshop draws warped type at.
pub(crate) const WARPED_GROWTH: f64 = 0.145;

impl Patch {
    /// `warp` over `text_box`, `[left, top, right, bottom]`; `None` when the box is empty.
    pub(crate) fn new(warp: &Warp, text_box: [f64; 4]) -> Option<Patch> {
        let [left, top, right, bottom] = text_box;
        let (width, height) = (right - left, bottom - top);
        let share = |v: f32| f64::from(v) / 100.0;
        let (bend, across, down) = (
            share(warp.bend),
            share(warp.horizontal_distortion),
            share(warp.vertical_distortion),
        );
        if !(width > 0.0 && height > 0.0 && width.is_finite() && height.is_finite()) {
            return None;
        }
        let vertical = warp.orientation == Orientation::Vertical;
        Some(Patch {
            grid: control_points(warp.style, bend, (across, down), vertical, height / width),
            origin: (left, top),
            size: (width, height),
        })
    }

    /// Where the point `p` goes.
    fn bend(&self, p: Point) -> Point {
        let u = bernstein((p.0 - self.origin.0) / self.size.0);
        let v = bernstein((p.1 - self.origin.1) / self.size.1);
        let (mut x, mut y) = (0.0, 0.0);
        for (row, wv) in self.grid.iter().zip(v) {
            for (point, wu) in row.iter().zip(u) {
                x += wu * wv * point.0;
                y += wu * wv * point.1;
            }
        }
        (
            self.origin.0 + x * self.size.0,
            self.origin.1 + y * self.size.1,
        )
    }

    /// `path` bent. A bent Bézier curve isn't one anymore: it becomes short straight lines.
    pub(crate) fn apply(&self, path: &Path) -> Path {
        let longest = (self.size.0.min(self.size.1) * CHORD_SHARE).max(SHORTEST_CHORD);
        path.chords(FLATNESS, longest).map(|p| self.bend(p))
    }
}

/// The weights of a cubic Bézier curve's four points at `t`.
fn bernstein(t: f64) -> [f64; 4] {
    let s = 1.0 - t;
    [s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t]
}

/// The point `t` of the way from `a` to `b`.
fn mix(a: Point, b: Point, t: f64) -> Point {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

/// The grid that leaves the box as it is.
fn rest() -> Grid {
    std::array::from_fn(|j| std::array::from_fn(|i| (i as f64 / 3.0, j as f64 / 3.0)))
}

/// The cubic Bézier curve closest to an arc of a circle of `radius` around `center`, from `half`
/// radians left of the vertical to `half` right of it; above the center when `up`, else below.
fn arc(center: Point, radius: f64, half: f64, up: bool) -> [Point; 4] {
    let down = if up { -1.0 } else { 1.0 };
    let (sin, cos) = half.sin_cos();
    let handle = 4.0 / 3.0 * (half / 2.0).tan() * radius;
    let y = center.1 + down * radius * cos;
    let (left, right) = (center.0 - radius * sin, center.0 + radius * sin);
    let (dx, dy) = (handle * cos, down * handle * sin);
    [
        (left, y),
        (left + dx, y + dy),
        (right - dx, y + dy),
        (right, y),
    ]
}

/// Half the angle an edge turns through at `bend`, in radians: a half turn in all at 100 %.
fn half_angle(bend: f64) -> f64 {
    bend.abs() * PI / 2.0
}

/// The box's horizontal edge at height `y` bent into an arc whose ends stay in place, in a box
/// `aspect` times as high as it is wide; upward when `up`.
fn bent_edge(y: f64, bend: f64, up: bool, aspect: f64) -> [Point; 4] {
    if bend == 0.0 {
        return std::array::from_fn(|i| (i as f64 / 3.0, y));
    }
    let half = half_angle(bend);
    let curve = arc((0.5, 0.0), 0.5 / half.sin(), half, up);
    let rise = (curve[1].1 - curve[0].1) / aspect;
    [
        (0.0, y),
        (curve[1].0, y + rise),
        (curve[2].0, y + rise),
        (1.0, y),
    ]
}

/// The Arc grid, in a box `aspect` times as high as it is wide: every row an arc around one
/// center. The edge inside the bend keeps its ends, and the radius grows by the box's height
/// toward the other edge.
fn arc_grid(bend: f64, aspect: f64) -> Grid {
    if bend == 0.0 {
        return rest();
    }
    let up = bend > 0.0;
    let half = half_angle(bend);
    let inner = 0.5 / half.sin();
    let center = if up {
        aspect + inner * half.cos()
    } else {
        -inner * half.cos()
    };
    std::array::from_fn(|j| {
        let down = j as f64 / 3.0;
        let radius = inner + aspect * if up { 1.0 - down } else { down };
        arc((0.5, center), radius, half, up).map(|(x, y)| (x, y / aspect))
    })
}

/// Rows evenly spaced from `top` to `bottom`.
fn between(top: [Point; 4], bottom: [Point; 4]) -> Grid {
    std::array::from_fn(|j| std::array::from_fn(|i| mix(top[i], bottom[i], j as f64 / 3.0)))
}

/// How many rows and columns of control points a style has before it is held as 4 × 4.
fn patch_size(style: WarpStyle) -> (usize, usize) {
    use WarpStyle::*;
    match style {
        Wave => (3, 4),
        Inflate | Squeeze => (3, 3),
        ShellLower | ShellUpper | Fisheye | Twist => (4, 4),
        Arc | ArcLower | ArcUpper | Arch | Bulge | Flag | Fish | Rise => (2, 4),
    }
}

/// The grid of `style` at `bend` (-1 to 1), across a box `aspect` times as high as it is wide.
fn bent_grid(style: WarpStyle, bend: f64, aspect: f64) -> Grid {
    use WarpStyle::*;
    let edge = |y, up| bent_edge(y, bend, up == (bend > 0.0), aspect);
    let mut grid = rest();
    let mut shift = |j: usize, i: usize, dx: f64, dy: f64| {
        grid[j][i].0 += dx * bend;
        grid[j][i].1 += dy * bend;
    };
    match style {
        Arc => return arc_grid(bend, aspect),
        Arch => return std::array::from_fn(|j| edge(j as f64 / 3.0, true)),
        Bulge => return between(edge(0.0, true), edge(1.0, false)),
        ArcLower => return between(rest()[0], edge(1.0, false)),
        ArcUpper => return between(edge(0.0, true), rest()[3]),
        // One edge and the ends of the row beside it are Arc's, the rest stays.
        ShellLower | ShellUpper => {
            let (bend, outer, beside) = match style {
                ShellLower => (-bend, 3, 2),
                _ => (bend, 0, 1),
            };
            let arc = arc_grid(bend, aspect);
            grid[outer] = arc[outer];
            (grid[beside][0], grid[beside][3]) = (arc[beside][0], arc[beside][3]);
        }
        // The inner columns move up and down.
        Flag => (0..4).for_each(|j| {
            shift(j, 1, 0.0, -2.0);
            shift(j, 2, 0.0, 2.0);
        }),
        Wave => (1..3).for_each(|j| {
            shift(j, 1, 0.0, 4.0 / 3.0);
            shift(j, 2, 0.0, -4.0 / 3.0);
        }),
        Fish => (0..4).for_each(|j| {
            let by = j as f64 * 4.0 / 3.0 - 2.0;
            shift(j, 1, 0.0, by);
            shift(j, 2, 0.0, -by);
        }),
        // The left half moves down.
        Rise => (0..4).for_each(|j| {
            shift(j, 0, 0.0, 2.0);
            shift(j, 1, 0.0, 2.0);
        }),
        // The inner points move out along the diagonals.
        Fisheye => {
            for (j, dy) in [(1, -2.0 / 3.0), (2, 2.0 / 3.0)] {
                shift(j, 1, -2.0 / 3.0, dy);
                shift(j, 2, 2.0 / 3.0, dy);
            }
        }
        // The middle of each side moves out by a third, or in for Squeeze's left and right ones,
        // the inner points by a third of that.
        Inflate | Squeeze => {
            let out = if style == Inflate { 1.0 } else { -1.0 } / 3.0;
            for k in [1, 2] {
                shift(0, k, 0.0, -1.0 / 3.0);
                shift(3, k, 0.0, 1.0 / 3.0);
                shift(k, 0, -out, 0.0);
                shift(k, 3, out, 0.0);
                let dy = if k == 1 { -1.0 } else { 1.0 } / 9.0;
                shift(k, 1, -out / 3.0, dy);
                shift(k, 2, out / 3.0, dy);
            }
        }
        // Each inner point moves toward the next one, around the center.
        Twist if bend > 0.0 => {
            shift(1, 1, 1.0, 0.0);
            shift(1, 2, 0.0, 1.0);
            shift(2, 2, -1.0, 0.0);
            shift(2, 1, 0.0, -1.0);
        }
        Twist => {
            shift(1, 1, 0.0, -1.0);
            shift(2, 1, -1.0, 0.0);
            shift(2, 2, 0.0, 1.0);
            shift(1, 2, 1.0, 0.0);
        }
    }
    grid
}

/// The control points of `style` at `bend`, with its distortions `(horizontal, vertical)`, all
/// -1 to 1, running down the box when `vertical`; the box is `aspect` times as high as it is
/// wide.
fn control_points(
    style: WarpStyle,
    bend: f64,
    distortion: (f64, f64),
    vertical: bool,
    aspect: f64,
) -> Grid {
    let (mut rows, mut columns) = patch_size(style);
    let mut grid;
    if vertical && style != WarpStyle::Twist {
        let across = bent_grid(style, bend, 1.0 / aspect);
        grid = std::array::from_fn(|j| std::array::from_fn(|i| (across[i][j].1, across[i][j].0)));
        std::mem::swap(&mut rows, &mut columns);
    } else {
        grid = bent_grid(style, bend, aspect);
    }
    if distortion != (0.0, 0.0) {
        grid = distorted(&grid, rows, columns, distortion);
    }
    grid
}

/// `grid` with its distortions, scaled on the `rows` × `columns` points it was raised from: each
/// row about the middle of its ends, from `1 - down` at the top to `1 + down` at the bottom; then
/// each column, from `1 - across` at the left to `1 + across` at the right.
fn distorted(grid: &Grid, rows: usize, columns: usize, (across, down): (f64, f64)) -> Grid {
    let lowered: [Vec<Point>; 4] =
        std::array::from_fn(|i| lower(std::array::from_fn(|j| grid[j][i]), rows));
    let mut points: Vec<Vec<Point>> = (0..rows)
        .map(|j| lower(std::array::from_fn(|i| lowered[i][j]), columns))
        .collect();
    let scale = |by: f64, k: usize, n: usize| by * (1.0 - 2.0 * k as f64 / (n - 1) as f64);
    for (j, row) in points.iter_mut().enumerate() {
        let middle = mix(row[0], row[columns - 1], 0.5);
        for p in row.iter_mut() {
            *p = mix(*p, middle, scale(down, j, rows));
        }
    }
    for i in 0..columns {
        let middle = mix(points[0][i], points[rows - 1][i], 0.5);
        for row in &mut points {
            row[i] = mix(row[i], middle, scale(across, i, columns));
        }
    }
    let raised: Vec<[Point; 4]> = points.iter().map(|row| raise(row)).collect();
    let down_columns: [[Point; 4]; 4] =
        std::array::from_fn(|i| raise(&raised.iter().map(|row| row[i]).collect::<Vec<_>>()));
    std::array::from_fn(|j| std::array::from_fn(|i| down_columns[i][j]))
}

/// The `n` points (2, 3 or 4) the cubic curve `line` was raised from.
fn lower(line: [Point; 4], n: usize) -> Vec<Point> {
    match n {
        2 => vec![line[0], line[3]],
        3 => vec![line[0], mix(line[0], line[1], 1.5), line[3]],
        _ => line.to_vec(),
    }
}

/// The four points of the cubic curve that is the same as the Bézier curve through `line`, 2, 3 or
/// 4 points.
fn raise(line: &[Point]) -> [Point; 4] {
    match *line {
        [a, b] => [a, mix(a, b, 1.0 / 3.0), mix(a, b, 2.0 / 3.0), b],
        [a, m, b] => [a, mix(a, m, 2.0 / 3.0), mix(m, b, 1.0 / 3.0), b],
        [a, m, n, b] => [a, m, n, b],
        _ => [(0.0, 0.0); 4],
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::WarpStyle::*;
    use super::*;

    const ALL: [WarpStyle; 15] = [
        Arc, ArcLower, ArcUpper, Arch, Bulge, ShellLower, ShellUpper, Flag, Wave, Fish, Rise,
        Fisheye, Inflate, Squeeze, Twist,
    ];

    fn close(a: Point, b: Point) -> bool {
        (a.0 - b.0).abs() < 1e-5 && (a.1 - b.1).abs() < 1e-5
    }

    /// `style` at `bend` percent over a box 200 by 50, its top left corner at (0, -40).
    fn patch(style: WarpStyle, bend: f32) -> Patch {
        Patch::new(&Warp::new(style, bend), [0.0, -40.0, 200.0, 10.0]).unwrap()
    }

    #[test]
    fn every_style_leaves_the_box_as_it_is_at_rest() {
        let still = rest();
        for style in ALL {
            assert!(Warp::new(style, 0.0).is_flat() && !Warp::new(style, 1.0).is_flat());
            let grid = control_points(style, 0.0, (0.0, 0.0), false, 0.25);
            let mut pairs = grid.iter().flatten().zip(still.iter().flatten());
            assert!(pairs.all(|(a, b)| close(*a, *b)), "{style:?}");
        }
        assert!(Patch::new(&Warp::new(Arc, 50.0), [0.0, 0.0, 0.0, 10.0]).is_none());
    }

    #[test]
    fn a_small_bend_moves_every_point_a_little() {
        for style in ALL {
            for bend in [-0.5, 0.5] {
                let p = patch(style, bend).bend((20.0, 0.0));
                assert!((p.0 - 20.0).hypot(p.1) < 2.0, "{style:?} {bend} {p:?}");
            }
        }
    }

    #[test]
    fn arc_keeps_the_ends_of_its_inner_edge_and_raises_its_middle() {
        let w = patch(Arc, 50.0);
        assert!(close(w.bend((0.0, 10.0)), (0.0, 10.0)));
        assert!(close(w.bend((200.0, 10.0)), (200.0, 10.0)));
        // A quarter turn over a chord of 200: the middle rises by 100 (√2 - 1).
        let middle = w.bend((100.0, 10.0));
        assert!((middle.1 - (10.0 - 41.42)).abs() < 0.1, "{middle:?}");
        // The other way, the top edge is the inner one.
        let w = patch(Arc, -50.0);
        assert!(close(w.bend((0.0, -40.0)), (0.0, -40.0)));
        assert!(w.bend((100.0, -40.0)).1 > 0.0);
    }

    #[test]
    fn a_negative_twist_turns_the_other_way() {
        let (right, left) = (patch(Twist, 50.0), patch(Twist, -50.0));
        // Above the center, it moves right one way and left the other.
        let above = (100.0, -27.5);
        assert!(right.bend(above).0 > 101.0 && left.bend(above).0 < 99.0);
    }

    #[test]
    fn a_vertical_warp_swaps_the_axes() {
        for style in ALL {
            let across = control_points(style, 0.5, (0.0, 0.0), false, 1.0);
            let down = control_points(style, 0.5, (0.0, 0.0), true, 1.0);
            for j in 0..4 {
                for i in 0..4 {
                    let p = match style {
                        Twist => across[j][i],
                        _ => (across[i][j].1, across[i][j].0),
                    };
                    assert!(close(down[j][i], p), "{style:?}");
                }
            }
        }
    }

    #[test]
    fn distortions_scale_the_points_of_each_styles_own_patch() {
        // A box 400 by 100, a bend and a distortion of 50 %.
        let at = |style, distortion| control_points(style, 0.5, distortion, false, 0.25);
        let g = at(ShellUpper, (0.0, 0.5));
        assert!(close(g[1][0], (-0.014876, 0.528595)), "{:?}", g[1][0]);
        assert!(close(g[1][1], (0.361111, 0.365877)), "{:?}", g[1][1]);
        let g = at(Twist, (0.0, 0.5));
        assert!(close(g[1][1], (0.777778, 0.333333)), "{:?}", g[1][1]);
        let g = at(Inflate, (0.5, 0.0));
        assert!(close(g[1][0], (-0.083333, 0.416667)), "{:?}", g[1][0]);
        assert!(close(g[1][1], (0.305556, 0.305556)), "{:?}", g[1][1]);
    }

    #[test]
    fn percentages_past_100_are_refused() {
        assert!(Warp::new(Flag, 100.0).check().is_ok());
        assert!(Warp::new(Flag, -100.5).check().is_err());
        assert!(Warp::new(Flag, f32::NAN).check().is_err());
        let distorted = Warp {
            vertical_distortion: 101.0,
            ..Warp::new(Flag, 10.0)
        };
        assert!(distorted.check().is_err());
    }
}
