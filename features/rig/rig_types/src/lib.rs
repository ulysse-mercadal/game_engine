//! Attaches meshes that the user can edit to bones.

mod attach;
mod automatic;
mod heat;

pub use attach::{AttachToBones, DetachFromBones, KeepPose};
pub use automatic::{BoneShape, automatic_weights};
