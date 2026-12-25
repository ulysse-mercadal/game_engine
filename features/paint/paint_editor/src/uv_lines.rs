use crate::surface::uv_triangles;
use glam::Vec2;
use paint_types::UvTriangle;
use scene_types::Mesh;
use std::collections::HashSet;

/// More lines than this cannot be told apart, and take too long to draw.
const MAX: usize = 60_000;

/// The sides of the triangles of some meshes, where they are in its images.
#[derive(Default)]
pub struct UvLines {
    /// Revisions of the meshes.
    meshes: Vec<u64>,
    lines: Vec<[Vec2; 2]>,
}

impl UvLines {
    /// Computes them again if a mesh changed. Each one comes with its revision.
    ///
    /// # Arguments
    ///
    /// * `meshes` - What is painted.
    pub fn follow(&mut self, meshes: &[(&Mesh, u64)]) {
        if !meshes.iter().map(|(_, revision)| revision).eq(&self.meshes) {
            self.meshes = meshes.iter().map(|(_, revision)| *revision).collect();
            self.lines = lines(meshes.iter().map(|(mesh, _)| *mesh));
        }
    }

    /// The sides of the triangles, in texture coordinates.
    pub fn lines(&self) -> &[[Vec2; 2]] {
        &self.lines
    }
}

/// The sides of the triangles, each one once even if two triangles have it.
///
/// # Arguments
///
/// * `meshes` - What is painted.
fn lines<'a>(meshes: impl Iterator<Item = &'a Mesh>) -> Vec<[Vec2; 2]> {
    let mut known = HashSet::new();
    let triangles = meshes.flat_map(uv_triangles);
    let sides = triangles.flat_map(|UvTriangle([a, b, c])| [[a, b], [b, c], [c, a]]);
    let sides = sides.filter(|ends| {
        let mut key = ends.map(|end| end.to_array().map(f32::to_bits));
        key.sort_unstable();
        known.insert(key)
    });
    sides.take(MAX).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn a_side_that_is_shared_is_drawn_once() {
        let mesh = Mesh::cuboid(Vec3::ONE);
        let lines = lines([&mesh].into_iter());
        let sides: HashSet<_> = lines.iter().map(|line| format!("{line:?}")).collect();
        assert_eq!(lines.len(), sides.len());
        assert!(sides.len() < mesh.indices().len());
        let mut known = UvLines::default();
        known.follow(&[(&mesh, 1)]);
        assert_eq!(known.lines().len(), sides.len());
    }
}
