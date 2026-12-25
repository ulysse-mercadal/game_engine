//! Changes to meshes that both the modifiers and the tools of the editor make.

mod bevel;
mod face_merger;
mod loops;
mod nearest;
mod offset;
mod picks;
mod rays;
mod rebuild;
mod selection;
mod simplify;
mod smooth;
mod triangulate;
mod weld;

pub use bevel::{Bevel, BevelTarget, Beveled, bevel};
pub use face_merger::FaceMerger;
pub use loops::{edge_loop, edge_ring, next_in_loop};
pub use nearest::Nearest;
pub use offset::{corner_angle, inset_point, thickness_directions};
pub use picks::{active, pick, picks};
pub use rays::{MeshRays, RayHit};
pub use rebuild::{keep_faces, rebuild};
pub use selection::Selection;
pub use simplify::{collapse, flatten};
pub use smooth::smooth;
pub use triangulate::triangulate_faces;
pub use weld::{merge, weld};
