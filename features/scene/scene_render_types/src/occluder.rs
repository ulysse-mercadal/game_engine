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
    /// The first [version](crate::GpuMesh::levels) of the mesh that is light enough.
    first: usize,
    /// The triangles of this version and of the lighter ones, as places in the positions.
    levels: Vec<Vec<[u32; 3]>>,
}

impl Occluder {
    /// The shape of a mesh. `None` if it has too many triangles, or none.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    pub fn new(mesh: &Mesh) -> Option<Self> {
        Self::of(mesh.vertices(), &[mesh.indices()])
    }

    /// The shape of all the versions of a mesh that are light enough. `None` if there are none.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `levels` - Its versions.
    pub fn with_levels(mesh: &Mesh, levels: &Levels) -> Option<Self> {
        let all = levels.all.iter().map(|level| {
            let indices = level.indices.start as usize..level.indices.end as usize;
            &levels.indices[indices]
        });
        Self::of(mesh.vertices(), &all.collect::<Vec<_>>())
    }

    /// The triangles of a version. `None` if it is not known what they hide.
    ///
    /// # Arguments
    ///
    /// * `level` - Which one. 0 is the whole mesh.
    pub fn triangles(&self, level: u8) -> Option<&[[u32; 3]]> {
        let index = usize::from(level).checked_sub(self.first)?;
        self.levels.get(index).map(Vec::as_slice)
    }

    /// The shape of the versions that have few enough triangles. `None` if there are none.
    ///
    /// # Arguments
    ///
    /// * `vertices` - Those of the mesh.
    /// * `levels` - The corners of the triangles of each version.
    fn of(vertices: &[Vertex], levels: &[&[u32]]) -> Option<Self> {
        let first = levels
            .iter()
            .position(|it| it.len() / 3 <= MOST_TRIANGLES)?;
        let levels = &levels[first..];
        let mut used = levels.concat();
        used.sort_unstable();
        used.dedup();
        let place = |index: u32| used.partition_point(|it| *it < index) as u32;
        let triangles = |level: &&[u32]| {
            let triangles: &[[u32; 3]] = level.as_chunks().0;
            triangles.iter().map(|it| it.map(place)).collect()
        };
        let position = |index: &u32| vertices[*index as usize].position.into();
        (!used.is_empty()).then(|| Self {
            positions: used.iter().map(position).collect(),
            first,
            levels: levels.iter().map(triangles).collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn a_dense_mesh_hides_with_its_lighter_versions() {
        let ball = Mesh::sphere(1.0, 40);
        assert!(ball.indices().len() / 3 > MOST_TRIANGLES);
        assert_eq!(Occluder::new(&ball), None);
        let levels = Levels::new(&ball, &AtomicBool::new(false));
        let occluder = Occluder::with_levels(&ball, &levels).unwrap();
        assert_eq!(occluder.triangles(0), None);
        let last = levels.all.len() - 1;
        let triangles = occluder.triangles(last as u8).unwrap();
        let indices = levels.all[last].indices.clone();
        assert_eq!(triangles.len(), indices.len() / 3);
        let first = levels.indices[indices.start as usize] as usize;
        let place = occluder.positions[triangles[0][0] as usize];
        assert_eq!(place.to_array(), ball.vertices()[first].position);
        assert_eq!(occluder.triangles(last as u8 + 1), None);
    }

    #[test]
    fn an_empty_mesh_hides_nothing() {
        let nothing = Mesh::new(Vec::new(), Vec::new()).unwrap();
        assert_eq!(Occluder::new(&nothing), None);
    }
}
