//! Where the operations are in the menus.

use modeling_editor_types::{OperationEntry, OperationLook, OperationMenu, menus};

/// The place of an operation, by its label.
struct Place {
    label: &'static str,
    /// See [`OperationMenu::order`].
    order: i32,
}

/// A place in a menu.
///
/// # Arguments
///
/// * `label` - The operation.
/// * `order` - Where it is.
const fn at(label: &'static str, order: i32) -> Place {
    Place { label, order }
}

/// The lines of each menu. The other operations stay where they put themselves.
const PLACES: &[(&OperationMenu, &[Place])] = &[
    (
        &menus::SELECT,
        &[
            at("Everything", 10),
            at("Nothing", 11),
            at("Invert", 12),
            at("More", 20),
            at("Less", 21),
            at("Linked", 22),
            at("Flat faces around", 23),
            at("Shortest path", 24),
            at("Next", 25),
            at("Previous", 26),
        ],
    ),
    (
        &menus::SELECT_LOOPS,
        &[
            at("Edge loops", 10),
            at("Edge rings", 11),
            at("Inside of the loop", 12),
            at("Edge of the selection", 13),
        ],
    ),
    (
        &menus::TRANSFORM,
        &[
            at("Move", 10),
            at("Rotate", 11),
            at("Resize", 12),
            at("Push along the normals", 20),
            at("Push or pull", 21),
            at("To a sphere", 22),
            at("Shear", 23),
            at("Bend around the cursor", 24),
        ],
    ),
    (
        &menus::EXTRUDE,
        &[
            at("Extrude", 10),
            at("Extrude along the normals", 20),
            at("Extrude each face", 21),
            at("Extrude and keep the original faces", 22),
            at("Extrude without extra edges", 23),
            at("Extrude the edges only", 24),
            at("Extrude the vertices only", 25),
            at("Extrude to the cursor", 30),
            at("Repeat the extrusion", 31),
        ],
    ),
    (
        &menus::MESH,
        &[
            at("Duplicate", 20),
            at("Split", 31),
            at("Cut at the cursor", 40),
            at("Cut along the outline of the other objects", 41),
            at("Convex hull", 42),
            at("Same detail everywhere", 43),
        ],
    ),
    (&menus::DATA, &[at("Set an attribute", 10)]),
    (
        &menus::SHOW,
        &[
            at("Hide the selection", 10),
            at("Hide the rest", 11),
            at("Show what is hidden", 12),
        ],
    ),
    (
        &menus::VERTEX,
        &[
            at("Bevel vertices", 10),
            at("New edge or face", 20),
            at("Connect by a path", 21),
            at("Connect two by two", 22),
            at("Rip", 30),
            at("Rip and fill", 31),
            at("Rip and extend", 32),
            at("Slide the vertices", 40),
            at("Randomize", 41),
            at("Smooth the vertices", 42),
            at("Smooth without shrinking", 43),
            at("Crease the vertices", 50),
            at("Change the thickness of the skin", 53),
        ],
    ),
    (
        &menus::EDGE,
        &[
            at("Bevel edges", 10),
            at("Bridge", 11),
            at("Make a screw", 12),
            at("Subdivide", 20),
            at("Subdivide the ring", 21),
            at("Undo a subdivision", 22),
            at("Turn the edge to the right", 23),
            at("Turn the edge to the left", 24),
            at("Slide the edges", 30),
            at("Loop cut", 31),
            at("Cut on both sides", 32),
        ],
    ),
    (
        &menus::MARKS,
        &[
            at("Mark as seam", 10),
            at("Remove the seam", 11),
            at("Mark as sharp", 20),
            at("Remove the sharp mark", 21),
            at("Sharp edges by angle", 22),
            at("Crease", 30),
            at("Bevel weight", 31),
        ],
    ),
    (
        &menus::LOOPS,
        &[
            at("Space the loops evenly", 12),
            at("Relax the loops", 13),
            at("Curve between two loops", 14),
        ],
    ),
    (
        &menus::FACE,
        &[
            at("Inset", 10),
            at("Cut from the center", 11),
            at("Give a thickness", 12),
            at("Wireframe", 13),
            at("Convert to triangles", 20),
            at("Triangles to quads", 21),
            at("Change the diagonal", 22),
            at("Make the triangles even", 23),
            at("Fill with a grid", 30),
            at("Cut where faces cross", 40),
            at("Boolean operation", 41),
            at("Split by the edges", 42),
            at("Smooth shading", 50),
            at("Flat shading", 51),
        ],
    ),
    (
        &menus::UV,
        &[at("Turn the UVs", 40), at("Reverse the UVs", 41)],
    ),
];

/// Gives their places to the lines of an operation.
///
/// # Arguments
///
/// * `look` - The operation.
pub fn put_in_menus(mut look: OperationLook) -> OperationLook {
    look.entries.iter_mut().for_each(place);
    look
}

/// Gives its place to a line.
///
/// # Arguments
///
/// * `entry` - The line.
fn place(entry: &mut OperationEntry) {
    let is_known = |menu: &OperationMenu| PLACES.iter().any(|(known, _)| known.id == menu.id);
    if entry.click.is_some() || entry.menu.is_some_and(|menu| !is_known(menu)) {
        return;
    }
    let places = PLACES.iter();
    let mut places = places.flat_map(|(menu, places)| places.iter().map(move |it| (*menu, it)));
    if let Some((menu, place)) = places.find(|(_, place)| place.label == entry.label) {
        entry.menu = Some(menu);
        entry.order = place.order;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_place_has_its_operation() {
        let entries = crate::looks().map(put_in_menus);
        let entries: Vec<_> = entries.flat_map(|look| look.entries).collect();
        let places = PLACES.iter();
        let places = places.flat_map(|(menu, places)| places.iter().map(move |it| (menu.id, it)));
        let is_there = |(menu, place): &(&str, &Place)| {
            let mut same = entries.iter().filter(|entry| entry.label == place.label);
            same.any(|entry| entry.menu.is_some_and(|it| it.id == *menu))
        };
        let missing = places.filter(|place| !is_there(place));
        let missing: Vec<_> = missing.map(|(menu, place)| (menu, place.label)).collect();
        assert_eq!(missing, []);
    }
}
