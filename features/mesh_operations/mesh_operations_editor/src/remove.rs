//! What leaves the mesh, or only the view.

use edit_mesh_types::Domain;
use editor_api::FieldLook;
use editor_api::egui::{Key, Modifiers};
use modeling_editor_types::{OperationEntry, OperationLook, menus};

pub fn looks() -> Vec<OperationLook> {
    vec![delete(), dissolve(), hide(), show()]
}

fn delete() -> OperationLook {
    let entry = |label| OperationEntry::new(label, &menus::DELETE);
    let variants = &[
        ("Vertices", "Vertices"),
        ("Edges", "Edges"),
        ("Faces", "Faces"),
        ("OnlyFaces", "Only the faces"),
    ];
    OperationLook::new("mesh.delete")
        .field(FieldLook::new("what", "What to remove").variants(variants))
        .entry(entry("Vertices").with("what", "Vertices"))
        .entry(entry("Edges").with("what", "Edges"))
        .entry(entry("Faces").with("what", "Faces"))
        .entry(entry("Only the faces").with("what", "OnlyFaces"))
}

/// `Ctrl+X` dissolves what the user selects.
fn dissolve() -> OperationLook {
    let variants = &[
        ("Vertices", "Vertices"),
        ("Edges", "Edges"),
        ("Faces", "Faces"),
    ];
    let mut look = OperationLook::new("mesh.dissolve")
        .field(FieldLook::new("what", "What to remove").variants(variants));
    for (label, what, selects) in [
        ("Dissolve the vertices", "Vertices", Domain::Vertex),
        ("Dissolve the edges", "Edges", Domain::Edge),
        ("Dissolve the faces", "Faces", Domain::Face),
    ] {
        let entry = OperationEntry::new(label, &menus::DELETE).with("what", what);
        let key = OperationEntry::hidden(label).with("what", what);
        let key = key.shortcut(Modifiers::COMMAND, Key::X);
        look = look.entry(entry).entry(key.only_for(selects));
    }
    look
}

fn hide() -> OperationLook {
    let entry = |label| OperationEntry::new(label, &menus::MESH);
    let others = entry("Hide the others").shortcut(Modifiers::SHIFT, Key::H);
    OperationLook::new("mesh.hide")
        .field(FieldLook::new("others", "The others"))
        .entry(entry("Hide").key(Key::H))
        .entry(others.with("others", true))
}

fn show() -> OperationLook {
    let entry = OperationEntry::new("Show what is hidden", &menus::MESH);
    OperationLook::new("mesh.show").entry(entry.shortcut(Modifiers::ALT, Key::H))
}
