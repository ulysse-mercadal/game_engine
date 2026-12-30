//! What opens the surface, or cuts it by a line or by another surface.

use crate::change::length;
use crate::lessons;
use edit_mesh_types::Domain;
use editor_api::FieldLook;
use editor_api::egui::{Key, Modifiers};
use editor_api::ui_kit::Icon;
use modeling_editor_types::{
    Carried, MeshToolLook, MotionHandle, OperationEntry, OperationLook, families, menus, sections,
};

/// How to show the operations that open or cut a surface.
pub fn looks() -> Vec<OperationLook> {
    let path = vertex("Connect by a path").key(Key::J);
    let intersect = OperationEntry::new("Cut where faces cross", &menus::FACE_MORE);
    let extend = MeshToolLook::new(
        "mesh_operations.rip_extend",
        "Extend",
        Icon::Extend,
        &sections::CUT,
        60,
    )
    .in_family(&families::RIP)
    .taught_by(lessons::RIP_EXTEND);
    vec![
        OperationLook::new("mesh.connect_path").entry(path),
        rip(),
        OperationLook::new("mesh.rip_extend")
            .field(length("offset", "Distance"))
            .entry(
                OperationEntry::new("Rip and extend", &menus::VERTEX_MORE)
                    .shortcut(Modifiers::ALT, Key::D)
                    .held_as(extend)
                    .handle(MotionHandle::Move)
                    .by_mouse(&["offset"])
                    .carries(Carried::Selection),
            ),
        OperationLook::new("mesh.intersect").entry(intersect.only_for(Domain::Face)),
        combine(),
    ]
}

/// An entry of the menu of the vertices.
///
/// # Arguments
///
/// * `label` - What the user reads.
fn vertex(label: &'static str) -> OperationEntry {
    OperationEntry::new(label, &menus::VERTEX)
}

fn rip() -> OperationLook {
    let tool = MeshToolLook::new("mesh_operations.rip", "Rip", Icon::Rip, &sections::CUT, 50)
        .in_family(&families::RIP)
        .taught_by(lessons::RIP);
    let fill =
        OperationEntry::new("Rip and fill", &menus::VERTEX_MORE).shortcut(Modifiers::ALT, Key::V);
    OperationLook::new("mesh.rip")
        .field(length("offset", "Distance"))
        .field(FieldLook::new("fills", "Fill the hole"))
        .entry(
            OperationEntry::new("Rip", &menus::VERTEX_MORE)
                .key(Key::V)
                .held_as(tool)
                .handle(MotionHandle::Move)
                .by_mouse(&["offset"])
                .carries(Carried::Selection),
        )
        .entry(fill.with("fills", true).carries(Carried::Selection))
}

fn combine() -> OperationLook {
    let entry = OperationEntry::new("Boolean operation", &menus::FACE_MORE);
    let variants = &[
        ("Difference", "Difference"),
        ("Union", "Union"),
        ("Intersection", "Intersection"),
    ];
    OperationLook::new("mesh.boolean")
        .field(FieldLook::new("operation", "Operation").variants(variants))
        .field(FieldLook::new("swaps", "Swap both"))
        .entry(entry.only_for(Domain::Face))
}
