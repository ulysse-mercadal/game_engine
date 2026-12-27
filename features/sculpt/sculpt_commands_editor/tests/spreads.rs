use edit_mesh_types::{Domain, EditMesh, Topology, names};
use glam::{Vec3, Vec4};
use mesh_testing::{ball, cube, grid};
use sculpt_commands_editor::spreads;
use sculpt_types::{SculptEdit, SculptInput, Spread, SpreadLook, SpreadMade, groups_of, mask_of};

/// A spread from a face of a mesh.
///
/// # Arguments
///
/// * `id` - What it is, without the name of the feature.
/// * `mesh` - The mesh.
/// * `face` - The face.
/// * `mirror` - The axes of the symmetry.
/// * `is_inverted` - See [`SpreadLook`].
/// * `keeps_mask` - The same.
fn spread(
    id: &str,
    mesh: &EditMesh,
    face: u32,
    mirror: [bool; 3],
    [is_inverted, keeps_mask]: [bool; 2],
) -> Spread {
    let id = format!("sculpt.{id}");
    let kind = spreads().find(|spread| spread.id == id).unwrap();
    let hidden = mesh.values::<bool>(Domain::Face, names::HIDDEN);
    let hidden = hidden.map_or_else(|| vec![false; mesh.count(Domain::Face)], <[bool]>::to_vec);
    let input = SculptInput {
        mesh,
        topology: &Topology::new(mesh),
        mask: &mask_of(mesh),
        groups: &groups_of(mesh),
        hidden: &hidden,
        face: None,
        color: Vec4::ZERO,
        tolerance: 0.0,
        seed: 0,
        thickness: 0.0,
    };
    let look = SpreadLook {
        made: kind.made,
        is_inverted,
        keeps_mask,
    };
    Spread::new(&input, face, mirror, kind.ways, look)
}

/// The mask that a spread makes.
///
/// # Arguments
///
/// * `spread` - The spread.
/// * `mesh` - The mesh.
/// * `reach` - How far it goes.
fn mask(spread: &Spread, mesh: &EditMesh, reach: f32) -> Vec<f32> {
    match spread.edit(mesh, reach) {
        SculptEdit::Mask(mask) => mask,
        other => panic!("{other:?}"),
    }
}

/// The groups that a spread makes.
///
/// # Arguments
///
/// * `spread` - The spread.
/// * `mesh` - The mesh.
/// * `reach` - How far it goes.
fn groups(spread: &Spread, mesh: &EditMesh, reach: f32) -> Vec<i32> {
    match spread.edit(mesh, reach) {
        SculptEdit::Groups(groups) => groups,
        other => panic!("{other:?}"),
    }
}

/// The face of a mesh whose middle is the closest to a place.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `place` - The place.
fn face_at(mesh: &EditMesh, place: Vec3) -> u32 {
    let far = |face: &u32| mesh.face_center(*face).distance(place);
    let faces = 0..mesh.count(Domain::Face) as u32;
    faces.min_by(|a, b| far(a).total_cmp(&far(b))).unwrap()
}

#[test]
fn a_mask_is_round_on_a_flat_surface() {
    let mut mesh = grid(20);
    mesh.positions_mut()
        .iter_mut()
        .for_each(|place| place.y = 0.0);
    let middle = Vec3::new(10.5, 0.0, 10.5);
    let spread = spread(
        "spread_mask",
        &mesh,
        face_at(&mesh, middle),
        [false; 3],
        [false; 2],
    );
    let mask = mask(&spread, &mesh, 6.0);
    for (place, value) in mesh.positions().iter().zip(mask) {
        let outside = (*place - middle).abs() - Vec3::splat(0.5);
        let distance = outside.max(Vec3::ZERO).length();
        if (distance - 6.0).abs() > 0.4 {
            assert_eq!(value > 0.5, distance < 6.0, "{place} {distance}");
        }
    }
}

#[test]
fn a_mask_goes_around_and_on_both_sides() {
    let mesh = ball(24);
    let start = face_at(&mesh, Vec3::X);
    let one = spread("spread_mask", &mesh, start, [false; 3], [false; 2]);
    let taken = |mask: &[f32], side: f32| {
        let vertices = mesh.positions().iter().zip(mask);
        let taken = vertices.filter(|(place, value)| place.x * side > 0.5 && **value > 0.0);
        taken.count()
    };
    let near = mask(&one, &mesh, 0.5);
    assert!(taken(&near, 1.0) > 0 && taken(&near, -1.0) == 0);
    let both = spread(
        "spread_mask",
        &mesh,
        start,
        [true, false, false],
        [false; 2],
    );
    let near = mask(&both, &mesh, 0.5);
    assert_eq!(taken(&near, 1.0), taken(&near, -1.0));
    let far = one.reach_of(&mesh, face_at(&mesh, -Vec3::X));
    assert!((2.6..3.3).contains(&far), "{far}");
}

#[test]
fn a_mask_stops_at_the_ridges() {
    let mesh = cube();
    let spread = spread("spread_mask_normals", &mesh, 0, [false; 3], [false; 2]);
    assert_eq!(spread.reach_of(&mesh, 0), 0.0);
    let others: Vec<_> = (1..6).map(|face| spread.reach_of(&mesh, face)).collect();
    assert!(others.iter().all(|reach| *reach > 0.5), "{others:?}");
}

#[test]
fn a_mask_is_kept_or_turned_around() {
    let mut mesh = grid(6);
    let last = mesh.count(Domain::Vertex) - 1;
    mesh.values_mut::<f32>(Domain::Vertex, names::MASK)[last] = 0.5;
    let at = |options| {
        mask(
            &spread("spread_mask", &mesh, 0, [false; 3], options),
            &mesh,
            0.0,
        )
    };
    assert_eq!(at([false, false])[last], 0.0);
    assert_eq!(at([false, true])[last], 0.5);
    let inverted = at([true, false]);
    assert_eq!((inverted[0], inverted[last]), (0.0, 1.0));
}

#[test]
fn what_is_put_away_stops_a_spread() {
    let mut mesh = grid(6);
    let faces = mesh.count(Domain::Face);
    let is_wall = |face: usize| mesh.face_center(face as u32).x.floor() == 3.0;
    let wall: Vec<_> = (0..faces).map(is_wall).collect();
    mesh.values_mut::<bool>(Domain::Face, names::HIDDEN)
        .copy_from_slice(&wall);
    let start = face_at(&mesh, Vec3::ZERO);
    let spread = spread("spread_group", &mesh, start, [false; 3], [false; 2]);
    let groups = groups(&spread, &mesh, 100.0);
    for (face, group) in groups.iter().enumerate() {
        let is_before = mesh.face_center(face as u32).x < 3.0;
        assert_eq!(*group, i32::from(is_before));
    }
    let end = face_at(&mesh, Vec3::new(5.5, 0.0, 0.5));
    assert_eq!(spread.reach_of(&mesh, end), f32::INFINITY);
}

#[test]
fn a_group_grows_from_its_borders() {
    let mut mesh = grid(8);
    let middle = Vec3::new(4.0, 0.0, 4.0);
    let is_in = |face: usize| {
        (mesh.face_center(face as u32) - middle)
            .with_y(0.0)
            .length()
            < 2.0
    };
    let old: Vec<_> = (0..mesh.count(Domain::Face))
        .map(|face| i32::from(is_in(face)) * 7)
        .collect();
    mesh.values_mut::<i32>(Domain::Face, names::GROUP)
        .copy_from_slice(&old);
    let start = face_at(&mesh, middle);
    let spread = spread("spread_same_group", &mesh, start, [false; 3], [false; 2]);
    assert_eq!(groups(&spread, &mesh, 0.0), old);
    let count = |groups: &[i32]| groups.iter().filter(|group| **group == 7).count();
    let more = groups(&spread, &mesh, 1.5);
    assert!(count(&more) > count(&old) && count(&more) < more.len());
    assert!(more.iter().all(|group| [0, 7].contains(group)));
    assert!(spreads().any(|spread| spread.made == SpreadMade::SameGroup));
}

#[test]
fn a_spread_ignores_what_is_put_away_on_the_other_side() {
    let mut mesh = ball(24);
    let start = face_at(&mesh, Vec3::X);
    let other = face_at(&mesh, -Vec3::X);
    let away: Vec<_> = (0..mesh.count(Domain::Face) as u32)
        .map(|face| mesh.face_center(face).distance(mesh.face_center(other)) < 0.5)
        .collect();
    let hidden = mesh.values_mut::<bool>(Domain::Face, names::HIDDEN);
    hidden.copy_from_slice(&away);
    let mirror = [true, false, false];
    let mask = mask(
        &spread("spread_mask", &mesh, start, mirror, [false; 2]),
        &mesh,
        0.4,
    );
    let is_taken = |side: f32| {
        let vertices = mesh.positions().iter().zip(&mask);
        vertices
            .into_iter()
            .any(|(place, value)| place.x * side > 0.0 && *value > 0.0)
    };
    assert!(is_taken(1.0) && !is_taken(-1.0));
}
