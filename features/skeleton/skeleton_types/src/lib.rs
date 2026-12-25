//! Bones, the meshes that they bend, and the clips that move them.
//!
//! Skins and clips know bones by name, not by entity. A model can then be copied, saved or
//! imported again without breaking anything.

mod bones;
mod clip;
mod skin;

pub use bones::{Bone, Links, all_below, find_around, find_below};
pub use clip::{Clip, ClipPlayer, Moves, Pose, Track, Values};
pub use skin::{Influence, Influences, InfluencesError, Skeleton, SkeletonBone, Skin};
