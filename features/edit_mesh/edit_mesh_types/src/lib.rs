//! Meshes that can be edited, and what the tools that edit them share: modelling, texture
//! coordinates, painting and animation.
//!
//! An [`EditMesh`] keeps what the user made: faces with any number of sides, loose edges, and
//! any number of named values. What is drawn is a [`scene_types::Mesh`], computed from it by
//! [`EditMesh::parts`].

mod attribute;
mod builder;
mod component;
mod error;
mod file;
mod import;
mod join;
mod mesh;
mod mix;
mod near;
mod normals;
pub mod numbers;
mod paint;
mod polygon;
mod relief;
mod render;
mod sides;
mod topology;
mod weights;

pub use attribute::{Attribute, AttributeValue, Domain, Values, names};
pub use builder::MeshBuilder;
pub use component::{EditableMesh, ReplaceMesh, StoredMesh};
pub use error::EditMeshError;
pub use file::FILE_EXTENSION;
pub use mesh::{EditMesh, FaceCorners, LARGEST};
pub use mix::Mix;
pub use near::NearPoints;
pub use paint::{Paint, drawn_color};
pub use polygon::{newell_normal, triangulate};
pub use relief::Relief;
pub use render::MeshPart;
pub use sides::opposite_side;
pub use topology::Topology;
pub use weights::{Weight, Weights};
