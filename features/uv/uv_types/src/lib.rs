//! Texture coordinates of meshes: how to unfold a surface, project an image on it, and arrange
//! its parts in the image.
//!
//! A surface is cut in islands, that lie apart in the image. (0, 0) is the top left of the
//! image, and its sides have a length of 1.

mod chart;
mod flatten;
mod groups;
mod islands;
mod pack;
mod points;
mod project;
mod solver;
mod unfold;

pub use chart::Chart;
pub use flatten::{Pins, conformal, even};
pub use islands::{even_sizes, islands_in_map, islands_of_seams, mark_seams};
pub use pack::{Packing, Placement, pack, pack_map};
pub use points::{Element, Side, UvPoints};
pub use project::{Axis, fit, project_around, project_box, project_flat, project_smart};
pub use unfold::{Method, Unfolding, unfold};

/// Attributes that the tools of texture coordinates add to a mesh.
pub mod names {
    /// Corners, `bool`: what the user chose in the image.
    pub const SELECTED: &str = ".uv.selected";
    /// Corners, `bool`: unfolding leaves them where they are.
    pub const PINNED: &str = ".uv.pinned";
}
