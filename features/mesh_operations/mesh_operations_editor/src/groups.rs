//! What puts vertices in groups.

use editor_api::FieldLook;
use modeling_editor_types::{OperationEntry, OperationLook, menus};

/// How to show the operations on the groups of vertices.
pub fn looks() -> Vec<OperationLook> {
    let entry = |label| OperationEntry::new(label, &menus::GROUPS);
    let name = || FieldLook::new("name", "Name");
    let weight = FieldLook::new("weight", "Weight").limits(0.0, 1.0);
    vec![
        OperationLook::new("mesh.assign_group")
            .field(name())
            .field(weight.decimals(2))
            .entry(entry("Put in a new group")),
        OperationLook::new("mesh.leave_group")
            .field(name())
            .entry(entry("Leave the groups")),
    ]
}
