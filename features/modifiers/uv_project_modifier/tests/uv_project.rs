use edit_mesh_types::{Domain, EditMesh, names};
use engine_api::ecs::Entity;
use glam::{Affine3A, Quat, Vec2, Vec3};
use mesh_testing::cube;
use modeling_types::{Modifier, Places};
use std::f32::consts::FRAC_PI_2;
use uv_project_modifier::UvProject;

const FRONT: Entity = Entity::new(1, 0);
const TOP: Entity = Entity::new(2, 0);

/// An object in front of a cube, and one above it.
fn places() -> Places {
    let above =
        Affine3A::from_rotation_translation(Quat::from_rotation_x(-FRAC_PI_2), Vec3::Y * 3.0);
    let places = Places::default().with(FRONT, Affine3A::from_translation(Vec3::Z * 3.0));
    places.with(TOP, above)
}

/// The texture coordinates of the corners of the faces that look somewhere, with their places.
///
/// # Arguments
///
/// * `project` - The settings.
/// * `normal` - Where the faces look.
fn seen(project: &UvProject, normal: Vec3) -> Vec<(Vec3, Vec2)> {
    let mesh: EditMesh = project.apply(&cube(), &places()).unwrap();
    let uvs = mesh.values::<Vec2>(Domain::Corner, names::UV).unwrap();
    let face = (0..6).find(|face| mesh.face_normal(*face).distance(normal) < 1e-5);
    let face = mesh.face(face.unwrap());
    let corners = face.vertices().zip(face.indices());
    corners
        .map(|(vertex, corner)| (mesh.position(vertex), uvs[corner as usize]))
        .collect()
}

#[test]
fn each_face_takes_the_object_that_it_looks_at() {
    let project = UvProject {
        projectors: vec![FRONT, TOP],
        size: Vec2::new(4.0, 2.0),
        ..UvProject::default()
    };
    for (place, uv) in seen(&project, Vec3::Z) {
        let expected = Vec2::new(0.5 + place.x / 4.0, 0.5 - place.y / 2.0);
        assert!(uv.distance(expected) < 1e-5, "{place} {uv}");
    }
    for (place, uv) in seen(&project, Vec3::Y) {
        let expected = Vec2::new(0.5 + place.x / 4.0, 0.5 + place.z / 2.0);
        assert!(uv.distance(expected) < 1e-5, "{place} {uv}");
    }
}

#[test]
fn an_angle_makes_the_image_larger_far_away() {
    let project = UvProject {
        projectors: vec![FRONT],
        angle: Some(FRAC_PI_2),
        ratio: 2.0,
        ..UvProject::default()
    };
    for (place, uv) in seen(&project, Vec3::Z) {
        let expected = Vec2::new(0.5 + place.x / 8.0, 0.5 - place.y / 4.0);
        assert!(uv.distance(expected) < 1e-5, "{place} {uv}");
    }
    let nobody = UvProject::default();
    assert_eq!(nobody.apply(&cube(), &places()).unwrap(), cube());
}
