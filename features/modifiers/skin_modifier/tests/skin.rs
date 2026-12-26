use edit_mesh_types::{Domain, EditMesh, Topology, names};
use glam::Vec3;
use mesh_testing::{assert_ball, assert_closed, counts, mesh, volume};
use modeling_types::{Modifier, Places};
use skin_modifier::Skin;

/// The skin of a mesh. It has to be closed, and to look outside.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `radius` - The thickness of the skin.
fn skin(mesh: &EditMesh, radius: f32) -> EditMesh {
    let skin = Skin {
        radius,
        ..Skin::default()
    };
    let made = skin.apply(mesh, &Places::default()).unwrap();
    assert_closed(&made);
    assert!(volume(&made) > 0.0);
    let topology = Topology::new(&made);
    let mut vertices = 0..made.count(Domain::Vertex) as u32;
    assert!(vertices.all(|vertex| !topology.vertex_edges(vertex).is_empty()));
    made
}

/// Edges that go from the first vertex to all the others.
///
/// # Arguments
///
/// * `ends` - Where the others are, from the first one.
fn star(ends: &[[f32; 3]]) -> EditMesh {
    let points: Vec<_> = std::iter::once([0.0; 3])
        .chain(ends.iter().copied())
        .collect();
    let edges: Vec<_> = (1..points.len() as u32).map(|end| [0, end]).collect();
    mesh(&points, &[], &edges)
}

#[test]
fn a_vertex_and_an_edge_become_boxes() {
    let dot = skin(&mesh(&[[1.0, 2.0, 3.0]], &[], &[]), 0.5);
    assert_eq!(counts(&dot), [8, 12, 6]);
    assert!((volume(&dot) - 1.0).abs() < 1e-5);
    let edge = skin(&star(&[[2.0, 1.0, 0.5]]), 0.1);
    assert_eq!(counts(&edge), [8, 12, 6]);
    let length = Vec3::new(2.0, 1.0, 0.5).length();
    assert!((volume(&edge) - (length + 0.2) * 0.04).abs() < 1e-4);
}

#[test]
fn a_bend_keeps_its_width() {
    let points = [[0.0; 3], [2.0, 0.0, 0.0], [2.0, 3.0, 0.0]];
    let bent = skin(&mesh(&points, &[], &[[0, 1], [1, 2]]), 0.1);
    assert_eq!(counts(&bent), [12, 20, 10]);
    assert!(
        (volume(&bent) - 5.2 * 0.04).abs() < 1e-4,
        "{}",
        volume(&bent)
    );
}

#[test]
fn a_ring_of_edges_has_a_hole() {
    let points = [[0.0; 3], [2.0, 0.0, 0.0], [2.0, 2.0, 0.0], [0.0, 2.0, 0.0]];
    let ring = skin(&mesh(&points, &[&[0, 1, 2, 3]], &[]), 0.1);
    assert_eq!(counts(&ring), [16, 32, 16]);
    assert!((volume(&ring) - 8.0 * 0.04).abs() < 1e-4);
}

#[test]
fn branches_are_linked() {
    let cross = [
        [1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
    ];
    for ends in [
        &cross[..],
        &cross[..3],
        &[[1.0, 1.0, 0.0], [-1.0, 1.0, 0.0], [0.0, 1.0, 1.0]],
    ] {
        assert_ball(&skin(&star(ends), 0.1));
    }
}

#[test]
fn any_star_is_closed_and_has_all_its_limbs() {
    for seed in 0..400_u32 {
        let part = |step: u32| {
            let mixed = (seed * 97 + step + 1).wrapping_mul(2_654_435_761);
            (mixed >> 8 & 0xffff) as f32 / 65_535.0 * 2.0 - 1.0
        };
        let count = 2 + seed % 7;
        let ends: Vec<_> = (0..count)
            .map(|end| [0, 1, 2].map(|axis| part(end * 3 + axis)))
            .collect();
        let made = skin(&star(&ends), 0.02 + 0.3 * (seed % 5) as f32);
        for end in ends {
            let along = Vec3::from_array(end);
            let farthest = made.positions().iter().map(|it| it.dot(along.normalize()));
            assert!(farthest.fold(0.0, f32::max) > along.length(), "{seed}");
        }
    }
}

#[test]
fn limbs_that_are_on_each_other_stay_apart() {
    skin(
        &star(&[[1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0; 3]]),
        0.1,
    );
    skin(&star(&[[1.0, 0.0, 0.0], [2.0, 0.0, 0.0]]), 0.1);
}

#[test]
fn a_body_is_the_same_on_both_sides() {
    let points = [
        [0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 1.5, 0.1],
        [0.8, 1.1, 0.2],
        [-0.8, 1.1, 0.2],
        [0.4, -1.0, 0.0],
        [-0.4, -1.0, 0.0],
        [1.5, 0.6, 0.5],
        [-1.5, 0.6, 0.5],
    ];
    let edges = [
        [0, 1],
        [1, 2],
        [1, 3],
        [1, 4],
        [0, 5],
        [0, 6],
        [3, 7],
        [4, 8],
    ];
    let body = skin(&mesh(&points, &[], &edges), 0.1);
    assert_ball(&body);
    for place in body.positions() {
        let other = *place * Vec3::new(-1.0, 1.0, 1.0);
        assert!(
            body.positions().iter().any(|it| it.distance(other) < 1e-4),
            "{place}"
        );
    }
}

#[test]
fn each_vertex_has_its_thickness() {
    let mut line = star(&[[0.0, 2.0, 0.0]]);
    line.values_mut::<f32>(Domain::Vertex, names::THICKNESS)[1] = 3.0;
    let made = skin(&line, 0.1);
    let widest = |is_high: bool| {
        let places = made.positions().iter().filter(|it| (it.y > 1.0) == is_high);
        places.fold(0.0_f32, |widest, it| widest.max(it.x))
    };
    assert!((widest(false) - 0.1).abs() < 1e-5 && (widest(true) - 0.3).abs() < 1e-5);
}

#[test]
fn only_branches_are_smoothed() {
    let cross = star(&[[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]);
    let sharp = skin(&cross, 0.1);
    let round = Skin {
        radius: 0.1,
        branch_smoothing: 0.5,
        is_smooth: true,
    };
    let round = round.apply(&cross, &Places::default()).unwrap();
    assert!(sharp.has_same_faces(&round));
    let moved = sharp
        .positions()
        .iter()
        .zip(round.positions())
        .filter(|(a, b)| a != b);
    assert_eq!(moved.count(), 12);
    assert!(round.values::<bool>(Domain::Face, names::SMOOTH).unwrap()[0]);
}

#[test]
fn a_skin_has_no_loose_vertex() {
    let ends = [
        [-0.632, 0.447, -0.647],
        [0.088, 0.550, 0.850],
        [0.887, 0.212, -0.732],
    ];
    skin(&star(&ends), 0.05);
}

#[test]
fn settings_that_are_not_numbers_are_refused() {
    let skin = Skin {
        branch_smoothing: f32::NAN,
        ..Skin::default()
    };
    let line = star(&[[1.0, 0.0, 0.0]]);
    assert!(skin.apply(&line, &Places::default()).is_err());
}
