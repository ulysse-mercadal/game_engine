//! Objects that stay on the vertices of a mesh.

use bevy_reflect::Reflect;
use edit_mesh_types::EditMesh;
use engine_api::ecs::Component;
use glam::{Mat3, Quat, Vec3};
use scene_types::Transform;

/// Keeps an object on the surface of its parent, that has a mesh: it goes where vertices go when the
/// modifiers of this mesh change. What is inside of the object follows too.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "vertex_points.point")]
pub struct VertexPoint {
    /// The numbers of the vertices, in the mesh once its modifiers are applied. The object stays on the
    /// only one, or in the middle of them. It also turns like the first three ones.
    pub vertices: Vec<u32>,
}

impl VertexPoint {
    /// Where the object has to be, from its parent. `None` without vertices, or if the mesh does not
    /// have one of them.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The one of its parent.
    pub fn place(&self, mesh: &EditMesh) -> Option<Transform> {
        let positions = mesh.positions();
        let places = self
            .vertices
            .iter()
            .map(|vertex| positions.get(*vertex as usize).copied());
        let places = places.collect::<Option<Vec<_>>>()?;
        let count = places.len();
        (count > 0).then(|| Transform {
            translation: places.iter().sum::<Vec3>() / count as f32,
            rotation: turn(&places).unwrap_or_default(),
            ..Transform::default()
        })
    }
}

/// The turn of the triangle between the first three places. `None` if they are on a line.
///
/// # Arguments
///
/// * `places` - Any number of places.
fn turn(places: &[Vec3]) -> Option<Quat> {
    let [first, second, third, ..] = *places else {
        return None;
    };
    let along = (second - first).try_normalize()?;
    let up = along.cross(third - first).try_normalize()?;
    Some(Quat::from_mat3(&Mat3::from_cols(
        along,
        up,
        along.cross(up),
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mesh_testing::cube;

    #[test]
    fn a_point_moves_and_turns_with_its_vertices() {
        let mut mesh = cube();
        let one = VertexPoint { vertices: vec![0] };
        let three = VertexPoint {
            vertices: vec![0, 1, 2],
        };
        let start = three.place(&mesh).unwrap();
        assert_eq!(one.place(&mesh).unwrap().rotation, Quat::IDENTITY);
        let turn = Quat::from_rotation_z(0.8);
        let positions = mesh.positions_mut().iter_mut();
        positions.for_each(|place| *place = turn * *place);
        let now = three.place(&mesh).unwrap();
        assert!(now.translation.distance(turn * start.translation) < 1e-5);
        assert!(now.rotation.angle_between(turn * start.rotation) < 1e-3);
    }

    #[test]
    fn a_vertex_that_is_gone_is_told() {
        let lost = VertexPoint {
            vertices: vec![0, 8],
        };
        assert_eq!(lost.place(&cube()), None);
        assert_eq!(VertexPoint::default().place(&cube()), None);
    }
}
