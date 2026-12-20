//! Layer groups (folders): their settings, the stack of what a document or a group holds, and how
//! a group's opacity fades its layers.
//!
//! In the file, a group is a hidden marker under its layers, then its layers, then its own record
//! on top of them, each marked by an `lsct` block. Groups are written in Pass Through, as Photoshop
//! makes them: their layers blend with what is below the group.

use super::Lock;
use crate::Image;

/// The most groups inside each other: Photoshop opens a file with deeper ones as damaged.
pub(super) const MAX_DEPTH: usize = 10;

/// The name of the hidden marker under a group's layers, as Photoshop writes it.
pub(super) const END_NAME: &str = "</Layer group>";

/// A layer group (a folder in the Layers panel), empty until layers are added to it (see
/// [`Document::add_group`](crate::Document::add_group)). In Photoshop, moving, hiding or fading a
/// group applies to all its layers.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// The name in the Layers panel; without one, "Group" and its number in the order the groups
    /// are added, from 1.
    pub name: Option<String>,
    /// From 0, transparent, to 1: how much the group's layers, taken together, show over what is
    /// below the group.
    pub opacity: f32,
    /// Whether the group is shown; when hidden, none of its layers are in the merged image.
    pub visible: bool,
    /// Whether the group is expanded in the Layers panel, showing its layers.
    pub open: bool,
    /// The lock buttons that are on in the Layers panel, which has only two for a group:
    /// [`Lock::artboards`] and [`Lock::all`].
    pub lock: Lock,
    /// The group it is in; `None` outside of any.
    pub group: Option<GroupId>,
}

impl Group {
    /// A visible, fully opaque, unlocked group, open in the Layers panel, outside of any other.
    pub fn new(name: impl Into<String>) -> Group {
        Group {
            name: Some(name.into()),
            ..Group::default()
        }
    }
}

impl Default for Group {
    /// As [`Group::new`] makes one, named by its number.
    fn default() -> Group {
        Group {
            name: None,
            opacity: 1.0,
            visible: true,
            open: true,
            lock: Lock::default(),
            group: None,
        }
    }
}

/// A group of a document, as [`Document::add_group`](crate::Document::add_group) gives it: what a
/// layer or another group names to be in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GroupId {
    /// The document's number (see [`Document`](crate::Document)), so that a group of another one
    /// is refused.
    pub(super) document: u64,
    pub(super) index: usize,
}

/// A group as written: its settings, what it holds, and how many groups it is in.
#[derive(Clone, Debug)]
pub(super) struct GroupEntry {
    pub(super) name: String,
    pub(super) opacity: f32,
    pub(super) visible: bool,
    pub(super) open: bool,
    pub(super) lock: Lock,
    /// The index of the group it is in.
    pub(super) parent: Option<usize>,
    pub(super) depth: usize,
    pub(super) stack: Vec<Node>,
}

/// A layer or a group in a stack, by its index in the document's.
#[derive(Clone, Copy, Debug)]
pub(super) enum Node {
    Layer(usize),
    Group(usize),
}

/// Fades what a group drew over `below`, which `drawn` holds with it, to `opacity`: each pixel goes
/// that far from what it was to what it is, so that layers of the group that overlap don't show
/// through each other.
pub(super) fn fade(below: &Image, drawn: &mut Image, opacity: f32) {
    let pairs = below.pixels.chunks_exact(4);
    for (b, d) in pairs.zip(drawn.pixels.chunks_exact_mut(4)) {
        if b == d {
            continue;
        }
        let part = |p: &[u8], share: f32| f32::from(p[3]) / 255.0 * share;
        let (under, over) = (part(b, 1.0 - opacity), part(d, opacity));
        let alpha = under + over;
        if alpha <= 0.0 {
            d.fill(0);
            continue;
        }
        for c in 0..3 {
            let mixed = (f32::from(b[c]) * under + f32::from(d[c]) * over) / alpha;
            d[c] = mixed.round() as u8;
        }
        d[3] = (alpha * 255.0).round() as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_group_fades_from_what_is_below_it() {
        let image = |pixels: &[u8]| Image {
            width: 3,
            height: 1,
            pixels: pixels.to_vec(),
            ..Image::default()
        };
        // Red over blue, red over nothing, and a pixel the group doesn't draw on.
        let below = image(&[0, 0, 255, 255, 0, 0, 0, 0, 9, 8, 7, 6]);
        let mut drawn = image(&[255, 0, 0, 255, 255, 0, 0, 255, 9, 8, 7, 6]);
        fade(&below, &mut drawn, 0.5);
        assert_eq!(drawn.pixels, [128, 0, 128, 255, 255, 0, 0, 128, 9, 8, 7, 6]);
    }
}
