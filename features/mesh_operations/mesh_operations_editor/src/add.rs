//! Shapes to start from.

use editor_api::FieldLook;
use modeling_editor_types::{OperationEntry, OperationLook, menus};

pub fn looks() -> Vec<OperationLook> {
    vec![
        shape("mesh.add_plane", "Plane").field(size()),
        shape("mesh.add_cube", "Cube").field(size()),
        shape("mesh.add_circle", "Circle")
            .field(radius("radius", "Radius"))
            .field(sides("vertices", "Vertices"))
            .field(FieldLook::new("is_filled", "Filled")),
        shape("mesh.add_sphere", "Sphere")
            .field(radius("radius", "Radius"))
            .field(sides("segments", "Segments"))
            .field(FieldLook::new("rings", "Rings").limits(2.0, 1000.0)),
        shape("mesh.add_round_cube", "Round cube")
            .field(radius("radius", "Radius"))
            .field(FieldLook::new("segments", "Segments").limits(1.0, 200.0)),
        shape("mesh.add_cylinder", "Cylinder")
            .field(radius("radius", "Radius"))
            .field(height())
            .field(sides("vertices", "Vertices")),
        shape("mesh.add_cone", "Cone")
            .field(radius("radius", "Radius"))
            .field(radius("top_radius", "Radius at the top"))
            .field(height())
            .field(sides("vertices", "Vertices")),
        shape("mesh.add_torus", "Torus")
            .field(radius("radius", "Radius"))
            .field(radius("thickness", "Thickness"))
            .field(sides("segments", "Segments"))
            .field(sides("sides", "Sides")),
        shape("mesh.add_grid", "Grid")
            .field(size())
            .field(FieldLook::new("columns", "Columns").limits(1.0, 1000.0))
            .field(FieldLook::new("rows", "Rows").limits(1.0, 1000.0)),
    ]
}

fn shape(operation: &'static str, label: &'static str) -> OperationLook {
    OperationLook::new(operation).entry(OperationEntry::new(label, &menus::ADD))
}

fn size() -> FieldLook {
    let size = FieldLook::new("size", "Size").unit("m");
    size.at_least(0.0).decimals(3)
}

fn height() -> FieldLook {
    FieldLook::new("height", "Height").unit("m").decimals(3)
}

fn radius(name: &'static str, label: &'static str) -> FieldLook {
    let radius = FieldLook::new(name, label).unit("m");
    radius.at_least(0.0).decimals(3)
}

fn sides(name: &'static str, label: &'static str) -> FieldLook {
    FieldLook::new(name, label).limits(3.0, 1000.0)
}
