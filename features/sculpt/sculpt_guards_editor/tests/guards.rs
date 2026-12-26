use edit_mesh_types::{Domain, EditMesh, names};
use glam::Vec3;
use mesh_testing::{ball, grid, mesh};
use sculpt_guards_editor::guards;
use sculpt_types::{Free, GuardInput, SculptSurface};

/// What a guard leaves to a stroke that starts at the first face, seen from above.
///
/// # Arguments
///
/// * `id` - The guard, without the name of the feature.
/// * `mesh` - The mesh.
/// * `value` - The number of the guard.
fn free(id: &str, mesh: &EditMesh, value: f32) -> Free {
    let id = format!("sculpt.{id}");
    let guard = guards().find(|guard| guard.id == id).unwrap();
    (guard.effect)(&GuardInput {
        surface: &SculptSurface::new(mesh),
        face: 0,
        view: Vec3::Y,
        value,
    })
}

/// The same, for a guard that looks at vertices.
///
/// # Arguments
///
/// * `id` - The guard, without the name of the feature.
/// * `mesh` - The mesh.
/// * `value` - The number of the guard.
fn free_vertices(id: &str, mesh: &EditMesh, value: f32) -> Vec<f32> {
    match free(id, mesh, value) {
        Free::Vertices(free) => free,
        Free::Faces(_) => panic!("{id} looks at faces"),
    }
}

/// Flat ground whose left half is in the group 1.
fn halves() -> EditMesh {
    let mut mesh = grid(8);
    let faces = 0..mesh.count(Domain::Face) as u32;
    let groups = faces.map(|face| i32::from(mesh.face_center(face).x < 4.0));
    let groups = groups.collect();
    mesh.set_values::<i32>(Domain::Face, names::GROUP, groups)
        .unwrap();
    mesh
}

#[test]
fn only_the_group_of_the_start_is_free() {
    let mesh = halves();
    let faces = 0..mesh.count(Domain::Face) as u32;
    let is_left = |face: u32| mesh.face_center(face).x < 4.0;
    let same = faces.map(|face| is_left(face) == is_left(0)).collect();
    assert_eq!(free("same_group", &mesh, 0.0), Free::Faces(same));
}

#[test]
fn only_the_part_of_the_start_is_free() {
    let corners = [0.0, 5.0].map(|x| {
        let place = |[u, v]: [f32; 2]| [x + u, 0.0, v];
        [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]].map(place)
    });
    let mesh = mesh(corners.as_flattened(), &[&[0, 1, 2, 3], &[4, 5, 6, 7]], &[]);
    let expected = Free::Faces(vec![true, false]);
    assert_eq!(free("same_part", &mesh, 0.0), expected);
}

#[test]
fn a_border_is_kept_over_several_edges() {
    let mesh = halves();
    for steps in [1.0, 3.0] {
        let borders = free_vertices("mesh_borders", &mesh, steps);
        let groups = free_vertices("group_borders", &mesh, steps);
        for ((place, border), group) in mesh.positions().iter().zip(borders).zip(groups) {
            let sides = [place.x, 8.0 - place.x, place.z, 8.0 - place.z];
            let nearest = sides.into_iter().fold(f32::INFINITY, f32::min);
            assert_eq!(border, (nearest / steps).min(1.0), "{place}");
            let expected = ((place.x - 4.0).abs() / steps).min(1.0);
            assert_eq!(group, expected, "{place}");
        }
    }
}

#[test]
fn hollows_and_bumps_are_opposite() {
    let mut mesh = grid(8);
    let is_middle = |place: &Vec3| place.with_y(0.0).distance(Vec3::new(4.0, 0.0, 4.0)) < 0.1;
    let index = mesh.positions().iter().position(is_middle).unwrap();
    let vertex = |id: &str, mesh: &EditMesh| free_vertices(id, mesh, 0.0)[index];
    mesh.positions_mut()[index].y = 1.0;
    assert!(vertex("bumps", &mesh) <= 0.0 && vertex("hollows", &mesh) >= 1.0);
    mesh.positions_mut()[index].y = -1.0;
    assert!(vertex("bumps", &mesh) >= 1.0 && vertex("hollows", &mesh) <= 0.0);
}

#[test]
fn what_looks_elsewhere_is_kept() {
    let mesh = ball(24);
    for (id, way) in [("same_side", mesh.face_normal(0)), ("to_user", Vec3::Y)] {
        let free = free_vertices(id, &mesh, 60.0);
        for (place, free) in mesh.positions().iter().zip(free) {
            let angle = place.angle_between(way).to_degrees();
            assert!(angle > 58.0 || free == 1.0, "{id}: {angle}, {free}");
            assert!(angle < 77.0 || free == 0.0, "{id}: {angle}, {free}");
        }
    }
}
