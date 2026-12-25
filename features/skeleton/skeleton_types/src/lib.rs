//! Bones, the meshes that they bend, and the clips that move them.
//!
//! Skins and clips know bones by name, not by entity. A model can then be copied, saved or
//! imported again without breaking anything.

mod bones;
mod clip;
mod player;
mod pose;
mod skin;

pub use bones::{Bone, Links, Rest, all_below, bone_ends, find_around, find_below, whole_skeleton};
pub use clip::{Clip, Moves, Pose, Track, Values};
pub use player::{ClipLayer, ClipPlayer, Fading};
pub use pose::{BlendedPose, ClipSample, Mix, PartialPlace};
pub use skin::{Binding, Influence, Influences, InfluencesError, Skeleton, SkeletonBone, Skin};
