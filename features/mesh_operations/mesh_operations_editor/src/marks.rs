//! What edges and faces keep for the other tools.

use crate::faces::angle;
use editor_api::FieldLook;
use editor_api::egui::{Key, Modifiers};
use modeling_editor_types::{OperationEntry, OperationLook, menus};

/// How to show the operations that mark edges and faces.
pub fn looks() -> Vec<OperationLook> {
    let edge = |label| OperationEntry::new(label, &menus::EDGE);
    let mark = |label| OperationEntry::new(label, &menus::MARKS);
    let face = |label| OperationEntry::new(label, &menus::FACE);
    let amount = || FieldLook::new("amount", "Strength").limits(0.0, 1.0);
    let vertex_crease = OperationEntry::new("Crease the vertices", &menus::VERTEX_MORE);
    let crease = mark("Crease").shortcut(Modifiers::SHIFT, Key::E);
    let times = FieldLook::new("times", "Factor").at_least(0.0);
    let thickness = OperationEntry::new("Change the thickness of the skin", &menus::VERTEX_MORE);
    let thickness = thickness.shortcut(Modifiers::COMMAND, Key::A);
    vec![
        OperationLook::new("mesh.change_thickness")
            .field(times.decimals(3))
            .entry(thickness.follows_mouse()),
        OperationLook::new("mesh.crease")
            .field(amount().decimals(2))
            .entry(crease.follows_mouse()),
        OperationLook::new("mesh.crease_vertices")
            .field(amount().decimals(2))
            .entry(vertex_crease.follows_mouse()),
        OperationLook::new("mesh.bevel_weight")
            .field(amount().decimals(2))
            .entry(mark("Bevel weight").follows_mouse()),
        OperationLook::new("mesh.mark_seam")
            .field(FieldLook::new("is_seam", "Seam"))
            .entry(edge("Mark as seam"))
            .entry(mark("Remove the seam").with("is_seam", false)),
        OperationLook::new("mesh.mark_sharp")
            .field(FieldLook::new("is_sharp", "Sharp edge"))
            .entry(edge("Mark as sharp"))
            .entry(mark("Remove the sharp mark").with("is_sharp", false)),
        OperationLook::new("mesh.sharp_by_angle")
            .field(angle("angle", "Largest angle"))
            .field(FieldLook::new("keeps_marks", "Keep the marks"))
            .entry(mark("Sharp edges by angle")),
        OperationLook::new("mesh.shade")
            .field(FieldLook::new("is_smooth", "Smooth shading"))
            .entry(face("Smooth shading"))
            .entry(face("Flat shading").with("is_smooth", false)),
    ]
}
