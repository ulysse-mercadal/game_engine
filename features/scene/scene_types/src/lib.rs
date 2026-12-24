//! What a scene is made of: where things are, what they look like, and who looks at
//! them. Plugins that draw use the inputs of [`render`].

mod components;
mod material;
mod mesh;
pub mod render;

pub use components::{Camera, GlobalTransform, MeshInstance, Transform};
pub use material::Material;
pub use mesh::{Mesh, MeshError, Vertex};
