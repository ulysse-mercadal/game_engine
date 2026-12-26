//! What the user sees around objects.

use crate::state::Edited;
use edit_mesh_types::{Domain, EditMesh};
use editor_api::Lens;
use glam::{Affine3A, Vec3};
use modeling_types::ModifiedMeshes;
use scene_editor_types::{Projection, ToolContext};

/// Where the user looks from, in the world. `None` without perspective.
///
/// # Arguments
///
/// * `projection` - How the view shows the world.
pub fn eye(projection: &Projection) -> Option<Vec3> {
    let eye = projection.eye();
    matches!(eye.lens, Lens::Perspective { .. }).then(|| eye.place.translation.into())
}

/// The direction that the user looks to in the middle of the view, in the world.
///
/// # Arguments
///
/// * `projection` - How the view shows the world.
pub fn sight(projection: &Projection) -> Vec3 {
    projection.eye().place.transform_vector3(Vec3::NEG_Z)
}

/// The lines around the selected objects as the user sees them, but not those of the last one, in
/// the mesh of the last one. Objects have their modifiers.
///
/// # Arguments
///
/// * `ctx` - Where the user works.
/// * `place` - Where the last selected object is.
pub fn outlines(ctx: &ToolContext, place: &Affine3A) -> Vec<[Vec3; 2]> {
    let main = ctx.selection.main();
    let others = ctx.selection.entities().iter();
    let others = others.filter(|object| Some(**object) != main);
    let mut lines = Vec::new();
    for object in others {
        let Some(edited) = Edited::of(ctx.world, *object) else {
            continue;
        };
        let modified = ctx.world.resource::<ModifiedMeshes>();
        let modified = modified.and_then(|meshes| Some(meshes.0.get(object)?.mesh.clone()));
        let mesh = modified.unwrap_or(edited.mesh);
        let to_object = edited.place.inverse();
        let eye = eye(ctx.projection).map(|eye| to_object.transform_point3(eye));
        let direction = to_object.transform_vector3(sight(ctx.projection));
        let to_mesh = place.inverse() * edited.place;
        lines.extend(placed(outline(&mesh, eye, direction), to_mesh));
    }
    lines
}

/// Lines around an object, in another place. They still turn the same way when that place mirrors them,
/// for the lines around several objects to add up.
///
/// # Arguments
///
/// * `lines` - The lines.
/// * `place` - What moves them.
fn placed(lines: Vec<[Vec3; 2]>, place: Affine3A) -> impl Iterator<Item = [Vec3; 2]> {
    let is_mirrored = place.matrix3.determinant() < 0.0;
    lines.into_iter().map(move |ends| {
        let [a, b] = ends.map(|end| place.transform_point3(end));
        if is_mirrored { [b, a] } else { [a, b] }
    })
}

/// The edges between what the user sees of a mesh and what they do not see, and those of its borders.
/// They all go around the faces the same way, once for each layer of the surface that ends there.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `eye` - Where the user looks from, with perspective.
/// * `direction` - Where they look, without perspective.
fn outline(mesh: &EditMesh, eye: Option<Vec3>, direction: Vec3) -> Vec<[Vec3; 2]> {
    let mut turns = vec![0_i32; mesh.count(Domain::Edge)];
    for (index, face) in (0..).zip(mesh.faces()) {
        let way = eye.map_or(direction, |eye| mesh.face_center(index) - eye);
        let is_seen = mesh.face_area_normal(index).dot(way) < 0.0;
        for (vertex, edge) in face.vertices().zip(face.edges()) {
            let is_forwards = mesh.edges()[edge as usize][0] == vertex;
            turns[edge as usize] += if is_forwards == is_seen { 1 } else { -1 };
        }
    }
    let lines = mesh.edges().iter().zip(turns).flat_map(|(ends, turns)| {
        let [a, b] = ends.map(|end| mesh.position(end));
        let line = if turns > 0 { [a, b] } else { [b, a] };
        (0..turns.abs()).map(move |_| line)
    });
    lines.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mesh_testing::{cube, grid};

    #[test]
    fn a_cube_has_a_square_around_it() {
        let front = outline(&cube(), None, Vec3::NEG_Z);
        assert_eq!(front.len(), 8);
        let eye = Some(Vec3::Z * 5.0);
        let seen = outline(&cube(), eye, Vec3::NEG_Z);
        assert_eq!(seen.len(), 8);
        assert!(seen.iter().flatten().all(|end| end.z == 1.0));
        let corner = outline(&cube(), Some(Vec3::splat(5.0)), Vec3::NEG_ONE);
        assert_eq!(corner.len(), 12);
    }

    #[test]
    fn a_mirrored_object_has_lines_that_turn_the_same_way() {
        let area = |scale: Vec3| -> f32 {
            let lines = outline(&cube(), Some(Vec3::Z * 5.0), Vec3::NEG_Z);
            let lines = placed(lines, Affine3A::from_scale(scale));
            lines.map(|[a, b]| a.cross(b).z).sum()
        };
        assert_eq!(area(Vec3::ONE).abs(), 16.0);
        assert_eq!(area(Vec3::new(-1.0, 1.0, 1.0)), area(Vec3::ONE));
    }

    #[test]
    fn a_sheet_has_its_borders() {
        assert_eq!(outline(&grid(3), None, Vec3::NEG_Y).len(), 12);
    }
}
