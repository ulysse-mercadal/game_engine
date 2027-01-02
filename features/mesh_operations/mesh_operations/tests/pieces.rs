//! What turns or grows each piece of the selection around its own middle.

use edit_mesh_types::{Domain, EditMesh};
use glam::{Affine3A, Mat3, Vec3};
use mesh_operations::{Resize, Rotate, SetNormals, Spread, Symmetry};
use mesh_testing::{all, assert_closed, cube, select, volume};
use mesh_tools_types::{Fade, Selection};
use modeling_types::Operation;
use std::f32::consts::FRAC_PI_2;

/// A cube from -1 to 1, with two opposite edges that are selected. They go along Z.
fn two_edges() -> EditMesh {
    let mut mesh = cube();
    let places = mesh.positions().to_vec();
    let is_selected = |vertex: u32| is_in_an_edge(places[vertex as usize]);
    Selection::of_elements(&mesh, Domain::Vertex, is_selected).write(&mut mesh);
    mesh
}

/// Whether a corner of the cube is in one of these edges.
///
/// # Arguments
///
/// * `corner` - The corner.
fn is_in_an_edge(corner: Vec3) -> bool {
    corner.x * corner.y > 0.0
}

/// Fails if a corner is not where it has to go.
///
/// # Arguments
///
/// * `before` - The mesh.
/// * `after` - The same one, changed.
/// * `expected` - Gives the new place of a corner, from the old one.
fn assert_places(before: &EditMesh, after: &EditMesh, expected: impl Fn(Vec3) -> Vec3) {
    for (old, new) in before.positions().iter().zip(after.positions()) {
        let expected = expected(*old);
        assert!(new.distance(expected) < 1e-4, "{old}: {new}, {expected}");
    }
}

/// The middle of the edge of a corner.
///
/// # Arguments
///
/// * `corner` - The corner.
fn middle(corner: Vec3) -> Vec3 {
    corner.with_z(0.0)
}

#[test]
fn each_piece_grows_from_its_own_middle() {
    let mesh = two_edges();
    let grow = Resize {
        factors: Mat3::from_diagonal(Vec3::splat(3.0)),
        center: Vec3::splat(10.0),
        is_each_alone: true,
        ..Resize::default()
    };
    assert_places(&mesh, &grow.apply(&mesh).unwrap(), |corner| {
        let factor = if is_in_an_edge(corner) { 3.0 } else { 1.0 };
        corner * Vec3::new(1.0, 1.0, factor)
    });
}

/// The normals that the user chose turn with the faces, so the mesh takes another way.
#[test]
fn each_piece_turns_around_its_own_middle_with_or_without_normals() {
    let plain = two_edges();
    let chosen = SetNormals { direction: Vec3::Y };
    let chosen = chosen.apply(&all(cube())).unwrap();
    let mut chosen = chosen.clone();
    Selection::of(&plain).write(&mut chosen);
    let turn = Rotate {
        angle: FRAC_PI_2,
        axis: Vec3::Y,
        center: Vec3::splat(10.0),
        is_each_alone: true,
        ..Rotate::default()
    };
    for mesh in [plain, chosen] {
        assert_places(
            &mesh,
            &turn.apply(&mesh).unwrap(),
            |corner| match is_in_an_edge(corner) {
                true => middle(corner) + Vec3::X * corner.z,
                false => corner,
            },
        );
    }
}

/// What is around follows the closest piece by a part, and the pieces go all the way.
#[test]
fn what_is_around_follows_the_closest_piece() {
    let mesh = two_edges();
    let grow = Resize {
        factors: Mat3::from_diagonal(Vec3::splat(2.0)),
        is_each_alone: true,
        spread: Spread {
            radius: 4.0,
            fade: Fade::Linear,
            ..Spread::default()
        },
        ..Resize::default()
    };
    let after = grow.apply(&mesh).unwrap();
    for (old, new) in mesh.positions().iter().zip(after.positions()) {
        if is_in_an_edge(*old) {
            assert!(new.distance(*old * Vec3::new(1.0, 1.0, 2.0)) < 1e-4);
        } else {
            assert!(new.z.abs() > 1.4 && new.z.abs() < 1.6, "{old}: {new}");
        }
    }
}

/// One end of each edge goes on a corner that stays, and becomes one with it.
#[test]
fn the_pieces_merge_with_what_they_reach() {
    let lean = Resize {
        factors: Mat3::from_cols(Vec3::X, Vec3::Y, Vec3::new(-2.0, 0.0, 1.0)),
        is_each_alone: true,
        merge_closer_than: 0.01,
        ..Resize::default()
    };
    let after = lean.apply(&two_edges()).unwrap();
    assert_eq!(after.count(Domain::Vertex), 6);
}

#[test]
fn nothing_turns_without_a_selection() {
    let turn = Rotate {
        is_each_alone: true,
        ..Rotate::default()
    };
    assert!(turn.apply(&cube()).is_err());
}

/// As `S`, `X`, `-1` does.
#[test]
fn what_goes_through_its_center_looks_outside() {
    let two = cube().joined(&cube(), Affine3A::from_translation(Vec3::X * 4.0));
    for (factors, is_each_alone) in [
        (Vec3::new(-1.0, 1.0, 1.0), false),
        (Vec3::new(1.0, -2.0, 1.0), true),
        (Vec3::splat(-1.0), true),
    ] {
        let resize = Resize {
            factors: Mat3::from_diagonal(factors),
            is_each_alone,
            ..Resize::default()
        };
        let size = 16.0 * factors.element_product().abs();
        let whole = resize.apply(&all(two.clone())).unwrap();
        assert_closed(&whole);
        assert!((volume(&whole) - size).abs() < 1e-3);
        let one = select(two.clone(), Domain::Vertex, |vertex| vertex < 8);
        let one = resize.apply(&one).unwrap();
        assert!((volume(&one) - 8.0 - size / 2.0).abs() < 1e-3);
    }
}

/// The other side follows through the same mirror.
#[test]
fn the_other_side_looks_outside_too() {
    let mut two = cube().joined(&cube(), Affine3A::from_translation(Vec3::X * 4.0));
    let places = two.positions_mut().iter_mut();
    places.for_each(|place| place.x -= 2.0);
    let resize = Resize {
        factors: Mat3::from_diagonal(Vec3::new(1.0, -1.0, 1.0)),
        symmetry: Symmetry {
            x: true,
            ..Symmetry::default()
        },
        ..Resize::default()
    };
    let one = select(two, Domain::Vertex, |vertex| vertex < 8);
    let both = resize.apply(&one).unwrap();
    assert_closed(&both);
    assert!((volume(&both) - 16.0).abs() < 1e-3);
}
