//! What the plugins that bring modifiers and operations tell to the workspace of modeling.

mod actions;
mod kept;
mod last;
mod modifier;
mod operation;
mod running;

pub use actions::MakeMeshEditable;
pub use kept::KeptSettings;
pub use last::LastOperation;
pub use modifier::{ModifierLook, ModifierLooks};
pub use operation::{OperationEntry, OperationLook, OperationLooks, OperationMenu, Target, menus};
pub use running::{RunningOperation, apply_operation, find_operation};

/// Id of the workspace.
pub const MODELING: &str = "modeling";
