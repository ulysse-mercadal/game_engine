//! Changes to meshes that both the modifiers and the tools of the editor make.

mod bevel;
mod rebuild;
mod smooth;
mod triangulate;
mod weld;

pub use bevel::{Bevel, BevelTarget, bevel};
pub use rebuild::{keep_faces, rebuild};
pub use smooth::smooth;
pub use triangulate::triangulate_faces;
pub use weld::{merge, weld};
