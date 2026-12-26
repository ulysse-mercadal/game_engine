//! What a scene is made of: where things are, what they look like, and who looks at
//! them.

mod components;
mod image;
mod layers;
mod material;
mod mesh;
mod quadric;

pub use components::{
    Camera, DrawnMeshes, GlobalTransform, Hidden, MeshInstance, Name, Previewed, Transform,
};
pub use image::{Area, Filter, Image, ImageError, Wrap};
pub use layers::{Layer, Layers, MAX_LAYERS};
pub use material::{Material, MaterialImages, Transparency};
pub use mesh::{Mesh, MeshError, Vertex, VertexMove};
pub use quadric::Quadric;

/// How many objects an image draws, among the counts of the scene.
pub const DRAWN_OBJECTS: &str = "scene.drawn_objects";
