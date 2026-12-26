use crate::Levels;
use engine_api::ecs::Resource;
use glam::Vec3;
use scene_types::{Mesh, Vertex};

/// A mesh with more triangles takes too long to draw on the processor.
const MOST_TRIANGLES: usize = 2048;

/// Whether to leave out what other objects hide. It is in the settings of the view.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
#[resource(id = "scene.occlusion")]
pub struct Occlusion {
    pub is_on: bool,
}

impl Default for Occlusion {
    fn default() -> Self {
        Self { is_on: true }
    }
}

/// The shape of a mesh, for the processor to find what it hides.
#[derive(Clone, Debug, PartialEq)]
pub struct Occluder {
    pub positions: Vec<Vec3>,
    /// Places in the positions.
    pub triangles: Vec<[u32; 3]>,
    /// How far this shape is from the mesh.
    pub error: f32,
}

impl Occluder {
    /// The shape of a mesh. `None` if it has too many triangles.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    pub fn new(mesh: &Mesh) -> Option<Self> {
        Self::of(mesh.vertices(), mesh.indices(), 0.0)
    }

    /// The first version of a mesh that is light enough. `None` if there is none.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `levels` - Its versions.
    pub fn light(mesh: &Mesh, levels: &Levels) -> Option<Self> {
        levels.all.iter().find_map(|level| {
            let indices = level.indices.start as usize..level.indices.end as usize;
            Self::of(mesh.vertices(), &levels.indices[indices], level.error)
        })
    }

    /// The shape of some triangles. `None` if there are too many, or none at all.
    ///
    /// # Arguments
    ///
    /// * `vertices` - Those of the mesh.
    /// * `indices` - The corners of the triangles.
    /// * `error` - How far they are from the mesh.
    fn of(vertices: &[Vertex], indices: &[u32], error: f32) -> Option<Self> {
        let triangles = indices.as_chunks().0;
        if triangles.is_empty() || triangles.len() > MOST_TRIANGLES {
            return None;
        }
        let mut used = indices.to_vec();
        used.sort_unstable();
        used.dedup();
        let place = |index: u32| used.partition_point(|it| *it < index) as u32;
        Some(Self {
            positions: used
                .iter()
                .map(|index| vertices[*index as usize].position.into())
                .collect(),
            triangles: triangles
                .iter()
                .map(|it: &[u32; 3]| it.map(place))
                .collect(),
            error,
        })
    }
}
