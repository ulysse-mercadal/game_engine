//! Attaches meshes that the user can edit to bones.

mod attach;
mod automatic;
mod bent;
mod change;
mod heat;
mod painted;
mod place;
mod stroke;

pub use attach::{AttachToBones, DetachFromBones, KeepPose};
pub use automatic::{BoneShape, automatic_weights};
pub use bent::bend;
pub use change::{AddBone, RemoveBone};
pub use painted::PaintedWeights;
pub use stroke::{StrokeTarget, Touch, WeightBrush, WeightEffect, WeightSample, WeightStroke};
