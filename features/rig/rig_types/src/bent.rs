use edit_mesh_types::EditMesh;
use glam::Affine3A;
use skeleton_types::Influence;
use std::collections::HashMap;

/// A mesh that the user edits, as its bones bend it. The normals do not matter.
///
/// # Arguments
///
/// * `mesh` - The mesh as it was made, with its weights.
/// * `moves` - Those of the bones, by name, in the space of the mesh.
pub fn bend(mesh: &EditMesh, moves: &HashMap<String, Affine3A>) -> EditMesh {
    let weights = mesh.weights();
    let groups = weights.groups().iter().map(|name| moves.get(name).copied());
    let groups: Vec<_> = groups.collect();
    let moves: Vec<_> = groups.iter().map(|it| it.unwrap_or_default()).collect();
    let mut bent = mesh.clone();
    for (vertex, place) in (0..).zip(bent.positions_mut()) {
        let pulls = weights.of(vertex).iter();
        let pulls = pulls.filter(|weight| groups[weight.group as usize].is_some());
        let influence = Influence::new(pulls.map(|weight| (weight.group, weight.value)));
        *place = influence.blend(&moves).transform_point3(*place);
    }
    bent
}

#[cfg(test)]
mod tests {
    use super::*;
    use edit_mesh_types::{Domain, Weight, Weights};
    use glam::Vec3;
    use mesh_testing::cube;

    #[test]
    fn only_bones_move_vertices() {
        let mut mesh = cube();
        let groups = ["bone", "other"].map(str::to_owned).to_vec();
        let mut vertices = vec![Vec::new(); mesh.count(Domain::Vertex)];
        vertices[0] = [0, 1].map(|group| Weight { group, value: 0.5 }).to_vec();
        vertices[1] = vec![Weight {
            group: 1,
            value: 1.0,
        }];
        mesh.set_weights(Weights::new(groups, vertices).unwrap())
            .unwrap();
        let moves = [("bone".to_owned(), Affine3A::from_translation(Vec3::X))];
        let bent = bend(&mesh, &moves.into());
        assert_eq!(bent.position(0), mesh.position(0) + Vec3::X);
        assert_eq!(bent.position(1), mesh.position(1));
    }
}
