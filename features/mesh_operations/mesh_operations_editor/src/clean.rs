//! What repairs a mesh.

use crate::elements::crossed_lines;
use editor_api::{FieldKind, FieldLook};
use modeling_editor_types::{OperationEntry, OperationLook, menus};

/// How to show the operations that repair a mesh.
pub fn looks() -> Vec<OperationLook> {
    vec![
        delete_loose(),
        decimate(),
        degenerate(),
        dissolve_flat(),
        make_planar(),
        split_non_planar(),
        OperationLook::new("mesh.split_concave").entry(entry("Cut the hollow faces")),
        fill_holes(),
    ]
}

/// An entry of the menu.
///
/// # Arguments
///
/// * `label` - What the user reads.
fn entry(label: &'static str) -> OperationEntry {
    OperationEntry::new(label, &menus::CLEAN)
}

/// The largest angle that an operation accepts.
///
/// # Arguments
///
/// * `name` - The name of the setting.
fn angle(name: &'static str) -> FieldLook {
    let angle = FieldLook::new(name, "Largest angle").kind(FieldKind::Angle);
    angle.limits(0.0, 180.0).unit("°").decimals(1)
}

fn delete_loose() -> OperationLook {
    OperationLook::new("mesh.delete_loose")
        .field(FieldLook::new("vertices", "Vertices"))
        .field(FieldLook::new("edges", "Edges"))
        .field(FieldLook::new("faces", "Faces"))
        .entry(entry("Delete what is alone"))
}

fn decimate() -> OperationLook {
    let ratio = FieldLook::new("ratio", "Triangles that stay");
    OperationLook::new("mesh.decimate")
        .field(ratio.limits(0.0, 1.0).decimals(3))
        .entry(entry("Reduce the number of faces"))
}

fn degenerate() -> OperationLook {
    let distance = FieldLook::new("distance", "Smaller than").unit("m");
    OperationLook::new("mesh.dissolve_degenerate")
        .field(distance.at_least(0.0).decimals(4))
        .entry(entry("Dissolve what has no size"))
}

/// It removes edges and faces, so it is with what does.
fn dissolve_flat() -> OperationLook {
    OperationLook::new("mesh.dissolve_flat")
        .field(angle("angle"))
        .field(crossed_lines())
        .entry(OperationEntry::new("Limited dissolve", &menus::DISSOLVE))
}

fn make_planar() -> OperationLook {
    let strength = FieldLook::new("factor", "Strength").limits(0.0, 1.0);
    OperationLook::new("mesh.make_planar")
        .field(strength.decimals(2))
        .field(FieldLook::new("repeat", "Iterations").limits(1.0, 1000.0))
        .entry(entry("Make the faces flat"))
}

fn split_non_planar() -> OperationLook {
    OperationLook::new("mesh.split_non_planar")
        .field(angle("angle"))
        .entry(entry("Cut the bent faces"))
}

fn fill_holes() -> OperationLook {
    let sides = FieldLook::new("sides", "Most sides, 0 for any").at_least(0.0);
    OperationLook::new("mesh.fill_holes")
        .field(sides)
        .entry(entry("Fill the holes"))
}
