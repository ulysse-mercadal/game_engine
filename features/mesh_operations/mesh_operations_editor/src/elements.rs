//! For operations that need to know what the user selects.

use edit_mesh_types::Domain;
use editor_api::FieldLook;
use modeling_editor_types::{OperationEntry, OperationLook};

pub const ELEMENTS: &[(&str, &str)] = &[
    ("Vertices", "Vertices"),
    ("Edges", "Edges"),
    ("Faces", "Faces"),
];

/// The setting `what` while the user selects these elements.
pub const BY_ELEMENTS: [(&str, Domain); 3] = [
    ("Vertices", Domain::Vertex),
    ("Edges", Domain::Edge),
    ("Faces", Domain::Face),
];

/// The choice of the elements that an operation is for.
pub fn what() -> FieldLook {
    FieldLook::new("what", "Elements").variants(ELEMENTS)
}

/// How a number must be from another one.
pub const COMPARE: &[(&str, &str)] = &[
    ("Equal", "Equal to"),
    ("Different", "Different from"),
    ("More", "More than"),
    ("Less", "Less than"),
];

/// Adds the same line for each kind of element that the user can select. The setting `what` says
/// which one.
///
/// # Arguments
///
/// * `look` - The operation.
/// * `entry` - The line.
pub fn for_each(look: OperationLook, entry: &OperationEntry) -> OperationLook {
    let entries = BY_ELEMENTS.into_iter();
    let entries = entries.map(|(what, selects)| entry.clone().with("what", what).only_for(selects));
    entries.fold(look, OperationLook::entry)
}

/// The setting `crossed`: what a change of the faces can go across.
pub fn crossed_lines() -> FieldLook {
    FieldLook::new("crossed", "Go across")
        .field(FieldLook::new("seams", "Seams"))
        .field(FieldLook::new("sharp", "Sharp edges"))
        .field(FieldLook::new("materials", "Materials"))
        .field(FieldLook::new(
            "coordinates",
            "Texture coordinates and colors",
        ))
        .closed()
}
