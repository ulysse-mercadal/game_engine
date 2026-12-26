//! The operations of the plugin `uv`, in a menu of the workspace of modeling and of the panel.

use editor_api::egui::{Key, KeyboardShortcut, Modifiers};
use editor_api::{FieldKind, FieldLook};
use modeling_editor_types::{OperationEntry, OperationLook, OperationMenu, menus};

pub const MENU: OperationMenu = OperationMenu::new("uv.menu", "UV", 35)
    .opened_with(&[KeyboardShortcut::new(Modifiers::NONE, Key::U)])
    .inside(&menus::MESH_MORE);

/// How the settings of each operation are shown, and its lines in the menu.
pub fn looks() -> Vec<OperationLook> {
    let margin = || {
        FieldLook::new("margin", "Margin")
            .limits(0.0, 0.2)
            .decimals(3)
    };
    let entry = |label| OperationEntry::new(label, &MENU);
    let methods = &[("Conformal", "Keep the angles"), ("Even", "Keep the sizes")];
    let axes = &[("X", "X"), ("Y", "Y"), ("Z", "Z")];
    let angle = FieldLook::new("angle", "Largest angle").kind(FieldKind::Angle);
    vec![
        OperationLook::new("uv.unfold")
            .field(FieldLook::new("method", "Method").variants(methods))
            .field(margin())
            .entry(entry("Unfold"))
            .entry(entry("Unfold with even sizes").with("method", "Even")),
        OperationLook::new("uv.project_smart")
            .field(angle.limits(1.0, 89.0))
            .field(margin())
            .entry(entry("Cut and project")),
        OperationLook::new("uv.project_box")
            .field(FieldLook::new("size", "Size").unit("m").at_least(0.001))
            .entry(entry("Project from a box")),
        OperationLook::new("uv.project_around")
            .field(FieldLook::new("axis", "Axis").variants(axes))
            .field(FieldLook::new("is_round", "Sphere"))
            .entry(entry("Project from a cylinder"))
            .entry(entry("Project from a sphere").with("is_round", true)),
        OperationLook::new("uv.project_flat").entry(entry("Project from the front")),
        OperationLook::new("uv.fill_each").entry(entry("Whole image on each face")),
        OperationLook::new("uv.pack")
            .field(margin())
            .field(FieldLook::new("turns", "Turn the islands"))
            .field(FieldLook::new("evens_sizes", "Even sizes"))
            .entry(entry("Pack the islands")),
        OperationLook::new("uv.even_sizes").entry(entry("Even the sizes of islands")),
        OperationLook::new("uv.seams_from_islands").entry(entry("Seams around the islands")),
    ]
}
