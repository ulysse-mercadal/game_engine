//! What to work on.

use crate::elements::{BY_ELEMENTS, what};
use edit_mesh_types::Domain;
use editor_api::FieldLook;
use editor_api::egui::{Key, Modifiers};
use modeling_editor_types::{OperationEntry, OperationLook, Target, menus};

/// How to show the operations that change what is selected.
pub fn looks() -> Vec<OperationLook> {
    vec![
        OperationLook::new("mesh.select_all")
            .field(FieldLook::new("is_selected", "Selected"))
            .entry(entry("Everything").key(Key::A))
            .entry(
                entry("Nothing")
                    .shortcut(Modifiers::ALT, Key::A)
                    .with("is_selected", false),
            ),
        invert(),
        OperationLook::new("mesh.grow")
            .entry(entry("More").shortcut(Modifiers::COMMAND, Key::Plus)),
        OperationLook::new("mesh.shrink")
            .entry(entry("Less").shortcut(Modifiers::COMMAND, Key::Minus)),
        OperationLook::new("mesh.select_linked")
            .field(FieldLook::new("from", "From the vertex"))
            .entry(entry("Linked").shortcut(Modifiers::COMMAND, Key::L))
            .entry(
                OperationEntry::hidden("Linked under the mouse")
                    .key(Key::L)
                    .target(Target::Vertex("from")),
            ),
        loops(),
    ]
}

/// An entry of the menu of the selection.
///
/// # Arguments
///
/// * `label` - What the user reads.
fn entry(label: &'static str) -> OperationEntry {
    OperationEntry::new(label, &menus::SELECT)
}

fn invert() -> OperationLook {
    let look = OperationLook::new("mesh.invert_selection").field(what());
    let entries = BY_ELEMENTS.into_iter().map(|(what, selects)| {
        let entry = entry("Invert").shortcut(Modifiers::COMMAND, Key::I);
        entry.with("what", what).only_for(selects)
    });
    entries.fold(look, OperationLook::entry)
}

/// Lines of edges, and of faces while the user selects these.
fn loops() -> OperationLook {
    let click = |modifiers| {
        OperationEntry::hidden("Loop")
            .clicked_with(modifiers)
            .target(Target::Edge("edge"))
    };
    let ring = Modifiers::ALT.plus(Modifiers::COMMAND);
    let mut look = OperationLook::new("mesh.select_loop")
        .field(FieldLook::new("edge", "Edge"))
        .field(FieldLook::new("is_ring", "Side by side"))
        .field(FieldLook::new("faces", "Faces"))
        .field(FieldLook::new("adds", "Add to the selection"));
    for (modifiers, adds) in [(Modifiers::NONE, false), (Modifiers::SHIFT, true)] {
        let line = click(Modifiers::ALT.plus(modifiers)).with("adds", adds);
        let ring = click(ring.plus(modifiers)).with("adds", adds);
        look = look
            .entry(line.clone().with("faces", true).only_for(Domain::Face))
            .entry(line)
            .entry(ring.with("is_ring", true));
    }
    look
}
