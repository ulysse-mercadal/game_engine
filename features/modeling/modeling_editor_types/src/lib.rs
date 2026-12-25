//! What the plugins that bring modifiers and operations tell to the workspace of modeling.

mod kept;
mod last;
mod modifier;
mod operation;

pub use kept::KeptSettings;
pub use last::LastOperation;
pub use modifier::{ModifierLook, ModifierLooks};
pub use operation::{OperationEntry, OperationLook, OperationLooks, OperationMenu, Target, menus};

/// Id of the workspace.
pub const MODELING: &str = "modeling";
