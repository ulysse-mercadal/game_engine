//! Cuts the triangles of a part of a mesh where they are too large, and merges them where they are too small, fast enough
//! to do it below a brush.

mod changed;
mod finish;
mod holds;
mod look;
mod marks;
mod merge;
mod split;
mod surface;

pub use changed::Changed;
pub use look::CornerLook;
pub use surface::{Detail, DetailSurface, MOST_TRIANGLES, SHORTEST};
