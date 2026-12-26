use edit_mesh_types::{Domain, EditMesh, names};
use glam::Vec3;
use mesh_operations::{Move, PushAlongNormals, Rotate, Spread, Symmetry};
use mesh_testing::cube;
use mesh_tools_types::{Fade, Selection};
use modeling_types::Operation;

/// A cube with a few selected vertices.
///
/// # Arguments
///
/// * `is_selected` - Whether the vertex at a place is.
fn selecting(is_selected: impl Fn(Vec3) -> bool) -> EditMesh {
    let mut mesh = cube();
    let places = mesh.positions().to_vec();
    let vertices = |vertex: u32| is_selected(places[vertex as usize]);
    Selection::of_elements(&mesh, Domain::Vertex, vertices).write(&mut mesh);
    mesh
}

/// Across the plane of an axis.
fn across_x() -> Symmetry {
    Symmetry {
        x: true,
        ..Symmetry::default()
    }
}

/// Fails if a vertex is not at the opposite place of another one.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn assert_even(mesh: &EditMesh) {
    let mirror = Vec3::new(-1.0, 1.0, 1.0);
    for place in mesh.positions() {
        let mut others = mesh.positions().iter();
        let is_there = others.any(|other| other.distance(*place * mirror) < 1e-4);
        assert!(is_there, "nothing across from {place}");
    }
}

#[test]
fn the_other_side_goes_the_opposite_way() {
    for side in [1.0, -1.0] {
        let mesh = selecting(|place| place.x * side > 0.0 && place.y > 0.0 && place.z > 0.0);
        let offset = Vec3::new(0.5 * side, 0.25, 0.0);
        let one = Move {
            offset,
            symmetry: across_x(),
            ..Move::default()
        };
        let moved = one.apply(&mesh).unwrap();
        let changed = mesh.positions().iter().zip(moved.positions());
        assert_eq!(changed.filter(|(old, new)| old != new).count(), 2);
        assert!(
            moved
                .positions()
                .contains(&(Vec3::ONE + Vec3::new(0.5, 0.25, 0.0)))
        );
        assert_even(&moved);
    }
}

#[test]
fn both_sides_can_be_selected() {
    let mesh = selecting(|place| place.y > 0.0);
    let one = Move {
        offset: Vec3::X * 0.5,
        symmetry: across_x(),
        ..Move::default()
    };
    assert_even(&one.apply(&mesh).unwrap());
    let turn = Rotate {
        angle: 0.3,
        axis: Vec3::Z,
        center: Vec3::Y,
        symmetry: across_x(),
        ..Rotate::default()
    };
    assert_even(&turn.apply(&mesh).unwrap());
}

#[test]
fn several_planes_make_every_corner_follow() {
    let mesh = selecting(|place| place == Vec3::ONE);
    let push = PushAlongNormals {
        distance: 0.5,
        symmetry: Symmetry {
            y: true,
            z: true,
            ..across_x()
        },
        ..PushAlongNormals::default()
    };
    let pushed = push.apply(&mesh).unwrap();
    let corner = pushed.positions().iter().map(|place| place.abs());
    let all: Vec<_> = corner.collect();
    assert!(all.iter().all(|place| place.distance(all[0]) < 1e-5));
    assert!(all[0].x > 1.0);
}

#[test]
fn vertices_do_not_go_across_the_plane() {
    let mesh = selecting(|place| place.x > 0.0);
    let go_far = |stays_on_side| {
        let symmetry = Symmetry {
            stays_on_side,
            ..across_x()
        };
        let offset = Vec3::X * -3.0;
        let far = Move {
            offset,
            symmetry,
            ..Move::default()
        };
        let moved = far.apply(&mesh).unwrap();
        moved
            .positions()
            .iter()
            .map(|place| place.x.abs())
            .sum::<f32>()
    };
    assert_eq!(go_far(true), 0.0);
    assert_eq!(go_far(false), 16.0);
}

#[test]
fn what_is_around_follows_on_both_sides() {
    let mesh = selecting(|place| place == Vec3::ONE);
    for fade in [Fade::Smooth, Fade::Linear, Fade::Constant] {
        let one = Move {
            offset: Vec3::Y,
            spread: Spread {
                radius: 2.5,
                fade,
                ..Spread::default()
            },
            symmetry: across_x(),
            ..Move::default()
        };
        let moved = one.apply(&mesh).unwrap();
        assert_even(&moved);
        let below = |place: &&Vec3| place.y > -1.0 && place.y < 0.9;
        let below = moved.positions().iter().filter(below).count();
        assert!(below > 0, "{fade:?}");
    }
}

#[test]
fn what_follows_merges_too() {
    let mesh = selecting(|place| place == Vec3::ONE);
    let one = Move {
        offset: Vec3::Z * -2.0,
        merge_closer_than: 0.01,
        symmetry: across_x(),
        ..Move::default()
    };
    let moved = one.apply(&mesh).unwrap();
    assert_eq!(moved.count(Domain::Vertex), 6);
    assert_even(&moved);
}

#[test]
fn hidden_vertices_do_not_follow() {
    let mut mesh = selecting(|place| place.x > 0.0);
    let places = mesh.positions().to_vec();
    let hidden = mesh.values_mut::<bool>(Domain::Vertex, names::HIDDEN);
    let hidden = hidden.iter_mut().zip(&places);
    hidden.for_each(|(is_hidden, place)| *is_hidden = place.x < 0.0);
    let one = Move {
        offset: Vec3::Y,
        symmetry: across_x(),
        ..Move::default()
    };
    let moved = one.apply(&mesh).unwrap();
    let changed = places.iter().zip(moved.positions());
    let changed = changed.filter(|(old, new)| old != new);
    assert!(changed.clone().all(|(old, _)| old.x > 0.0));
    assert_eq!(changed.count(), 4);
}

/// Each selected vertex leads, whatever side it is on.
#[test]
fn vertices_of_both_sides_lead_at_once() {
    let right = Vec3::ONE;
    let left = Vec3::new(-1.0, -1.0, 1.0);
    let mesh = selecting(|place| place == right || place == left);
    let one = Move {
        offset: Vec3::new(0.0, 0.0, 0.5),
        symmetry: across_x(),
        ..Move::default()
    };
    let moved = one.apply(&mesh).unwrap();
    assert_even(&moved);
    let high = moved.positions().iter().filter(|place| place.z == 1.5);
    assert_eq!(high.count(), 4);
}

#[test]
fn one_corner_leads_the_three_others() {
    let mut mesh = selecting(|place| place.y > 0.0 && place.x * place.z < 0.0);
    let mut places = mesh.positions_mut().iter_mut();
    let almost_even = places.find(|place| place.x < 0.0 && place.y > 0.0 && place.z > 0.0);
    almost_even.unwrap().x -= 3e-5;
    let one = Move {
        offset: Vec3::new(0.5, 0.25, 0.125),
        symmetry: Symmetry {
            z: true,
            ..across_x()
        },
        ..Move::default()
    };
    let moved = one.apply(&mesh).unwrap();
    let top = moved.positions().iter().filter(|place| place.y > 0.0);
    let top: Vec<_> = top.map(|place| place.abs()).collect();
    assert_eq!(top.len(), 4);
    assert!(top.iter().all(|place| place.distance(top[0]) < 1e-4));
}

#[test]
fn a_selected_vertex_leads_what_only_follows() {
    let left = Vec3::new(-1.0, 1.0, 1.0);
    let far = Vec3::new(1.0, -1.0, -1.0);
    let mesh = selecting(|place| place == left || place == far);
    let offset = Vec3::Y * 0.5;
    let one = Move {
        offset,
        spread: Spread {
            radius: 2.5,
            fade: Fade::Linear,
            ..Spread::default()
        },
        symmetry: across_x(),
        ..Move::default()
    };
    let moved = one.apply(&mesh).unwrap();
    for (old, new) in mesh.positions().iter().zip(moved.positions()) {
        if [left, far].contains(old) {
            assert!(new.distance(*old + offset) < 1e-5, "{old} {new}");
        }
    }
    assert_even(&moved);
}

#[test]
fn vertices_at_the_same_place_all_stay_on_the_plane() {
    let mut half = selecting(|_| true);
    for place in half.positions_mut() {
        place.x = place.x.max(0.0);
    }
    let two = half.joined(&half, glam::Affine3A::IDENTITY);
    let one = Move {
        offset: Vec3::X * 0.5,
        symmetry: across_x(),
        ..Move::default()
    };
    let moved = one.apply(&two).unwrap();
    let on_plane = moved.positions().iter().filter(|place| place.x == 0.0);
    assert_eq!(on_plane.count(), 8);
}
