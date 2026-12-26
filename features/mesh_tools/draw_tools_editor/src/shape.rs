use edit_mesh_types::EditMesh;
use editor_api::WorldView;
use glam::{Affine3A, Vec3};
use modeling_editor_types::{ShapeToDraw, apply_operation, find_operation};

/// The edges of a shape before it is there, to show it while the user draws.
#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    /// In a box of one meter around the origin.
    pub edges: Vec<[Vec3; 2]>,
    /// From the shape as its operation adds it to this box.
    pub to_box: Affine3A,
    /// It has no height.
    pub is_flat: bool,
}

impl Outline {
    /// The outline of a shape. `None` if its plugin is gone, or if it adds nothing.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene, which has the operations.
    /// * `shape` - The shape.
    pub fn of(world: WorldView, shape: &ShapeToDraw) -> Option<Self> {
        let operation = find_operation(world, shape.kind)?;
        let empty = EditMesh::default();
        let mesh = apply_operation(&operation, &shape.settings, &empty, None).ok()?;
        Self::new(&mesh)
    }

    /// The outline of a mesh. `None` if it has no size.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    fn new(mesh: &EditMesh) -> Option<Self> {
        const FLATTEST: f32 = 1e-5;
        let places = mesh.positions().iter().copied();
        let ends = places.map(|place| (place, place));
        let (low, high) = ends.reduce(|(low, high), (a, b)| (low.min(a), high.max(b)))?;
        let size = high - low;
        if !(size.max_element() > FLATTEST && size.is_finite()) {
            return None;
        }
        let grown = Vec3::select(size.cmpgt(Vec3::splat(FLATTEST)), size.recip(), Vec3::ONE);
        let to_box = Affine3A::from_scale(grown) * Affine3A::from_translation(-low.midpoint(high));
        let in_box = |vertex: u32| to_box.transform_point3(mesh.position(vertex));
        Some(Self {
            edges: mesh.edges().iter().map(|ends| ends.map(in_box)).collect(),
            to_box,
            is_flat: size.y <= FLATTEST,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shape_is_made_to_fit_a_box_of_a_meter() {
        let corners = [(0.0, 0.0), (4.0, 0.0), (4.0, 2.0), (0.0, 2.0)];
        let corners = corners.map(|(x, z)| Vec3::new(x, 1.0, z));
        let flat = EditMesh::new(corners.to_vec(), &[vec![0, 1, 2, 3]], &[]).unwrap();
        let outline = Outline::new(&flat).unwrap();
        assert!(outline.is_flat);
        assert_eq!(outline.edges.len(), 4);
        for place in outline.edges.iter().flatten() {
            assert_eq!(place.abs(), Vec3::new(0.5, 0.0, 0.5));
        }
        assert_eq!(Outline::new(&EditMesh::default()), None);
    }
}
