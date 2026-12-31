//! Where light sees that a mesh looks, once the user chose it.

use edit_mesh_types::{Domain, EditMesh, Topology, names};
use glam::{Affine3A, Quat, Vec3};
use mesh_operations::*;
use mesh_testing::{all, ball, cube, grid, select};
use mesh_tools_types::{FaceStrength, FaceWeight, Selection};
use modeling_types::Operation;

/// The directions that light sees.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn seen(mesh: &EditMesh) -> Vec<Vec3> {
    mesh.corner_normals(&Topology::new(mesh))
}

/// Checks that light sees the same directions, or almost.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `expected` - The directions.
fn assert_seen(mesh: &EditMesh, expected: &[Vec3]) {
    let seen = seen(mesh);
    assert_eq!(seen.len(), expected.len());
    for (one, other) in seen.iter().zip(expected) {
        assert!(one.distance(*other) < 1e-4, "{one} is not {other}");
    }
}

/// A cube where light sees something unusual everywhere.
fn unusual() -> EditMesh {
    let point = PointNormals {
        point: Vec3::new(5.0, 3.0, 1.0),
        ..PointNormals::default()
    };
    point.apply(&all(cube())).unwrap()
}

/// For each corner, where it is and the direction that light sees, in an order that does not depend
/// on the one of the corners.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `change` - Changes a point or a direction.
fn sorted(mesh: &EditMesh, change: impl Fn(Vec3) -> Vec3) -> Vec<[i32; 6]> {
    let corners = (0..).zip(seen(mesh)).map(|(corner, normal)| {
        let place = change(mesh.position(mesh.corner_vertex(corner)));
        let normal = change(normal);
        let numbers = [place.x, place.y, place.z, normal.x, normal.y, normal.z];
        numbers.map(|number| (number * 1e3).round() as i32)
    });
    let mut corners: Vec<_> = corners.collect();
    corners.sort_unstable();
    corners
}

#[test]
fn directions_turn_with_the_copies() {
    let mesh = unusual();
    let spin = Spin {
        steps: 1,
        copies: true,
        ..Spin::default()
    };
    let turned = spin.apply(&mesh).unwrap();
    let turn = Quat::from_rotation_y(spin.angle);
    let before = seen(&mesh);
    let copies = before.iter().map(|it| turn * *it);
    let expected: Vec<_> = before.iter().copied().chain(copies).collect();
    assert_seen(&turned, &expected);
}

#[test]
fn directions_follow_the_shape() {
    let mesh = unusual();
    let turn = Quat::from_rotation_x(0.7);
    let turned = mesh.placed(Affine3A::from_quat(turn));
    let expected: Vec<_> = seen(&mesh).into_iter().map(|it| turn * it).collect();
    assert_seen(&turned, &expected);
    let mirror = Vec3::new(-1.0, 1.0, 1.0);
    let reflected = mesh.placed(Affine3A::from_scale(mirror));
    assert_eq!(sorted(&reflected, |it| it), sorted(&mesh, |it| it * mirror));
    let around = MirrorSelected::default();
    let reflected = around.apply(&mesh).unwrap();
    assert_eq!(sorted(&reflected, |it| it), sorted(&mesh, |it| it * mirror));
}

#[test]
fn turned_faces_look_the_other_way() {
    let mesh = unusual();
    let turned = Flip.apply(&mesh).unwrap();
    let mut old: Vec<_> = seen(&mesh).into_iter().map(|it| -it).collect();
    for face in mesh.faces() {
        let corners = face.indices();
        old[corners.start as usize..corners.end as usize].reverse();
    }
    assert_seen(&turned, &old);
}

/// The surface left behind looks the other way.
#[test]
fn copies_that_are_turned_over_look_the_other_way() {
    let mesh = SetNormals {
        direction: Vec3::new(0.2, 1.0, 0.1),
    };
    let mesh = mesh.apply(&all(grid(1))).unwrap();
    let thick = SolidifyFaces::default().apply(&mesh).unwrap();
    let chosen = Vec3::new(0.2, 1.0, 0.1).normalize();
    let near = |to: Vec3| {
        let normals = seen(&thick).into_iter();
        normals.filter(|normal| normal.distance(to) < 1e-3).count()
    };
    assert_eq!([near(chosen), near(-chosen)], [4, 4]);
}

#[test]
fn both_sides_of_a_mirror_are_lit_the_same() {
    let symmetric = Symmetrize::default().apply(&unusual()).unwrap();
    let mirror = Vec3::new(-1.0, 1.0, 1.0);
    assert_eq!(
        sorted(&symmetric, |it| it),
        sorted(&symmetric, |it| it * mirror)
    );
}

#[test]
fn directions_can_be_chosen_and_forgotten() {
    let shape = all(cube());
    let mesh = unusual();
    for (corner, normal) in (0..).zip(seen(&mesh)) {
        let place = mesh.position(mesh.corner_vertex(corner));
        let expected = (Vec3::new(5.0, 3.0, 1.0) - place).normalize();
        assert!(normal.distance(expected) < 1e-4);
    }
    let away = PointNormals {
        point: Vec3::Y * 9.0,
        way: PointWay::Away,
        are_parallel: true,
        ..PointNormals::default()
    };
    assert_seen(&away.apply(&mesh).unwrap(), &[Vec3::NEG_Y; 24]);
    let turn = RotateNormals {
        angle: std::f32::consts::FRAC_PI_2,
        axis: Vec3::Z,
        stretch: None,
    };
    let paste = SetNormals {
        direction: Vec3::X * 3.0,
    };
    let turned = turn.apply(&paste.apply(&mesh).unwrap()).unwrap();
    assert_seen(&turned, &[Vec3::Y; 24]);
    let split = SplitNormals.apply(&turned).unwrap();
    assert_seen(&split, &seen(&shape));
    let reset = ResetNormals.apply(&turned).unwrap();
    assert_eq!(reset, shape);
    assert!(
        SetNormals {
            direction: Vec3::ZERO
        }
        .apply(&mesh)
        .is_err()
    );
    assert!(ResetNormals.apply(&cube()).is_err());
}

/// Only the corners of the selected faces change.
#[test]
fn a_face_changes_alone() {
    let one = select(cube(), Domain::Face, |face| face == 2);
    let changed = SetNormals {
        direction: Vec3::ONE,
    }
    .apply(&one)
    .unwrap();
    let old = seen(&one);
    let corners = one.face(2).indices();
    for (corner, new) in (0..).zip(seen(&changed)) {
        let expected = match corners.contains(&corner) {
            true => Vec3::ONE.normalize(),
            false => old[corner as usize],
        };
        assert!(new.distance(expected) < 1e-5);
    }
}

#[test]
fn corners_of_a_vertex_can_share_their_direction() {
    let round = MergeNormals.apply(&all(cube())).unwrap();
    for (corner, normal) in (0..).zip(seen(&round)) {
        let outside = round.position(round.corner_vertex(corner)).normalize();
        assert!(normal.distance(outside) < 1e-4);
    }
    let average = AverageNormals {
        by: FaceWeight::Angle,
        ..AverageNormals::default()
    };
    assert_seen(&average.apply(&all(cube())).unwrap(), &seen(&round));
    let sharp = AverageNormals {
        keeps_sharp: true,
        ..average
    };
    assert_seen(&sharp.apply(&all(cube())).unwrap(), &seen(&cube()));
}

#[test]
fn faces_give_their_direction_to_those_around() {
    let mut hill = grid(3);
    hill.values_mut::<bool>(Domain::Face, names::SMOOTH)
        .fill(true);
    for vertex in [0, 4, 8, 12] {
        hill.positions_mut()[vertex].y = 1.0;
    }
    let flat = |mesh: &EditMesh| {
        let faces = 0..mesh.count(Domain::Face) as u32;
        faces
            .filter(|face| mesh.face_normal(*face).distance(Vec3::Y) < 1e-5)
            .max()
    };
    let level = flat(&hill).unwrap();
    let one = select(hill, Domain::Face, |face| face == level);
    let changed = NormalsFromFaces::default().apply(&one).unwrap();
    let selection = Selection::of(&one);
    for (corner, normal) in (0..).zip(seen(&changed)) {
        if selection.vertices[changed.corner_vertex(corner) as usize] {
            assert!(normal.distance(Vec3::Y) < 1e-5, "{normal}");
        }
    }
}

#[test]
fn directions_become_closer_to_those_around() {
    let one = select(ball(12), Domain::Vertex, |vertex| vertex == 40);
    let bent = SetNormals { direction: Vec3::Y }.apply(&one).unwrap();
    let far = |mesh: &EditMesh| {
        let corners = (0..).zip(seen(mesh));
        let own = corners.filter(|(corner, _)| mesh.corner_vertex(*corner) == 40);
        let outside = mesh.position(40).normalize();
        own.map(|(_, normal)| normal.distance(outside))
            .fold(0.0, f32::max)
    };
    let smooth = SmoothNormals {
        repeat: 20,
        ..SmoothNormals::default()
    };
    assert!(far(&bent) > 0.3);
    assert!(far(&smooth.apply(&bent).unwrap()) < 0.05);
}

#[test]
fn faces_are_found_by_their_strength() {
    let two = select(cube(), Domain::Face, |face| face < 2);
    let strong = SetFaceStrength {
        strength: FaceStrength::Strong,
    };
    let strong = strong.apply(&two).unwrap();
    let found = |strength| {
        let select = SelectByStrength {
            strength,
            adds: false,
        };
        let found = Selection::of(&select.apply(&strong).unwrap());
        found.elements(Domain::Face).collect::<Vec<_>>()
    };
    assert_eq!(found(FaceStrength::Strong), [0, 1]);
    assert_eq!(found(FaceStrength::Medium), [2, 3, 4, 5]);
    assert!(found(FaceStrength::Weak).is_empty());
}

/// Every tool that changes the faces of a flat mesh leaves the light that was chosen there.
#[test]
fn a_direction_survives_all_that_cuts_and_joins_faces() {
    let way = Vec3::new(0.6, 1.0, 0.2);
    let mesh = SetNormals { direction: way }.apply(&all(grid(4))).unwrap();
    let edge = select(mesh.clone(), Domain::Edge, |edge| edge == 20);
    let face = select(mesh.clone(), Domain::Face, |face| face == 5);
    let vertex = select(mesh.clone(), Domain::Vertex, |vertex| vertex == 12);
    let inset = Inset {
        thickness: 0.1,
        ..Inset::default()
    };
    let pulled = Extrude::default().apply(&face).unwrap();
    let up = Move {
        offset: Vec3::Y,
        ..Move::default()
    };
    let decimate = DecimateSelected { ratio: 0.5 };
    let triangles = Triangulate.apply(&mesh).unwrap();
    let results = [
        Subdivide::default().apply(&mesh),
        Subdivide::default().apply(&edge),
        Poke::default().apply(&mesh),
        LoopCut::default().apply(&edge),
        Ok(triangles.clone()),
        TrianglesToQuads::default().apply(&triangles),
        Dissolve::default().apply(&edge),
        DissolveFlat::default().apply(&mesh),
        Merge::default().apply(&edge),
        BevelVertices::default().apply(&vertex),
        inset.apply(&face),
        up.apply(&pulled),
        decimate.apply(&triangles),
        Symmetrize {
            keeps: Half::Above,
            ..Symmetrize::default()
        }
        .apply(
            &SetNormals {
                direction: Vec3::Y + Vec3::Z,
            }
            .apply(&mesh)
            .unwrap(),
        ),
        Shade::default().apply(&mesh),
        MarkSharp::default().apply(&mesh),
    ];
    for (index, result) in results.into_iter().enumerate() {
        let result = result.unwrap();
        let topology = Topology::new(&result);
        let way = if index == 13 { Vec3::Y + Vec3::Z } else { way };
        for (corner, normal) in (0..).zip(seen(&result)) {
            let looks_up = result.face_normal(topology.corner_face(corner)).y > 0.9;
            let is_right = normal.distance(way.normalize()) < 1e-3;
            assert!(is_right || !looks_up, "{index}: {normal} at {corner}");
        }
    }
}

/// The light on a mesh does not count for its shape.
#[test]
fn chosen_directions_do_not_change_what_a_mesh_becomes() {
    let shape = all(ball(16));
    let lit = SetNormals::default().apply(&shape).unwrap();
    let simplify = DecimateSelected { ratio: 0.3 };
    let [plain, lit] = [shape, lit].map(|mesh| simplify.apply(&mesh).unwrap());
    assert_eq!(plain.positions(), lit.positions());
}

/// A vertical surface that is lit from above stays so once it is wider.
#[test]
fn directions_stay_at_a_right_angle_of_the_surface() {
    let wide = Vec3::new(3.0, 1.0, 1.0);
    let round = MergeNormals.apply(&all(cube())).unwrap();
    let expected: Vec<_> = seen(&round)
        .into_iter()
        .map(|it| (it / wide).normalize())
        .collect();
    assert_seen(&round.placed(Affine3A::from_scale(wide)), &expected);
    let resize = Resize {
        factors: glam::Mat3::from_diagonal(wide),
        ..Resize::default()
    };
    assert_seen(&resize.apply(&round).unwrap(), &expected);
}

/// Half of the way to a corner that was chosen is half of its direction.
#[test]
fn a_direction_is_mixed_with_that_of_the_shape() {
    let one = select(grid(1), Domain::Vertex, |vertex| vertex == 0);
    let bent = SetNormals { direction: Vec3::X }.apply(&one).unwrap();
    let cut = Subdivide::default().apply(&all(bent)).unwrap();
    let expected = (Vec3::X + 3.0 * Vec3::Y).normalize();
    let center = (0..).zip(seen(&cut)).filter(|(corner, _)| {
        let place = cut.position(cut.corner_vertex(*corner));
        place.distance(Vec3::new(0.5, 0.0, 0.5)) < 1e-4
    });
    let center: Vec<_> = center.collect();
    assert_eq!(center.len(), 4);
    for (_, normal) in center {
        assert!(normal.distance(expected) < 1e-4, "{normal}");
    }
}

/// Corners share their direction after the shape changed under them.
#[test]
fn shared_directions_stay_shared() {
    let mut mesh = ball(8);
    mesh.values_mut::<bool>(Domain::Face, names::SMOOTH)
        .fill(true);
    let mut mesh = PointNormals::default().apply(&all(mesh)).unwrap();
    for position in mesh.positions_mut() {
        position.x += position.y * position.y;
    }
    let mut known = std::collections::HashMap::new();
    for (corner, normal) in (0..).zip(seen(&mesh)) {
        let shared = *known.entry(mesh.corner_vertex(corner)).or_insert(normal);
        assert!(normal.distance(shared) < 1e-5);
    }
}

/// The last face of the grid uses the vertices with the largest numbers, and there are more of them than corners.
#[test]
fn a_face_can_have_vertices_after_many_others() {
    let last = |mesh: EditMesh| {
        let count = mesh.count(Domain::Face) as u32;
        select(mesh, Domain::Face, |face| face + 1 == count)
    };
    let others = select(grid(4), Domain::Face, |face| face != 15);
    let delete = Delete {
        what: Removed::OnlyFaces,
    };
    let one = last(delete.apply(&others).unwrap());
    assert_eq!(one.count(Domain::Face), 1);
    assert_eq!(one.count(Domain::Vertex), 25);
    let changed = NormalsFromFaces::default().apply(&one).unwrap();
    assert_seen(&changed, &[Vec3::Y; 4]);
}
