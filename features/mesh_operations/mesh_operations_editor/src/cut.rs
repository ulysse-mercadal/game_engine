//! What cuts along lines and planes.

use crate::change::length;
use edit_mesh_types::Domain;
use editor_api::FieldLook;
use modeling_editor_types::{Given, OperationEntry, OperationLook, menus};

/// How to show these operations.
pub fn looks() -> Vec<OperationLook> {
    vec![knife(), bisect()]
}

fn knife() -> OperationLook {
    OperationLook::new("mesh.knife")
        .field(FieldLook::new("cuts_through", "Cut through the mesh"))
        .field(FieldLook::new("only_selected", "Only the selected faces"))
        .field(FieldLook::new("selects_inside", "Select what is inside"))
        .field(FieldLook::new("lines", "Lines").closed())
        .field(FieldLook::new("eye", "Place of the eye").closed())
        .field(FieldLook::new("direction", "Direction").closed())
        .entry(OperationEntry::hidden("Cut with the knife"))
        .entry(project())
}

/// Cuts with what the user sees of the other selected objects.
fn project() -> OperationEntry {
    OperationEntry::new(
        "Cut along the outline of the other objects",
        &menus::EDGE_CUT,
    )
    .with("selects_inside", true)
    .given("lines", Given::Outlines)
    .given("eye", Given::Eye)
    .given("direction", Given::Sight)
    .leaves(Domain::Face)
}

fn bisect() -> OperationLook {
    let entry = OperationEntry::new("Cut at the cursor", &menus::EDGE_CUT);
    OperationLook::new("mesh.bisect")
        .field(length("point", "Point"))
        .field(FieldLook::new("normal", "Direction of the plane").decimals(3))
        .field(FieldLook::new("cuts_through", "Cut through the mesh"))
        .field(FieldLook::new("fills", "Fill the cut"))
        .field(FieldLook::new("clears_behind", "Take away what is behind"))
        .field(FieldLook::new("clears_front", "Take away what is in front"))
        .field(FieldLook::new("seen_from", "Place of the eye").closed())
        .field(length("closer_than", "On the plane closer than").decimals(4))
        .group("Precision", &["closer_than"])
        .entry(
            entry
                .given("point", Given::Cursor)
                .given("normal", Given::Up),
        )
}
