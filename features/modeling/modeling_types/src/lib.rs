//! Contract between the modeling plugin and those that bring a modifier.

mod files;
mod modified;
mod modifier;
mod step;

pub use files::{MeshFile, MeshFiles};
pub use modified::{ApplyModifier, Modified, ModifiedMeshes, modifiers_of};
pub use modifier::{
    Modifier, ModifierError, ModifierKind, ModifierSettings, Modifiers, Places, StackedModifier,
    provide_modifier,
};
pub use step::ModifierStep;
