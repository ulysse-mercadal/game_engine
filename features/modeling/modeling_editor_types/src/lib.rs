//! What the plugins that bring modifiers and operations tell to the workspace of modeling.

mod actions;
mod cursor;
mod kept;
mod last;
mod menu_action;
mod mesh;
mod modifier;
mod operate;
mod operation;
mod quiet;
mod running;

pub use actions::MakeMeshEditable;
pub use cursor::{CopiedNormal, Cursor};
pub use kept::KeptSettings;
pub use last::LastOperation;
pub use menu_action::{MenuAction, MenuActions, WorkOn};
pub use mesh::MeshToChange;
pub use modifier::{ModifierLook, ModifierLooks};
pub use operate::{AddMesh, ChangeLast, Operate, ReadyOperation, base_of, counts};
pub use operation::{
    Given, OperationEntry, OperationLook, OperationLooks, OperationMenu, Target, menus,
};
pub use quiet::Quiet;
pub use running::{RunningOperation, apply_operation, find_operation};

/// Id of the workspace.
pub const MODELING: &str = "modeling";
