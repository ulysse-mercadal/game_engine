//! Attaches meshes that the user can edit to bones.

mod attach;
mod automatic;
mod change;
mod heat;
mod place;

pub use attach::{AttachToBones, DetachFromBones, KeepPose};
pub use automatic::{BoneShape, automatic_weights};
pub use change::{AddBone, RemoveBone};
