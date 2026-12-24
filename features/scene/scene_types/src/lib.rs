//! What a scene is made of: where things are, what they look like, and who looks at
//! them. Plugins that draw use the inputs of [`render`].

mod components;
mod image;
mod material;
mod mesh;
pub mod render;

pub use components::{Camera, GlobalTransform, MeshInstance, Name, Transform};
pub use image::{Filter, Image, ImageError, Wrap};
pub use material::{Material, MaterialImages, Transparency};
pub use mesh::{Mesh, MeshError, Vertex};
