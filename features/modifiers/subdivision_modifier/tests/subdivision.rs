use edit_mesh_types::{Domain, EditMesh, names};
use glam::{Vec2, Vec3};
use mesh_testing::{assert_ball, cube, grid, volume};
use modeling_types::{Modifier, Places};
use subdivision_modifier::Subdivision;

/// The mesh once it is subdivided.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `levels` - How many times to do it.
/// * `is_simple` - Whether vertices stay where they are.
fn subdivided(mesh: &EditMesh, levels: u32, is_simple: bool) -> EditMesh {
    let modifier = Subdivision { levels, is_simple };
    modifier.apply(mesh, &Places::default()).unwrap()
}

/// These are the known values for a cube from -1 to 1.
#[test]
fn a_cube_becomes_a_ball() {
    assert_eq!(subdivided(&cube(), 0, false), cube());
    for levels in 1..5 {
        let ball = subdivided(&cube(), levels, false);
        assert_ball(&ball);
        assert_eq!(ball.count(Domain::Face), 6 * 4_usize.pow(levels));
    }
    let once = subdivided(&cube(), 1, false);
    assert!(once.position(7).distance(Vec3::splat(5.0 / 9.0)) < 1e-5);
    let edge = once.position(8).abs();
    assert!((edge.max_element() - 0.75).abs() < 1e-5, "{edge}");
}

#[test]
fn simple_cuts_keep_the_shape() {
    let cut = subdivided(&cube(), 2, true);
    assert_ball(&cut);
    assert!((volume(&cut) - 8.0).abs() < 1e-3);
}

#[test]
fn creases_keep_edges_sharp() {
    let mut mesh = cube();
    mesh.values_mut::<f32>(Domain::Edge, names::CREASE)
        .fill(1.0);
    assert!((volume(&subdivided(&mesh, 3, false)) - 8.0).abs() < 1e-3);
    mesh.values_mut::<f32>(Domain::Edge, names::CREASE)
        .fill(0.5);
    let half = volume(&subdivided(&mesh, 3, false));
    assert!(half < 8.0 && half > volume(&subdivided(&cube(), 3, false)));
}

#[test]
fn creases_keep_vertices_in_place() {
    let mut mesh = cube();
    mesh.values_mut::<f32>(Domain::Vertex, names::CREASE)[7] = 1.0;
    let sharp = subdivided(&mesh, 3, false);
    assert_eq!(sharp.position(7), Vec3::ONE);
    assert_eq!(sharp.position(0), subdivided(&cube(), 3, false).position(0));
    assert_ball(&sharp);
    mesh.values_mut::<f32>(Domain::Vertex, names::CREASE)[7] = 0.5;
    let half = subdivided(&mesh, 3, false).position(7).length();
    let round = subdivided(&cube(), 3, false).position(7).length();
    assert!(half > round && half < Vec3::ONE.length());
}

#[test]
fn flat_meshes_keep_their_texture() {
    let mesh = subdivided(&grid(3), 2, true);
    for corner in 0..mesh.count(Domain::Corner) as u32 {
        let position = mesh.position(mesh.corner_vertex(corner));
        let uv: Vec2 = mesh.value(Domain::Corner, names::UV, corner);
        assert!(uv.distance(Vec2::new(position.x, position.z)) < 1e-5);
    }
    let smooth = subdivided(&grid(3), 2, false);
    assert!(smooth.positions().iter().all(|it| it.y == 0.0));
}

#[test]
fn too_many_levels_are_refused() {
    let modifier = Subdivision {
        levels: 40,
        is_simple: false,
    };
    assert!(modifier.apply(&cube(), &Places::default()).is_err());
}

#[test]
fn too_many_levels_of_loose_edges_are_refused() {
    let refuses = |edges: u32, levels: u32| {
        let places = (0..edges * 2).map(|index| Vec3::X * index as f32);
        let edges = (0..edges).map(|edge| [edge * 2, edge * 2 + 1]);
        let mesh = EditMesh::new(places.collect(), &[], &edges.collect::<Vec<_>>()).unwrap();
        let modifier = Subdivision {
            levels,
            is_simple: false,
        };
        modifier.apply(&mesh, &Places::default()).is_err()
    };
    assert!(refuses(1, 13));
    assert!(refuses(1000, 12));
    assert!(!refuses(1, 3));
}
