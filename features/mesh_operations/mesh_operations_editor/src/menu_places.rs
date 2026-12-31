//! Where the operations are in the menus.

use Domain::{Edge, Face, Vertex};
use edit_mesh_types::Domain;
use modeling_editor_types::{OperationEntry, OperationLook, OperationMenu, RightClick, menus};

/// The place of an operation, by its label.
struct Place {
    label: &'static str,
    /// See [`OperationMenu::order`].
    order: i32,
    right_click: Option<RightClick>,
}

/// A place in a menu only.
///
/// # Arguments
///
/// * `label` - The operation.
/// * `order` - Where it is.
const fn at(label: &'static str, order: i32) -> Place {
    Place {
        label,
        order,
        right_click: None,
    }
}

impl Place {
    /// Also puts the operation in the menu of the right button of the mouse.
    ///
    /// # Arguments
    ///
    /// * `order` - Where it is there.
    /// * `selects` - The elements that the user must select to see it. Empty for all of them.
    const fn and_right_click(mut self, order: i32, selects: &'static [Domain]) -> Self {
        self.right_click = Some(RightClick::new(order).only_for(selects));
        self
    }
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
            at("Push along the normals", 20).and_right_click(45, &[Vertex]),
            at("Push or pull", 21).and_right_click(44, &[Vertex]),
            at("To a sphere", 22),
            at("Shear", 23).and_right_click(46, &[Vertex]),
            at("Bend around the cursor", 24),
        ],
    ),
    (
        &menus::EXTRUDE,
        &[
            at("Extrude", 10).and_right_click(20, &[]),
            at("Extrude along the normals", 20).and_right_click(21, &[Face]),
            at("Extrude each face", 21).and_right_click(22, &[Face]),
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
            at("Split", 31).and_right_click(83, &[]),
            at("Cut at the cursor", 40).and_right_click(34, &[Edge]),
            at("Cut along the outline of the other objects", 41),
            at("Convex hull", 42),
            at("Same detail everywhere", 43),
        ],
    ),
    (&menus::DATA, &[at("Set an attribute", 10)]),
    (
        &menus::SHOW,
        &[
            at("Hide", 10),
            at("Hide the others", 11),
            at("Show what is hidden", 12),
        ],
    ),
    (
        &menus::VERTEX,
        &[
            at("Bevel vertices", 10).and_right_click(24, &[Vertex]),
            at("New edge or face", 20).and_right_click(30, &[Vertex, Edge]),
            at("Connect by a path", 21).and_right_click(31, &[Vertex]),
            at("Connect two by two", 22),
            at("Rip", 30).and_right_click(81, &[Vertex]),
            at("Rip and fill", 31),
            at("Rip and extend", 32),
            at("Slide the vertices", 40).and_right_click(40, &[Vertex]),
            at("Randomize", 41).and_right_click(41, &[Vertex]),
            at("Smooth the vertices", 42).and_right_click(42, &[Vertex]),
            at("Smooth without shrinking", 43).and_right_click(43, &[Vertex]),
            at("Crease the vertices", 50).and_right_click(50, &[Vertex]),
            at("Change the thickness of the skin", 53),
        ],
    ),
    (
        &menus::EDGE,
        &[
            at("Bevel edges", 10).and_right_click(24, &[Edge]),
            at("Bridge", 11).and_right_click(26, &[Edge, Face]),
            at("Make a screw", 12),
            at("Subdivide", 20).and_right_click(10, &[]),
            at("Subdivide the ring", 21),
            at("Undo a subdivision", 22).and_right_click(82, &[Edge, Face]),
            at("Turn the edge to the right", 23).and_right_click(40, &[Edge]),
            at("Turn the edge to the left", 24),
            at("Slide the edges", 30).and_right_click(41, &[Edge]),
            at("Loop cut", 31).and_right_click(32, &[Edge]),
            at("Cut on both sides", 32).and_right_click(33, &[Edge]),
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
            at("Inset", 10).and_right_click(23, &[Face]),
            at("Cut from the center", 11).and_right_click(25, &[Face]),
            at("Give a thickness", 12).and_right_click(27, &[Face]),
            at("Wireframe", 13),
            at("Triangulate", 20).and_right_click(35, &[Face]),
            at("Triangles to quads", 21).and_right_click(36, &[Face]),
            at("Change the diagonal", 22),
            at("Make the triangles even", 23),
            at("Fill with a grid", 30),
            at("Cut where faces cross", 40),
            at("Boolean operation", 41),
            at("Split by the edges", 42).and_right_click(42, &[Edge]),
            at("Smooth shading", 50).and_right_click(60, &[Face]),
            at("Flat shading", 51).and_right_click(61, &[Face]),
        ],
    ),
    (
        &menus::UV,
        &[at("Turn the UVs", 40), at("Reverse the UVs", 41)],
    ),
];

/// Operations that end what the menu of the right button can do to each kind of elements.
const DISSOLVE: [(&str, Domain); 3] = [
    ("Dissolve the vertices", Vertex),
    ("Dissolve the edges", Edge),
    ("Dissolve the faces", Face),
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
    const DISSOLVE_ORDER: i32 = 90;
    let is_dissolve = |(label, selects): &(&str, Domain)| {
        *label == entry.label && entry.selects == Some(*selects)
    };
    if DISSOLVE.iter().any(is_dissolve) {
        entry.right_click = Some(RightClick::new(DISSOLVE_ORDER));
    }
    let is_known = |menu: &OperationMenu| PLACES.iter().any(|(known, _)| known.id == menu.id);
    if entry.click.is_some() || entry.menu.is_some_and(|menu| !is_known(menu)) {
        return;
    }
    let places = PLACES.iter();
    let mut places = places.flat_map(|(menu, places)| places.iter().map(move |it| (*menu, it)));
    if let Some((menu, place)) = places.find(|(_, place)| place.label == entry.label) {
        entry.menu = Some(menu);
        entry.order = place.order;
        entry.right_click = place.right_click;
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
