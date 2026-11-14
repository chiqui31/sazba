//! Units: the unit type is measured in, and its conversion to the pixels a PSD stores.

use crate::{Error, Result};

/// The points in an inch.
const POINTS_PER_INCH: f32 = 72.0;

/// The unit of a document's type sizes, leadings, baseline shifts, indents and paragraph spacing
/// (Photoshop's Type unit). A PSD stores pixels: points are converted with the document's
/// resolution, `pixels = points × ppi / 72`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Unit {
    /// The document's pixels.
    #[default]
    Pixels,
    /// Points, 72 to the inch.
    Points,
}

/// A unit at a resolution: how lengths given in a document's type unit become points, which
/// Photoshop's ranges are in, and pixels, which the file stores.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Units {
    /// The unit lengths are given in.
    pub(crate) unit: Unit,
    /// The resolution, in pixels per inch.
    pub(crate) ppi: f32,
}

impl Units {
    /// Length `v`, in this unit, in pixels.
    pub(crate) fn to_pixels(self, v: f32) -> f32 {
        match self.unit {
            Unit::Pixels => v,
            Unit::Points => v * self.ppi / POINTS_PER_INCH,
        }
    }

    /// Length `v`, in this unit, in points.
    fn to_points(self, v: f32) -> f32 {
        match self.unit {
            Unit::Pixels => v * POINTS_PER_INCH / self.ppi,
            Unit::Points => v,
        }
    }

    /// Length `pt`, in points, in this unit.
    fn in_unit(self, pt: f32) -> f32 {
        match self.unit {
            Unit::Pixels => pt * self.ppi / POINTS_PER_INCH,
            Unit::Points => pt,
        }
    }

    /// Checks that the length `v`, in this unit, is within `points`, a range of Photoshop's in
    /// points. Fails naming `what` and the range in this unit.
    pub(crate) fn check(
        self,
        what: &str,
        v: f32,
        points: std::ops::RangeInclusive<f32>,
    ) -> Result<()> {
        if points.contains(&self.to_points(v)) {
            return Ok(());
        }
        let shown = |pt: f32| {
            let v = format!("{:.2}", self.in_unit(pt));
            v.trim_end_matches('0').trim_end_matches('.').to_string()
        };
        let (name, at) = match self.unit {
            Unit::Pixels if self.ppi == POINTS_PER_INCH => ("pixels", String::new()),
            Unit::Pixels => ("pixels", format!(" at {} ppi", self.ppi)),
            Unit::Points => ("points", String::new()),
        };
        Err(Error::Invalid(format!(
            "the {what} must be {} to {} {name}{at}, not {v}",
            shown(*points.start()),
            shown(*points.end()),
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_in_points_are_shown_in_the_unit() {
        let at = |unit, ppi| Units { unit, ppi };
        assert!(
            at(Unit::Points, 300.0)
                .check("size", 1296.0, 0.01..=1296.0)
                .is_ok()
        );
        assert!(
            at(Unit::Pixels, 300.0)
                .check("size", 5400.0, 0.01..=1296.0)
                .is_ok()
        );
        let e = at(Unit::Pixels, 300.0).check("size", 6000.0, 0.01..=1296.0);
        let e = e.err().map(|e| e.to_string()).unwrap_or_default();
        assert!(
            e.contains("0.04 to 5400 pixels at 300 ppi, not 6000"),
            "{e}"
        );
        let e = at(Unit::Pixels, 72.0).check("size", 0.0, 0.01..=1296.0);
        let e = e.err().map(|e| e.to_string()).unwrap_or_default();
        assert!(e.contains("0.01 to 1296 pixels, not 0"), "{e}");
    }
}
