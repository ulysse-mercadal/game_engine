//! What edges and faces keep for the other tools.

use editor_api::FieldLook;
use editor_api::egui::{Key, Modifiers};
use modeling_editor_types::{OperationEntry, OperationLook, menus};

/// How to show the operations that mark edges and faces.
pub fn looks() -> Vec<OperationLook> {
    let edge = |label| OperationEntry::new(label, &menus::EDGE);
    let face = |label| OperationEntry::new(label, &menus::FACE);
    let amount = FieldLook::new("amount", "Strength").limits(0.0, 1.0);
    let crease = edge("Crease").shortcut(Modifiers::SHIFT, Key::E);
    vec![
        OperationLook::new("mesh.crease")
            .field(amount.decimals(2))
            .entry(crease.follows_mouse()),
        OperationLook::new("mesh.mark_seam")
            .field(FieldLook::new("is_seam", "Seam"))
            .entry(edge("Mark as seam"))
            .entry(edge("Remove the seam").with("is_seam", false)),
        OperationLook::new("mesh.mark_sharp")
            .field(FieldLook::new("is_sharp", "Sharp edge"))
            .entry(edge("Mark as sharp"))
            .entry(edge("Remove the sharp mark").with("is_sharp", false)),
        OperationLook::new("mesh.shade")
            .field(FieldLook::new("is_smooth", "Smooth shading"))
            .entry(face("Smooth shading"))
            .entry(face("Flat shading").with("is_smooth", false)),
    ]
}
