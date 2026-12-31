//! What to work on.

use crate::elements::{BY_ELEMENTS, for_each, what};
use edit_mesh_types::Domain;
use editor_api::egui::{Key, Modifiers, PointerButton};
use editor_api::{FieldKind, FieldLook};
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
        OperationLook::new("mesh.grow").entry(
            OperationEntry::new("More", &menus::SELECT).shortcut(Modifiers::COMMAND, Key::Plus),
        ),
        OperationLook::new("mesh.shrink").entry(
            OperationEntry::new("Less", &menus::SELECT).shortcut(Modifiers::COMMAND, Key::Minus),
        ),
        next("mesh.select_next", "Next", Key::Plus),
        next("mesh.select_previous", "Previous", Key::Minus),
        OperationLook::new("mesh.select_linked")
            .field(FieldLook::new("from", "From the vertex"))
            .entry(entry("Linked").shortcut(Modifiers::COMMAND, Key::L))
            .entry(
                OperationEntry::hidden("Linked under the mouse")
                    .key(Key::L)
                    .target(Target::Vertex("from")),
            ),
        path(),
        loops(),
        OperationLook::new("mesh.select_holes").field(adds()).entry(
            OperationEntry::new("Edges of the holes", &menus::SELECT_BY).leaves(Domain::Edge),
        ),
        OperationLook::new("mesh.select_border").entry(
            OperationEntry::new("Edge of the selection", &menus::SELECT).leaves(Domain::Edge),
        ),
        OperationLook::new("mesh.select_inside")
            .field(FieldLook::new("larger", "Larger side"))
            .entry(OperationEntry::new("Inside of the loop", &menus::SELECT)),
        OperationLook::new("mesh.select_flat")
            .field(angle())
            .entry(OperationEntry::new("Flat faces around", &menus::SELECT)),
        mirrored(),
        random(),
        alternate(),
        side(),
    ]
}

/// The choice to keep what is selected already.
pub fn adds() -> FieldLook {
    FieldLook::new("adds", "Add to the selection")
}

/// How much a surface turns.
pub fn angle() -> FieldLook {
    let angle = FieldLook::new("angle", "Angle").kind(FieldKind::Angle);
    angle.limits(0.0, 180.0)
}

/// How gaps come again and again in a selection.
///
/// # Arguments
///
/// * `look` - The operation to add them to.
fn gaps(look: OperationLook) -> OperationLook {
    look.field(FieldLook::new("skipped", "Skipped").at_least(0.0))
        .field(FieldLook::new("kept", "Kept").at_least(1.0))
        .field(FieldLook::new("offset", "Offset"))
}

/// Goes one element further, or back. Shift does not tell the plus of most keyboards from another one, as it writes it:
/// only the numeric keypad has the second keys.
///
/// # Arguments
///
/// * `operation` - The id of the operation.
/// * `label` - What the user reads.
/// * `key` - The key, with Alt, or with Shift and Ctrl.
fn next(operation: &'static str, label: &'static str, key: Key) -> OperationLook {
    let keys = Modifiers::COMMAND.plus(Modifiers::SHIFT);
    let look = OperationLook::new(operation).field(what());
    let entry = OperationEntry::new(label, &menus::SELECT);
    for_each(
        look,
        &entry.shortcut(Modifiers::ALT, key).shortcut(keys, key),
    )
}

/// The way to what is under the mouse, or between two elements.
fn path() -> OperationLook {
    let look = OperationLook::new("mesh.select_path")
        .field(what())
        .field(FieldLook::new("to", "To the element").absent("Selected"))
        .field(FieldLook::new("by_steps", "Fewest elements"))
        .field(FieldLook::new("diagonals", "Across the faces"))
        .field(FieldLook::new("fills", "Fill the region"));
    let look = for_each(gaps(look), &entry("Shortest path"));
    let targets = [Target::Vertex("to"), Target::Edge("to"), Target::Face("to")];
    let clicks = BY_ELEMENTS.into_iter().zip(targets);
    clicks.fold(look, |look, ((what, selects), target)| {
        let click = OperationEntry::hidden("Shortest path").with("what", what);
        let click = click.only_for(selects).target(target);
        let fills = Modifiers::COMMAND.plus(Modifiers::SHIFT);
        look.entry(
            click
                .clone()
                .clicked_with(PointerButton::Primary, Modifiers::COMMAND),
        )
        .entry(
            click
                .clicked_with(PointerButton::Primary, fills)
                .with("fills", true),
        )
    })
}

fn mirrored() -> OperationLook {
    let look = OperationLook::new("mesh.select_mirrored")
        .field(what())
        .field(FieldLook::new("x", "X"))
        .field(FieldLook::new("y", "Y"))
        .field(FieldLook::new("z", "Z"))
        .field(adds());
    let keys = Modifiers::COMMAND.plus(Modifiers::SHIFT);
    let entry = OperationEntry::new("Symmetric", &menus::SELECT_SOME);
    for_each(look, &entry.shortcut(keys, Key::M))
}

fn random() -> OperationLook {
    let amount = FieldLook::new("amount", "Proportion").limits(0.0, 1.0);
    let look = OperationLook::new("mesh.select_random")
        .field(what())
        .field(amount.decimals(2))
        .field(FieldLook::new("seed", "Seed").at_least(0.0))
        .field(FieldLook::new("removes", "Remove from the selection"));
    for_each(look, &OperationEntry::new("At random", &menus::SELECT_SOME))
}

fn alternate() -> OperationLook {
    let look = OperationLook::new("mesh.select_alternate").field(what());
    for_each(
        gaps(look),
        &OperationEntry::new("One out of two", &menus::SELECT_SOME),
    )
}

fn side() -> OperationLook {
    let axes = &[("X", "X"), ("Y", "Y"), ("Z", "Z")];
    let sides = &[
        ("Above", "Larger numbers"),
        ("Below", "Smaller numbers"),
        ("Level", "Same level"),
    ];
    let look = OperationLook::new("mesh.select_side")
        .field(what())
        .field(FieldLook::new("axis", "Axis").variants(axes))
        .field(FieldLook::new("side", "Side").variants(sides))
        .field(FieldLook::new("reach", "Tolerance").at_least(0.0).unit("m"));
    for_each(
        look,
        &OperationEntry::new("On one side of the last one", &menus::SELECT_SOME),
    )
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
    for_each(look, &entry("Invert").shortcut(Modifiers::COMMAND, Key::I))
}

/// Lines of edges, and of faces while the user selects these.
fn loops() -> OperationLook {
    let click = |modifiers| {
        OperationEntry::hidden("Loop")
            .clicked_with(PointerButton::Primary, modifiers)
            .target(Target::Edge("edge"))
    };
    let ring = Modifiers::ALT.plus(Modifiers::COMMAND);
    let mut look = OperationLook::new("mesh.select_loop")
        .field(FieldLook::new("edge", "Edge").absent("Selected"))
        .field(FieldLook::new("is_ring", "Side by side"))
        .field(FieldLook::new("faces", "Faces"))
        .field(adds())
        .entry(
            entry("Edge loops")
                .with("adds", true)
                .leaves(Domain::Edge)
                .also_by_click(Modifiers::ALT),
        )
        .entry(
            OperationEntry::new("Edge rings", &menus::SELECT)
                .with("adds", true)
                .with("is_ring", true)
                .leaves(Domain::Edge)
                .also_by_click(ring),
        );
    for (modifiers, adds) in [(Modifiers::NONE, false), (Modifiers::SHIFT, true)] {
        let line = click(Modifiers::ALT.plus(modifiers)).with("adds", adds);
        let ring = click(ring.plus(modifiers)).with("adds", adds);
        look = look
            .entry(line.clone().with("faces", true).only_for(Domain::Face))
            .entry(line)
            .entry(ring.with("is_ring", true).leaves(Domain::Edge));
    }
    look
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ring is made of edges that do not make whole faces.
    #[test]
    fn every_ring_leaves_edges() {
        let entries = loops().entries.into_iter();
        let rings = entries.filter(|entry| entry.preset.iter().any(|(name, _)| *name == "is_ring"));
        let results: Vec<_> = rings.map(|entry| entry.result).collect();
        assert_eq!(results, [Some(Domain::Edge); 3]);
    }
}
