//! What leaves the mesh, or only the view.

use crate::elements::{BY_ELEMENTS, ELEMENTS, what};
use edit_mesh_types::Domain;
use editor_api::FieldLook;
use editor_api::egui::{Key, Modifiers};
use modeling_editor_types::{OperationEntry, OperationLook, menus};

/// How to show the operations that remove or hide a part of a mesh.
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
        ("EdgesAndFaces", "Only the edges and the faces"),
    ];
    OperationLook::new("mesh.delete")
        .field(FieldLook::new("what", "What to remove").variants(variants))
        .entry(entry("Delete the vertices").with("what", "Vertices"))
        .entry(entry("Delete the edges").with("what", "Edges"))
        .entry(entry("Delete the faces").with("what", "Faces"))
        .entry(entry("Only keep the vertices").with("what", "EdgesAndFaces"))
        .entry(entry("Only keep the edges").with("what", "OnlyFaces"))
}

/// `Ctrl+X` dissolves what the user selects.
fn dissolve() -> OperationLook {
    let mut look = OperationLook::new("mesh.dissolve")
        .field(FieldLook::new("what", "What to remove").variants(ELEMENTS))
        .field(FieldLook::new("keeps_vertices", "Keep the vertices"));
    for (label, what, selects) in [
        ("Dissolve the vertices", "Vertices", Domain::Vertex),
        ("Dissolve the edges", "Edges", Domain::Edge),
        ("Dissolve the faces", "Faces", Domain::Face),
    ] {
        let entry = OperationEntry::new(label, &menus::DISSOLVE).with("what", what);
        let key = OperationEntry::hidden(label).with("what", what);
        let key = key.shortcut(Modifiers::COMMAND, Key::X);
        look = look.entry(entry).entry(key.only_for(selects));
    }
    let loops = OperationEntry::new("Edge loops", &menus::DELETE).with("what", "Edges");
    look.entry(loops)
}

fn hide() -> OperationLook {
    let mut look = OperationLook::new("mesh.hide")
        .field(what())
        .field(FieldLook::new("others", "The others"));
    for (what, selects) in BY_ELEMENTS {
        let hide = OperationEntry::new("Hide the selection", &menus::MESH).key(Key::H);
        let others =
            OperationEntry::new("Hide the rest", &menus::MESH).shortcut(Modifiers::SHIFT, Key::H);
        look = look.entry(hide.with("what", what).only_for(selects)).entry(
            others
                .with("what", what)
                .with("others", true)
                .only_for(selects),
        );
    }
    look
}

fn show() -> OperationLook {
    let entry = OperationEntry::new("Show what is hidden", &menus::MESH);
    OperationLook::new("mesh.show").entry(entry.shortcut(Modifiers::ALT, Key::H))
}
