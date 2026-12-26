//! Meshes that are cut in smaller and smaller faces, with details that the user sculpts on each level.

mod coarser;
mod frame;
mod levels;
mod painted;
mod smooth;
mod squares;

pub use coarser::rebuilt;
pub use levels::{Levels, face_count};
pub use painted::{base_of, with_base, with_level_count};
pub use smooth::{Sharpness, subdivide};
