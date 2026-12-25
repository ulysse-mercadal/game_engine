//! Makes a mesh lighter, with a shape that stays as close as it can.

mod borders;
mod collapse;
mod planar;
mod quadric;

pub use borders::seen_edges;
pub use collapse::collapse;
pub use planar::flatten;
