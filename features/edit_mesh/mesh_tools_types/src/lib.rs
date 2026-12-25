//! Changes to meshes that both the modifiers and the tools of the editor make.

mod bevel;
mod face_merger;
mod nearest;
mod offset;
mod rays;
mod rebuild;
mod selection;
mod smooth;
mod triangulate;
mod weld;

pub use bevel::{Bevel, BevelTarget, Beveled, bevel};
pub use face_merger::FaceMerger;
pub use nearest::Nearest;
pub use offset::{corner_angle, inset_point, thickness_directions};
pub use rays::{MeshRays, RayHit};
pub use rebuild::{keep_faces, rebuild};
pub use selection::{Selection, edge_loop, edge_ring};
pub use smooth::smooth;
pub use triangulate::triangulate_faces;
pub use weld::{merge, weld};
