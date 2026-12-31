//! Contract between the modeling plugin and those that bring a modifier or an operation, or
//! that show the mesh.

mod check;
mod edited;
mod files;
mod memory;
mod modified;
mod modifier;
mod modifier_files;
mod operation;
mod own;
mod ready;
mod recipe;
mod sculpted;
mod space;
mod step;

pub use check::{Findings, MeshCheck, MeshCheckKind, MeshChecks, provide_check};
pub use edited::{EditedMesh, MeshDetails, MeshInEdit};
pub use files::{MeshFile, MeshFiles};
pub use memory::Memory;
pub use modified::{ApplyModifier, Modified, ModifiedMeshes, modifiers_of};
pub use modifier::{
    Modifier, ModifierError, ModifierKind, ModifierSettings, Modifiers, Places, StackedModifier,
    provide_modifier,
};
pub use modifier_files::{FileContent, ModifierFiles};
pub use operation::{
    Gesture, Limit, Operation, OperationError, OperationKind, Operations, provide_operation,
};
pub use own::{
    GiveMeshes, MakeEditable, OwnMeshes, WeightSource, WeightSources, free_path, free_paths,
    is_shared,
};
pub use ready::{Description, ReadyFile, ReadyKey, ReadyMesh, ReadyMeshes, describe, ready_path};
pub use recipe::{Recipe, StepResult, steps_of};
pub use sculpted::{
    MeshInSculpt, MoveDrawn, ReplaceSculpture, SculptLook, SculptObject, Sculpture,
};
pub use space::ObjectSpace;
pub use step::ModifierStep;
