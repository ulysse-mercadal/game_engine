//! What the menu and the keys of the panel do at once.

use crate::shape::Shape;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh};
use editor_api::egui::{Key, Modifiers};
use glam::Vec2;

/// A change that needs no settings.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Change {
    /// Selects every point.
    #[default]
    SelectAll,
    /// Selects nothing.
    SelectNothing,
    /// Selects what is not selected.
    Invert,
    /// Selects everything that is joined to the selected points.
    SelectLinked,
    /// Leaves them in place when the mesh is unfolded.
    Pin,
    /// Lets them go when the mesh is unfolded.
    Unpin,
    /// Puts them all at their middle.
    Weld,
    /// Joins the sides that are cut on the image and together on the surface.
    Stitch,
    /// Puts them all on a vertical line.
    AlignColumns,
    /// Puts them all on a horizontal line.
    AlignRows,
    /// Swaps left and right.
    FlipAcross,
    /// Swaps top and bottom.
    FlipDown,
}

/// How the user reaches a change.
pub struct ChangeLook {
    pub change: Change,
    pub label: &'static str,
    pub key: Option<(Modifiers, Key)>,
}

/// A change that is only in a menu.
///
/// # Arguments
///
/// * `change` - What it does.
/// * `label` - Its name in the menu, in English.
const fn look(change: Change, label: &'static str) -> ChangeLook {
    ChangeLook {
        change,
        label,
        key: None,
    }
}

/// A change that has a shortcut too.
///
/// # Arguments
///
/// * `change` - What it does.
/// * `label` - Its name in the menu, in English.
/// * `modifiers` - The keys to hold.
/// * `key` - The key to press.
const fn with_key(
    change: Change,
    label: &'static str,
    modifiers: Modifiers,
    key: Key,
) -> ChangeLook {
    ChangeLook {
        change,
        label,
        key: Some((modifiers, key)),
    }
}

pub const SELECT: &[ChangeLook] = &[
    with_key(Change::SelectAll, "Everything", Modifiers::NONE, Key::A),
    with_key(Change::SelectNothing, "Nothing", Modifiers::ALT, Key::A),
    with_key(Change::Invert, "Invert", Modifiers::COMMAND, Key::I),
    look(Change::SelectLinked, "Whole islands"),
];

pub const EDIT: &[ChangeLook] = &[
    with_key(Change::Stitch, "Stitch", Modifiers::NONE, Key::V),
    with_key(Change::Weld, "Join the points", Modifiers::NONE, Key::M),
    with_key(Change::Pin, "Pin", Modifiers::NONE, Key::P),
    with_key(Change::Unpin, "Unpin", Modifiers::ALT, Key::P),
    look(Change::AlignColumns, "Align in a column"),
    look(Change::AlignRows, "Align in a row"),
    look(Change::FlipAcross, "Flip left and right"),
    look(Change::FlipDown, "Flip up and down"),
];

impl Change {
    /// The new mesh, or `None` if there is nothing to change.
    ///
    /// # Arguments
    ///
    /// * `shape` - What the panel shows of the mesh.
    pub fn apply(self, shape: &Shape) -> Option<EditMesh> {
        let count = shape.points.places.len();
        let selected = &shape.selected;
        let marks = |is_on: &dyn Fn(usize) -> bool| (0..count).map(is_on).collect::<Vec<_>>();
        let new = match self {
            Self::SelectAll => shape.with_selected(&vec![true; count])?,
            Self::SelectNothing => shape.with_selected(&vec![false; count])?,
            Self::Invert => shape.with_selected(&marks(&|point| !selected[point]))?,
            Self::SelectLinked => {
                let linked = shape.points.linked(&shape.mesh, &shape.topology, selected);
                shape.with_selected(&linked)?
            }
            Self::Pin => {
                shape.with_pinned(&marks(&|point| shape.pinned[point] || selected[point]))?
            }
            Self::Unpin => {
                shape.with_pinned(&marks(&|point| shape.pinned[point] && !selected[point]))?
            }
            Self::Stitch => {
                let uvs = shape
                    .points
                    .stitch(&shape.mesh, &shape.topology, selected)?;
                let mut mesh = EditMesh::clone(&shape.mesh);
                let all = mesh.values_mut::<Vec2>(Domain::Corner, &shape.map);
                for corner in shape.points.corners.iter().flatten() {
                    all[*corner as usize] = uvs[*corner as usize];
                }
                mesh
            }
            Self::Weld => shape.moved(|_, middle| middle)?,
            Self::AlignColumns => shape.moved(|place, middle| Vec2::new(middle.x, place.y))?,
            Self::AlignRows => shape.moved(|place, middle| Vec2::new(place.x, middle.y))?,
            Self::FlipAcross => {
                shape.moved(|place, middle| Vec2::new(2.0 * middle.x - place.x, place.y))?
            }
            Self::FlipDown => {
                shape.moved(|place, middle| Vec2::new(place.x, 2.0 * middle.y - place.y))?
            }
        };
        Some(new).filter(|new| *new != *shape.mesh)
    }
}

impl Shape {
    /// `place` gives the new place of each selected point, from its own and from the middle of
    /// all of them.
    ///
    /// # Arguments
    ///
    /// * `place` - Gives the new place of a selected point, from its own and from the middle of
    ///   all of them.
    fn moved(&self, place: impl Fn(Vec2, Vec2) -> Vec2) -> Option<EditMesh> {
        let [low, high] = self.selected_box()?;
        let middle = (low + high) / 2.0;
        let places = self.points.places.iter().zip(&self.selected);
        let places = places.map(|(old, is_selected)| match is_selected {
            true => place(*old, middle),
            false => *old,
        });
        Some(self.with_places(&places.collect::<Vec<_>>()))
    }
}
