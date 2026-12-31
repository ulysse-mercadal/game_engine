//! Details that are sculpted on several levels.

use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, Relief, names};
use glam::{Affine3A, Quat, Vec3, Vec4};
use mesh_levels_types::{Levels, base_of, rebuilt, with_base, with_level_count};
use mesh_testing::{cube, grid};

/// A mesh with a number of levels, and a bump on one of them.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `count` - How many levels there are.
/// * `level` - The one with the bump.
fn with_bump(mesh: &EditMesh, count: u32, level: u32) -> (EditMesh, Levels) {
    let levels = Levels::new(mesh, count);
    let deep = with_level_count(mesh, count);
    let sculpted = bumped(&levels.raised(&deep, level));
    (levels.sculpted(&deep, level, &sculpted), levels)
}

/// The same mesh with its vertices moved, each one its own way.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn bumped(mesh: &EditMesh) -> EditMesh {
    let mut sculpted = mesh.clone();
    for (index, place) in sculpted.positions_mut().iter_mut().enumerate() {
        let turn = index as f32;
        *place += Vec3::new(turn.sin(), (turn * 1.7).cos(), (turn * 0.3).sin()) * 0.05;
    }
    sculpted
}

/// Checks that two meshes have their vertices at the same places.
///
/// # Arguments
///
/// * `one` - A mesh.
/// * `other` - The other one.
fn assert_same_places(one: &EditMesh, other: &EditMesh) {
    assert_eq!(one.positions().len(), other.positions().len());
    for (a, b) in one.positions().iter().zip(other.positions()) {
        assert!(a.distance(*b) < 1e-4, "{a} {b}");
    }
}

#[test]
fn what_is_sculpted_on_a_level_comes_back() {
    for mesh in [cube(), grid(3)] {
        let levels = Levels::new(&mesh, 3);
        let deep = with_level_count(&mesh, 3);
        for level in 1..=3 {
            let sculpted = bumped(&levels.raised(&deep, level));
            let kept = levels.sculpted(&deep, level, &sculpted);
            assert_same_places(&levels.raised(&kept, level), &sculpted);
            assert_eq!(kept.positions(), mesh.positions());
        }
    }
}

#[test]
fn finer_details_follow_the_levels_below() {
    let (mesh, levels) = with_bump(&cube(), 3, 3);
    let before = levels.raised(&mesh, 3);
    let turn = Affine3A::from_rotation_translation(Quat::from_rotation_y(0.7), Vec3::X);
    let mut coarse = levels.raised(&mesh, 1);
    coarse.transform(turn, |_| true);
    let turned = levels.sculpted(&mesh, 1, &coarse);
    let mut wanted = before;
    wanted.transform(turn, |_| true);
    assert_same_places(&levels.raised(&turned, 3), &wanted);
}

#[test]
fn a_mirror_and_another_side_keep_the_details() {
    let (mesh, levels) = with_bump(&cube(), 2, 2);
    let raised = levels.raised(&mesh, 2);
    let mirror = Affine3A::from_scale(Vec3::new(-2.0, 2.0, 2.0));
    let mirrored = mesh.placed(mirror);
    let levels = Levels::new(&mirrored, 2);
    let mut wanted: Vec<_> = raised
        .positions()
        .iter()
        .map(|it| mirror.transform_point3(*it))
        .collect();
    let mut found = levels.raised(&mirrored, 2).positions().to_vec();
    let order = |a: &Vec3, b: &Vec3| {
        let keys = [a, b].map(|it| (*it * 100.0).round().to_array());
        keys[0].partial_cmp(&keys[1]).unwrap()
    };
    wanted.sort_by(order);
    found.sort_by(order);
    for (a, b) in wanted.iter().zip(&found) {
        assert!(a.distance(*b) < 0.03, "{a} {b}");
    }
}

#[test]
fn levels_are_added_and_removed() {
    let (mesh, levels) = with_bump(&cube(), 2, 2);
    let deeper = Levels::new(&cube(), 3);
    let flat = deeper.deeper(&mesh, true);
    let raised = deeper.raised(&flat, 3);
    let below = levels.raised(&mesh, 2);
    let count = below.count(Domain::Vertex);
    for (a, b) in raised.positions().iter().zip(below.positions()) {
        assert!(a.distance(*b) < 1e-5, "{a} {b}");
    }
    let [a, b] = below.edges()[0].map(|end| below.position(end));
    assert!(raised.position(count as u32).distance(a.midpoint(b)) < 1e-5);
    let round = deeper.raised(&deeper.deeper(&mesh, false), 3);
    assert_ne!(round.positions(), raised.positions());
    let coarse = with_level_count(&flat, 1);
    assert_eq!(coarse.relief().unwrap().level_count(), 1);
    assert_same_places(&deeper.raised(&coarse, 1), &deeper.raised(&flat, 1));
    assert!(with_level_count(&flat, 0).relief().is_none());
}

#[test]
fn a_new_base_keeps_the_shape() {
    let (mesh, levels) = with_bump(&cube(), 3, 3);
    let changed = levels.with_new_base(&mesh);
    assert_ne!(changed.positions(), mesh.positions());
    assert_same_places(&levels.raised(&changed, 3), &levels.raised(&mesh, 3));
}

#[test]
fn what_is_painted_goes_with_the_levels() {
    let mesh = grid(2);
    let levels = Levels::new(&mesh, 3);
    let deep = with_level_count(&mesh, 3);
    let mut sculpted = levels.raised(&deep, 2);
    let count = sculpted.count(Domain::Vertex);
    let mask: Vec<_> = (0..count).map(|it| (it % 3) as f32 / 2.0).collect();
    let faces = sculpted.count(Domain::Face) as i32;
    let groups: Vec<_> = (0..faces).map(|it| it % 4 + 1).collect();
    sculpted
        .set_values(Domain::Vertex, names::MASK, mask.clone())
        .unwrap();
    sculpted
        .set_values(Domain::Face, names::GROUP, groups.clone())
        .unwrap();
    let kept = levels.sculpted(&deep, 2, &sculpted);
    let again = levels.raised(&kept, 2);
    let near = |values: &[f32]| values.iter().zip(&mask).all(|(a, b)| (a - b).abs() < 1e-5);
    assert!(near(again.values(Domain::Vertex, names::MASK).unwrap()));
    assert_eq!(
        again.values::<i32>(Domain::Face, names::GROUP),
        Some(&groups[..])
    );
    let fine = levels.raised(&kept, 3);
    let fine_groups = fine.values::<i32>(Domain::Face, names::GROUP).unwrap();
    for group in 1..=4 {
        let [few, many] =
            [&groups[..], fine_groups].map(|all| all.iter().filter(|it| **it == group).count());
        assert_eq!(few * 4, many);
    }
    let mut cleared = again;
    cleared.remove_values(Domain::Vertex, names::MASK);
    let kept = levels.sculpted(&kept, 2, &cleared);
    assert!(
        levels
            .raised(&kept, 3)
            .values::<f32>(Domain::Vertex, names::MASK)
            .is_none()
    );
}

#[test]
fn small_faces_become_larger_ones() {
    for (start, count) in [(cube(), 2), (grid(3), 1)] {
        let fine = Levels::new(&start, count).raised(&start, count);
        let (fine, levels) = with_bump(&fine, 1, 1);
        let shape = levels.raised(&fine, 1);
        let mut last = (fine, levels);
        for _ in 0..count {
            let coarse = rebuilt(&last.0, &last.1).unwrap();
            let levels = Levels::new(&coarse, coarse.relief().unwrap().level_count());
            last = (coarse, levels);
        }
        let (coarse, levels) = last;
        assert_eq!(coarse.count(Domain::Face), start.count(Domain::Face));
        assert_eq!(coarse.count(Domain::Edge), start.count(Domain::Edge));
        let again = levels.raised(&coarse, count + 1);
        for place in shape.positions() {
            let mut places = again.positions().iter();
            assert!(places.any(|it| it.distance(*place) < 1e-3), "{place}");
        }
    }
    assert!(rebuilt(&cube(), &Levels::new(&cube(), 0)).is_none());
}

#[test]
fn a_file_keeps_the_details() {
    let (mut mesh, _) = with_bump(&cube(), 2, 2);
    let mut relief = mesh.relief().unwrap().clone();
    let count = mesh.count(Domain::Corner) * Relief::points(2);
    relief.paint(Domain::Vertex, names::MASK, Some(vec![0.5; count]));
    mesh.set_relief(Some(relief)).unwrap();
    assert_eq!(EditMesh::from_bytes(&mesh.to_bytes()).unwrap(), mesh);
    assert!(EditMesh::from_bytes(&mesh.to_bytes()[..500]).is_err());
}

#[test]
fn other_faces_keep_their_details_when_one_goes_away() {
    let (mesh, levels) = with_bump(&grid(3), 2, 2);
    let joined = mesh.joined(&grid(1), Affine3A::from_translation(Vec3::Y * 9.0));
    let raised = Levels::new(&joined, 2).raised(&joined, 2);
    for place in levels.raised(&mesh, 2).positions() {
        assert!(
            raised
                .positions()
                .iter()
                .any(|it| it.distance(*place) < 1e-4)
        );
    }
}

#[test]
fn what_was_painted_stays_when_the_faces_get_larger() {
    for count in 0..=1 {
        let deep = with_level_count(&grid(2), 1);
        let mut small = Levels::new(&deep, 1).raised(&deep, 1);
        let vertices = small.count(Domain::Vertex);
        let mask: Vec<_> = (0..vertices).map(|it| (it % 4) as f32 / 3.0).collect();
        let groups: Vec<_> = (0..small.count(Domain::Face) as i32).collect();
        small
            .set_values(Domain::Vertex, names::MASK, mask.clone())
            .unwrap();
        small
            .set_values(Domain::Face, names::GROUP, groups.clone())
            .unwrap();
        let small = with_level_count(&small, count);
        let large = rebuilt(&small, &Levels::new(&small, count)).unwrap();
        let levels = Levels::new(&large, count + 1);
        let again = levels.raised(&large, count + 1);
        let before = Levels::new(&small, count).raised(&small, count);
        let place = |mesh: &EditMesh, vertex: usize| mesh.positions()[vertex];
        let [old, new] =
            [&before, &again].map(|mesh| mesh.values::<f32>(Domain::Vertex, names::MASK).unwrap());
        for (vertex, value) in new.iter().enumerate() {
            let here = place(&again, vertex);
            let gap = |other: &usize| place(&before, *other).distance(here);
            let same = (0..old.len()).min_by(|a, b| gap(a).total_cmp(&gap(b)));
            assert!((old[same.unwrap()] - value).abs() < 1e-5);
        }
        let groups = again.values::<i32>(Domain::Face, names::GROUP).unwrap();
        let old = before.values::<i32>(Domain::Face, names::GROUP).unwrap();
        for (face, group) in (0..).zip(groups) {
            let here = again.face_center(face);
            let gap = |other: &u32| before.face_center(*other).distance(here);
            let same = (0..old.len() as u32).min_by(|a, b| gap(a).total_cmp(&gap(b)));
            assert_eq!(old[same.unwrap() as usize], *group);
        }
    }
}

#[test]
fn colors_of_corners_stay_until_they_are_painted() {
    let mut mesh = grid(2);
    let colors = (0..mesh.count(Domain::Corner)).map(|it| Vec4::splat((it % 2) as f32));
    let colors: Vec<_> = colors.collect();
    mesh.set_values(Domain::Corner, names::COLOR, colors.clone())
        .unwrap();
    let levels = Levels::new(&mesh, 1);
    let deep = with_level_count(&mesh, 1);
    let kept = levels.sculpted(&deep, 1, &bumped(&levels.raised(&deep, 1)));
    let corners = kept.values::<Vec4>(Domain::Corner, names::COLOR);
    assert_eq!(corners, Some(&colors[..]));
    let painted = kept.relief().unwrap();
    assert!(
        painted
            .painted::<Vec4>(Domain::Vertex, names::COLOR)
            .is_none()
    );
}

/// A face made of two others has no details, and those of the others do not change.
#[test]
fn a_face_with_the_corners_of_two_is_flat() {
    let (mesh, _) = with_bump(&cube(), 1, 1);
    let edge: Vec<_> = mesh.face(0).vertices().take(2).collect();
    let has_edge = |face: &u32| {
        let vertices: Vec<_> = mesh.face(*face).vertices().collect();
        edge.iter().all(|end| vertices.contains(end))
    };
    let other = (1..6).find(has_edge).unwrap();
    let mut builder = MeshBuilder::new(&mesh);
    (0..8).for_each(|vertex| _ = builder.copy_vertex(vertex));
    let around = |face: u32| {
        let corners: Vec<_> = mesh.face(face).indices().collect();
        let is_on_edge = |index: usize| edge.contains(&mesh.corner_vertex(corners[index % 4]));
        let start = (0..4).find(|index| is_on_edge(*index) && !is_on_edge(index + 3));
        let end = start.unwrap() + 1;
        (0..3).map(move |step| corners[(end + step) % 4])
    };
    let corners = around(0).chain(around(other));
    let corners = corners.map(|corner| (mesh.corner_vertex(corner), Mix::copy(corner)));
    let corners: Vec<_> = corners.collect();
    builder.face(corners, Mix::copy(0)).unwrap();
    let last = (1..6).find(|face| *face != other).unwrap();
    builder.copy_face(last, |vertex| vertex);
    let merged = builder.finish();
    let offsets = merged.relief().unwrap().offsets(1);
    let points = Relief::points(1);
    assert!(offsets[..6 * points].iter().all(|it| *it == Vec3::ZERO));
    let first = mesh.face(last).indices().start as usize * points;
    let kept = &mesh.relief().unwrap().offsets(1)[first..first + 4 * points];
    assert_eq!(&offsets[6 * points..], kept);
}

const RED: Vec4 = Vec4::new(1.0, 0.0, 0.0, 1.0);
const GREEN: Vec4 = Vec4::new(0.0, 1.0, 0.0, 1.0);

/// A cube with a level, where it is red, masked and in a group.
fn painted_cube() -> EditMesh {
    let deep = with_level_count(&cube(), 1);
    let levels = Levels::new(&deep, 1);
    let mut sculpted = levels.raised(&deep, 1);
    let colors = sculpted.values_mut::<Vec4>(Domain::Vertex, names::COLOR);
    colors.fill(RED);
    let mask = sculpted.values_mut::<f32>(Domain::Vertex, names::MASK);
    mask.fill(1.0);
    let groups = sculpted.values_mut::<i32>(Domain::Face, names::GROUP);
    groups.fill(1);
    levels.sculpted(&deep, 1, &sculpted)
}

/// Checks that one side of a mesh is red and in the first group at all its levels, and that the other one is green and in the
/// second group.
///
/// # Arguments
///
/// * `mesh` - The mesh. The sides meet at 1.5 along X.
/// * `is_red` - Whether the side with the lowest places is the red one.
fn assert_halves(mesh: &EditMesh, is_red: bool) {
    let last = mesh.relief().unwrap().level_count();
    let levels = Levels::new(mesh, last);
    let is_painted = |place: Vec3| (place.x < 1.5) == is_red;
    for level in 0..=last {
        let raised = levels.raised(mesh, level);
        let colors = raised.values::<Vec4>(Domain::Vertex, names::COLOR).unwrap();
        for (place, color) in raised.positions().iter().zip(colors) {
            let wanted = if is_painted(*place) { RED } else { GREEN };
            assert!(color.distance(wanted) < 1e-5, "{level}: {color}");
        }
        let groups = raised.values::<i32>(Domain::Face, names::GROUP).unwrap();
        for (face, group) in (0..).zip(groups) {
            let is_first = is_painted(raised.face_center(face));
            assert_eq!(*group, if is_first { 1 } else { 2 }, "{level}");
        }
    }
}

#[test]
fn a_mesh_without_levels_keeps_its_values_once_joined() {
    let painted = painted_cube();
    let aside = Affine3A::from_translation(Vec3::X * 3.0);
    let domains = [Domain::Vertex, Domain::Corner];
    for (domain, count) in domains.into_iter().flat_map(|it| [(it, 0), (it, 2)]) {
        let mut green = with_level_count(&cube(), count);
        let colors = green.values_mut::<Vec4>(domain, names::COLOR);
        colors.fill(GREEN);
        green.values_mut::<i32>(Domain::Face, names::GROUP).fill(2);
        assert_halves(&painted.joined(&green, aside), true);
        assert_halves(&green.joined(&painted, aside), false);
    }
}

#[test]
fn what_is_painted_stays_without_any_level() {
    let mesh = with_level_count(&painted_cube(), 0);
    assert!(mesh.relief().is_none());
    let mask = mesh.values::<f32>(Domain::Vertex, names::MASK);
    assert_eq!(mask, Some(&[1.0; 8][..]));
    let colors = mesh.values::<Vec4>(Domain::Vertex, names::COLOR);
    assert_eq!(colors, Some(&[RED; 8][..]));
    let groups = mesh.values::<i32>(Domain::Face, names::GROUP);
    assert_eq!(groups, Some(&[1; 6][..]));
}

/// Coarser levels only show the first of the small faces.
#[test]
fn faces_hidden_on_a_level_stay_hidden_after_a_coarser_one() {
    let deep = with_level_count(&cube(), 2);
    let levels = Levels::new(&deep, 2);
    let plain = levels.raised(&deep, 2);
    let hidden = |mesh: &EditMesh| {
        let hidden = mesh.values::<bool>(Domain::Face, names::HIDDEN);
        hidden.map(<[bool]>::to_vec)
    };
    for face in 0..plain.count(Domain::Face) {
        let mut sculpted = plain.clone();
        sculpted.values_mut::<bool>(Domain::Face, names::HIDDEN)[face] = true;
        let kept = levels.sculpted(&deep, 2, &sculpted);
        let again = levels.sculpted(&kept, 1, &levels.raised(&kept, 1));
        assert_eq!(hidden(&levels.raised(&again, 2)), hidden(&sculpted));
        let again = with_base(&kept, &base_of(&kept));
        assert_eq!(hidden(&levels.raised(&again, 2)), hidden(&sculpted));
    }
    let mut sculpted = plain;
    sculpted
        .values_mut::<bool>(Domain::Face, names::HIDDEN)
        .fill(true);
    let kept = levels.sculpted(&deep, 2, &sculpted);
    let mut coarse = levels.raised(&kept, 1);
    coarse.remove_values(Domain::Face, names::HIDDEN);
    let shown = levels.sculpted(&kept, 1, &coarse);
    assert_eq!(hidden(&levels.raised(&shown, 2)), None);
}
