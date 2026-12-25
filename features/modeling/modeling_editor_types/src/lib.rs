//! What the plugins that bring modifiers and operations tell to the workspace of modeling.

mod kept;
mod modifier;
mod operation;

pub use kept::KeptSettings;
pub use modifier::{ModifierLook, ModifierLooks};
pub use operation::{OperationEntry, OperationLook, OperationLooks, OperationMenu, Target, menus};

/// Id of the workspace.
pub const MODELING: &str = "modeling";
