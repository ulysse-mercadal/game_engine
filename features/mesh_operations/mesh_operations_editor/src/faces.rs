//! What cuts, joins and thickens faces.

use crate::change::length;
use crate::elements::crossed_lines;
use edit_mesh_types::Domain;
use editor_api::egui::{Key, Modifiers};
use editor_api::{FieldKind, FieldLook};
use modeling_editor_types::{OperationEntry, OperationLook, menus};

/// How to show the operations on faces and on the edges between them.
pub fn looks() -> Vec<OperationLook> {
    let connect = OperationEntry::new("Connect two by two", &menus::VERTEX_MORE);
    vec![
        OperationLook::new("mesh.connect_pairs").entry(connect),
        subdivide_ring(),
        unsubdivide(),
        rotate_edge(),
        poke(),
        triangles_to_quads(),
        solidify(),
        wireframe(),
        grid_fill(),
        beautify(),
        build_face(),
        place_vertex(),
        remove_element(),
        OperationLook::new("mesh.split_by_edges")
            .entry(OperationEntry::new("Split by the edges", &menus::FACE_MORE)),
        rotate_uvs(),
        OperationLook::new("mesh.reverse_uvs")
            .entry(OperationEntry::new("Reverse the UVs", &menus::MESH_MORE)),
        OperationLook::new("mesh.change_diagonal").entry(OperationEntry::new(
            "Change the diagonal",
            &menus::FACE_MORE,
        )),
    ]
}

/// An entry of the menu of the faces.
///
/// # Arguments
///
/// * `label` - What the user reads.
fn face(label: &'static str) -> OperationEntry {
    OperationEntry::new(label, &menus::FACE)
}

/// An angle, up to a half turn.
///
/// # Arguments
///
/// * `name` - The name of the setting.
/// * `label` - What the user reads.
pub fn angle(name: &'static str, label: &'static str) -> FieldLook {
    let angle = FieldLook::new(name, label).kind(FieldKind::Angle);
    angle.limits(0.0, 180.0).unit("°").decimals(1)
}

fn subdivide_ring() -> OperationLook {
    let roundness = FieldLook::new("roundness", "Roundness").limits(0.0, 1.0);
    OperationLook::new("mesh.subdivide_ring")
        .field(FieldLook::new("cuts", "Cuts").limits(1.0, 500.0))
        .field(roundness.decimals(2))
        .entry(OperationEntry::new("Subdivide the ring", &menus::EDGE_CUT))
}

fn unsubdivide() -> OperationLook {
    OperationLook::new("mesh.unsubdivide")
        .field(FieldLook::new("levels", "Levels").limits(1.0, 10.0))
        .entry(OperationEntry::new("Undo a subdivision", &menus::EDGE_CUT))
}

fn build_face() -> OperationLook {
    OperationLook::new("mesh.build_face")
        .field(FieldLook::new(
            "joins_triangles",
            "Join triangles two by two",
        ))
        .field(FieldLook::new("point", "Point").decimals(3))
        .field(FieldLook::new("edge", "Edge").closed())
        .field(FieldLook::new("direction", "Direction").closed())
        .entry(OperationEntry::hidden("Build a face"))
}

fn place_vertex() -> OperationLook {
    OperationLook::new("mesh.place_vertex")
        .field(FieldLook::new("point", "Point").decimals(3))
        .field(FieldLook::new("vertex", "Vertex").closed())
        .entry(OperationEntry::hidden("Move a vertex"))
}

fn remove_element() -> OperationLook {
    OperationLook::new("mesh.remove_element")
        .field(FieldLook::new("what", "Element"))
        .field(FieldLook::new("element", "Number").closed())
        .entry(OperationEntry::hidden("Remove an element"))
}

fn rotate_edge() -> OperationLook {
    OperationLook::new("mesh.rotate_edge")
        .field(FieldLook::new("backwards", "The other way"))
        .entry(OperationEntry::new(
            "Turn the edge to the right",
            &menus::EDGE_CUT,
        ))
        .entry(
            OperationEntry::new("Turn the edge to the left", &menus::EDGE_CUT)
                .with("backwards", true),
        )
}

fn poke() -> OperationLook {
    OperationLook::new("mesh.poke")
        .field(FieldLook::new("height", "Height").decimals(3))
        .field(FieldLook::new(
            "is_relative",
            "Follows the size of the face",
        ))
        .entry(OperationEntry::new(
            "Cut from the center",
            &menus::FACE_MORE,
        ))
}

fn triangles_to_quads() -> OperationLook {
    let entry = OperationEntry::new("Triangles to quads", &menus::FACE_MORE)
        .shortcut(Modifiers::ALT, Key::J);
    OperationLook::new("mesh.triangles_to_quads")
        .field(angle("bend", "Largest fold"))
        .field(angle("skew", "Largest corner error"))
        .field(crossed_lines())
        .entry(entry)
}

fn solidify() -> OperationLook {
    OperationLook::new("mesh.solidify")
        .field(length("thickness", "Thickness"))
        .entry(face("Give a thickness").only_for(Domain::Face))
}

fn wireframe() -> OperationLook {
    OperationLook::new("mesh.wireframe")
        .field(length("thickness", "Thickness").at_least(0.0))
        .field(FieldLook::new("replaces", "Replace the faces"))
        .entry(OperationEntry::new("Wireframe", &menus::FACE_MORE).only_for(Domain::Face))
}

fn grid_fill() -> OperationLook {
    OperationLook::new("mesh.grid_fill")
        .field(FieldLook::new("columns", "Columns, 0 for automatic").at_least(0.0))
        .field(FieldLook::new("turn", "Turn the corners"))
        .entry(OperationEntry::new("Fill with a grid", &menus::FACE_MORE))
}

fn beautify() -> OperationLook {
    OperationLook::new("mesh.beautify")
        .field(angle("angle", "Largest angle"))
        .entry(OperationEntry::new(
            "Make the triangles even",
            &menus::FACE_MORE,
        ))
}

fn rotate_uvs() -> OperationLook {
    OperationLook::new("mesh.rotate_uvs")
        .field(FieldLook::new("backwards", "The other way"))
        .entry(OperationEntry::new("Turn the UVs", &menus::MESH_MORE))
}
