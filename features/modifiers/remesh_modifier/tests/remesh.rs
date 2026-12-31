use edit_mesh_types::{Domain, EditMesh, Weights, names};
use glam::{Affine3A, Quat, Vec3, Vec4};
use mesh_testing::{assert_closed, ball, counts, cube, grid, volume};
use modeling_types::{Modifier, ModifierError, Places};
use remesh_modifier::{Remesh, Shape};

/// The mesh once the modifier is applied. It has to be closed.
///
/// # Arguments
///
/// * `remesh` - The settings.
/// * `mesh` - The mesh before.
fn apply(remesh: &Remesh, mesh: &EditMesh) -> EditMesh {
    let made = remesh.apply(mesh, &Places::default()).unwrap();
    assert_closed(&made);
    made
}

/// The settings of a shape.
///
/// # Arguments
///
/// * `shape` - The shape.
/// * `size` - The size of the cubes.
fn with(shape: Shape, size: f32) -> Remesh {
    Remesh {
        shape,
        size,
        ..Remesh::default()
    }
}

#[test]
fn blocks_fill_a_cube() {
    let blocks = apply(&with(Shape::Blocks, 0.5), &cube());
    assert_eq!(counts(&blocks), [98, 192, 96]);
    assert!((volume(&blocks) - 8.0).abs() < 1e-4);
    let flat = Remesh {
        flattens: Some(0.01),
        ..with(Shape::Blocks, 0.5)
    };
    assert_eq!(counts(&apply(&flat, &cube())), [8, 12, 6]);
}

#[test]
fn a_ball_stays_round() {
    let round = ball(48);
    for shape in [Shape::Smooth, Shape::Sharp] {
        let made = apply(&with(shape, 0.1), &round);
        for place in made.positions() {
            assert!((place.length() - 1.0).abs() < 0.02, "{shape:?} {place}");
        }
        assert!((volume(&made) - volume(&round)).abs() < 0.05);
    }
}

#[test]
fn only_a_sharp_shape_keeps_the_corners() {
    let turned = cube().placed(Affine3A::from_quat(Quat::from_rotation_y(0.4)));
    let corner = |shape| {
        let made = apply(&with(shape, 0.23), &turned);
        let corners = turned.positions().iter().map(|corner| {
            let places = made.positions().iter();
            places.fold(f32::MAX, |near, place| near.min(place.distance(*corner)))
        });
        corners.fold(0.0, f32::max)
    };
    assert!(corner(Shape::Sharp) < 0.05, "{}", corner(Shape::Sharp));
    assert!(corner(Shape::Smooth) > 0.06, "{}", corner(Shape::Smooth));
}

#[test]
fn a_mesh_with_a_hole_is_closed() {
    let mut open = ball(24);
    open = mesh_tools_types::keep_faces(&open, |face| face > 3);
    let made = apply(&with(Shape::Smooth, 0.15), &open);
    assert!((volume(&made) - 4.1).abs() < 0.2, "{}", volume(&made));
}

#[test]
fn small_parts_go_away_when_it_is_asked() {
    let away =
        Affine3A::from_scale_rotation_translation(Vec3::splat(0.2), Quat::IDENTITY, Vec3::X * 3.0);
    let both = cube().joined(&cube(), away);
    let all = apply(&with(Shape::Smooth, 0.1), &both);
    let one = Remesh {
        smallest_part: Some(0.1),
        ..with(Shape::Smooth, 0.1)
    };
    let one = apply(&one, &both);
    let right = |mesh: &EditMesh| {
        mesh.positions()
            .iter()
            .fold(0.0_f32, |far, it| far.max(it.x))
    };
    assert!(right(&all) > 3.0 && right(&one) < 1.1);
}

#[test]
fn weights_and_materials_stay() {
    let mut mesh = cube();
    mesh.set_materials(vec!["a".to_owned(), "b".to_owned()]);
    let top = (0..6).find(|face| mesh.face_normal(*face).y > 0.9).unwrap();
    mesh.values_mut::<i32>(Domain::Face, "material")[top as usize] = 1;
    let weights = mesh
        .positions()
        .iter()
        .map(|place| Some(place.x / 2.0 + 0.5));
    let weights = Weights::default().with_group("right", weights.collect::<Vec<_>>());
    mesh.set_weights(weights).unwrap();
    let made = apply(&with(Shape::Sharp, 0.25), &mesh);
    for face in 0..made.count(Domain::Face) as u32 {
        let is_top = made.face_normal(face).y > 0.9;
        assert_eq!(made.face_material(face), usize::from(is_top));
    }
    for vertex in 0..made.count(Domain::Vertex) as u32 {
        let expected = made.position(vertex).x / 2.0 + 0.5;
        let weight = made.weights().value(vertex, 0);
        assert!((weight - expected).abs() < 0.15, "{weight} {expected}");
    }
}

#[test]
fn what_cannot_be_made_is_refused_or_left() {
    let tiny = with(Shape::Smooth, 1e-4);
    assert!(tiny.apply(&cube(), &Places::default()).is_err());
    let nothing = with(Shape::Smooth, 0.0);
    assert!(nothing.apply(&cube(), &Places::default()).is_err());
    let dots = mesh_testing::mesh(&[[0.0; 3]], &[], &[]);
    assert_eq!(tiny.apply(&dots, &Places::default()).unwrap(), dots);
    let not_a_number = with(Shape::Smooth, f32::NAN);
    assert!(not_a_number.apply(&cube(), &Places::default()).is_err());
    let sheet = with(Shape::Smooth, 0.3).apply(&grid(2), &Places::default());
    assert_eq!(
        sheet.unwrap_err().to_string(),
        "the mesh has no volume of this size"
    );
    let slab = cube().placed(Affine3A::from_scale(Vec3::new(50.0, 0.05, 50.0)));
    let slab = with(Shape::Smooth, 0.066).apply(&slab, &Places::default());
    assert_eq!(slab.unwrap_err(), ModifierError::too_large());
}

#[test]
fn cells_that_touch_by_their_edges_stay_apart() {
    let cells = [
        [1, 0, 0],
        [2, 1, 0],
        [0, 0, 1],
        [1, 0, 1],
        [0, 1, 1],
        [1, 0, 2],
        [0, 1, 2],
        [1, 0, 3],
        [0, 1, 3],
        [1, 1, 3],
    ];
    let boxes = cells.map(|cell| {
        let place = Vec3::from_array(cell.map(|index| index as f32));
        Affine3A::from_scale_rotation_translation(Vec3::splat(0.5), Quat::IDENTITY, place)
    });
    let nothing = EditMesh::default();
    let mesh = boxes
        .iter()
        .fold(nothing, |mesh, place| mesh.joined(&cube(), *place));
    for shape in [Shape::Blocks, Shape::Smooth, Shape::Sharp] {
        apply(&with(shape, 1.0), &mesh);
    }
}

#[test]
fn rough_shapes_are_closed() {
    let mut seed = 5_u32;
    let mut noise = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 16) as f32 / 65_535.0 * 0.8 - 0.4
    };
    for _ in 0..60 {
        let mut rough = ball(16);
        let places = rough.positions_mut().iter_mut();
        places.for_each(|place| *place *= 1.0 + noise());
        apply(&with(Shape::Smooth, 0.1), &rough);
    }
}

#[test]
fn faces_that_look_the_wrong_way_still_make_a_volume() {
    let mut points = cube().positions().to_vec();
    points.push(Vec3::X * 1000.0);
    let faces = (0..6).map(|face| {
        let mut face: Vec<_> = cube().face(face).vertices().collect();
        if face[0] % 2 == 0 {
            face.reverse();
        }
        face
    });
    let turned = EditMesh::new(points, &faces.collect::<Vec<_>>(), &[[0, 8]]).unwrap();
    let made = apply(&with(Shape::Blocks, 0.5), &turned);
    assert!((volume(&made) - 8.0).abs() < 1e-3);
}

#[test]
fn a_face_can_be_a_single_point() {
    let mut pinched = cube();
    for vertex in [2, 3, 7] {
        pinched.positions_mut()[vertex] = Vec3::ONE;
    }
    for shape in [Shape::Blocks, Shape::Smooth, Shape::Sharp] {
        apply(&with(shape, 1.0), &pinched);
    }
}

#[test]
fn the_colors_of_corners_stay() {
    let red = Vec4::new(1.0, 0.0, 0.0, 1.0);
    let mut cube = cube();
    cube.values_mut::<Vec4>(Domain::Corner, names::COLOR)
        .fill(red);
    for shape in [Shape::Blocks, Shape::Smooth, Shape::Sharp] {
        let made = apply(&with(shape, 0.5), &cube);
        let paint = made.paint().unwrap();
        for corner in 0..made.count(Domain::Corner) as u32 {
            let color = paint.at(corner, made.corner_vertex(corner));
            assert!(color.distance(red) < 1e-4, "{shape:?} {color}");
        }
    }
}
