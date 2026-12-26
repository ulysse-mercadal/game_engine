use editor_api::egui::{Key, KeyboardShortcut, Modifiers};
use editor_api::ui_kit::Icon;
use sculpt_editor_types::SculptRemake;

/// What makes the faces of a sculpture again.
pub const ALL: [SculptRemake; 4] = [
    SculptRemake {
        operation: "mesh.remesh_voxels",
        label: "Remesh with voxels",
        button: "Make the faces again",
        icon: Icon::Grid,
        order: 0,
        shortcut: Some(KeyboardShortcut::new(Modifiers::COMMAND, Key::R)),
    },
    SculptRemake {
        operation: "mesh.remesh_quads",
        label: "Remesh with quads",
        button: "Make the quads",
        icon: Icon::Mesh,
        order: 1,
        shortcut: None,
    },
    SculptRemake {
        operation: "mesh.even_detail",
        label: "Same detail everywhere",
        button: "Fill",
        icon: Icon::Mesh,
        order: 2,
        shortcut: None,
    },
    SculptRemake {
        operation: "mesh.symmetrize",
        label: "Make symmetric",
        button: "Apply",
        icon: Icon::Symmetry,
        order: 3,
        shortcut: None,
    },
];
