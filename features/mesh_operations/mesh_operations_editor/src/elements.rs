//! For operations that need to know what the user selects.

use edit_mesh_types::Domain;
use editor_api::FieldLook;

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
