use crate::surface::uv_triangles;
use glam::Vec2;
use paint_types::UvTriangle;
use scene_types::Mesh;
use std::collections::HashSet;

/// More lines than this cannot be told apart, and take too long to draw.
const MAX: usize = 60_000;

/// The sides of the triangles of a mesh, where they are in its images.
#[derive(Default)]
pub struct UvLines {
    /// Name and revision of the mesh.
    mesh: (String, u64),
    lines: Vec<[Vec2; 2]>,
}

impl UvLines {
    /// Computes them again if the mesh changed.
    pub fn follow(&mut self, name: &str, revision: u64, mesh: &Mesh) {
        if self.mesh.0 != name || self.mesh.1 != revision {
            self.mesh = (name.to_owned(), revision);
            self.lines = lines(mesh);
        }
    }

    pub fn lines(&self) -> &[[Vec2; 2]] {
        &self.lines
    }
}

/// Each one once, even if two triangles have it.
fn lines(mesh: &Mesh) -> Vec<[Vec2; 2]> {
    let mut known = HashSet::new();
    let sides = uv_triangles(mesh).flat_map(|UvTriangle([a, b, c])| [[a, b], [b, c], [c, a]]);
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
        let sides: HashSet<_> = lines(&mesh)
            .iter()
            .map(|line| format!("{line:?}"))
            .collect();
        assert_eq!(lines(&mesh).len(), sides.len());
        assert!(sides.len() < mesh.indices().len());
        let mut known = UvLines::default();
        known.follow("a", 1, &mesh);
        assert_eq!(known.lines().len(), sides.len());
    }
}
