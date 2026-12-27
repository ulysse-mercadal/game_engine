use edit_mesh_types::{Domain, EditMesh, Topology};
use glam::{Mat3, Vec3, Vec4};
use mesh_testing::{ball, cube, grid, volume};
use sculpt_editor_types::SculptFilterKind;
use sculpt_filters_editor::filters;
use sculpt_types::{ClothFeel, FilterWork, SculptEdit, SculptFilter};
use std::sync::Arc;

/// A filter around the origin that nothing holds back.
///
/// # Arguments
///
/// * `id` - Its id, without the name of the feature.
/// * `mesh` - What it changes.
fn filter(id: &str, mesh: &EditMesh) -> SculptFilter {
    let id = format!("sculpt.filter_{id}");
    held(&filters().find(|kind| kind.id == id).unwrap(), mesh)
}

/// The same, for any filter.
///
/// # Arguments
///
/// * `kind` - The filter.
/// * `mesh` - What it changes.
fn held(kind: &SculptFilterKind, mesh: &EditMesh) -> SculptFilter {
    SculptFilter {
        effect: kind.effect,
        way: kind.way,
        center: Vec3::ZERO,
        color: Vec4::ZERO,
        cloth: ClothFeel::USUAL,
        down: Vec3::NEG_Y,
        goals: mesh.positions().iter().map(|place| *place * 0.8).collect(),
        seed: 3,
        axes: [true; 3],
        to_axes: Mat3::IDENTITY,
        free: vec![1.0; mesh.count(Domain::Vertex)],
        groups: vec![0; mesh.count(Domain::Face)],
    }
}

/// A filter that did nothing yet.
///
/// # Arguments
///
/// * `filter` - What it does.
/// * `mesh` - What it changes.
fn work(filter: SculptFilter, mesh: &EditMesh) -> FilterWork {
    let topology = Arc::new(Topology::new(mesh));
    FilterWork::new(filter, Arc::new(mesh.clone()), topology)
}

/// Where the vertices are after a filter of the shape.
///
/// # Arguments
///
/// * `work` - The filter.
/// * `amount` - How strong it is.
fn places(work: &mut FilterWork, amount: f32) -> Vec<Vec3> {
    match work.go_to(amount) {
        SculptEdit::Places(places) => places,
        other => panic!("{other:?}"),
    }
}

/// A mesh once it is filtered.
///
/// # Arguments
///
/// * `id` - The filter, without the name of the feature.
/// * `mesh` - The mesh.
/// * `amount` - How strong the filter is.
fn filtered(id: &str, mesh: &EditMesh, amount: f32) -> EditMesh {
    let places = places(&mut work(filter(id, mesh), mesh), amount);
    with_places(mesh, &places)
}

/// A mesh with its vertices somewhere else.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `places` - Where they are.
fn with_places(mesh: &EditMesh, places: &[Vec3]) -> EditMesh {
    let mut mesh = mesh.clone();
    mesh.positions_mut().copy_from_slice(places);
    mesh
}

/// A square of 2 by 2 around the origin, that a wave goes through.
fn wave() -> EditMesh {
    let flat = grid(20);
    let places = flat.positions().iter().map(|place| {
        let place = *place / 10.0 - Vec3::new(1.0, 0.0, 1.0);
        place.with_y((place.x * 3.0).sin() * 0.4)
    });
    with_places(&flat, &places.collect::<Vec<_>>())
}

/// How far vertices went, at most.
///
/// # Arguments
///
/// * `before` - Where they were.
/// * `after` - Where they are.
fn farthest(before: &[Vec3], after: &[Vec3]) -> f32 {
    let ways = before.iter().zip(after).map(|(a, b)| a.distance(*b));
    ways.fold(0.0, f32::max)
}

/// How far the vertices of a ball are from its middle: the least and the most.
///
/// # Arguments
///
/// * `mesh` - The ball.
fn radii(mesh: &EditMesh) -> [f32; 2] {
    let all = mesh.positions().iter().map(|place| place.length());
    all.fold([f32::MAX, 0.0], |[low, high], it| {
        [low.min(it), high.max(it)]
    })
}

/// A ball whose vertices are a little in or out.
fn rough() -> EditMesh {
    filtered("random", &ball(24), 0.3)
}

#[test]
fn every_filter_starts_from_nothing_and_leaves_what_is_protected() {
    let mesh = rough();
    for kind in filters().filter(|kind| !kind.changes_colors()) {
        let id = kind.id;
        let mut held = held(&kind, &mesh);
        let is_left = |face: u32| mesh.face_center(face).x < 0.0;
        let groups = (0..mesh.count(Domain::Face) as u32).map(|face| i32::from(is_left(face)));
        held.groups = groups.collect();
        held.free[..100].fill(0.0);
        held.free[100..200].fill(0.5);
        let mut work = work(held.clone(), &mesh);
        assert_eq!(places(&mut work, 0.0), mesh.positions(), "{id}");
        let after = places(&mut work, 0.1);
        assert_eq!(after[..100], mesh.positions()[..100], "{id}");
        assert_ne!(after[100..], mesh.positions()[100..], "{id}");
        assert!(after.iter().all(|place| place.is_finite()), "{id}");
    }
}

#[test]
fn an_amount_gives_the_same_whatever_came_before() {
    let mesh = rough();
    for id in ["smooth", "smooth_surface", "relax", "scale"] {
        let mut work = work(filter(id, &mesh), &mesh);
        let first = places(&mut work, 0.35);
        places(&mut work, 0.5);
        places(&mut work, -1.0);
        places(&mut work, 0.2);
        assert_eq!(places(&mut work, 0.35), first, "{id}");
    }
}

#[test]
fn a_vertex_only_goes_along_the_axes_that_are_on() {
    let mesh = ball(12);
    let mut held = filter("inflate", &mesh);
    held.axes = [true, false, false];
    let after = places(&mut work(held.clone(), &mesh), 1.0);
    for (before, after) in mesh.positions().iter().zip(&after) {
        assert!((after - before).with_x(0.0).length() < 1e-5);
    }
    held.to_axes = Mat3::from_rotation_z(std::f32::consts::FRAC_PI_2);
    let after = places(&mut work(held, &mesh), 1.0);
    for (before, after) in mesh.positions().iter().zip(&after) {
        assert!((after - before).with_y(0.0).length() < 1e-5);
    }
}

#[test]
fn smoothing_removes_relief_and_can_keep_the_volume() {
    let mesh = rough();
    let spread = |mesh: &EditMesh| radii(mesh)[1] - radii(mesh)[0];
    let [soft, kept] = ["smooth", "smooth_surface"].map(|id| filtered(id, &mesh, 1.0));
    assert!(spread(&soft) < spread(&mesh) * 0.5);
    assert!(spread(&kept) < spread(&mesh) * 0.8);
    let lost = |after: &EditMesh| volume(&mesh) - volume(after);
    assert!(lost(&soft) > 0.0 && lost(&kept).abs() < lost(&soft) * 0.5);
}

#[test]
fn a_stronger_relief_goes_further_from_the_smooth_surface() {
    let mesh = rough();
    let spread = |mesh: &EditMesh| radii(mesh)[1] - radii(mesh)[0];
    for id in ["sharpen", "details"] {
        assert!(
            spread(&filtered(id, &mesh, 0.5)) > spread(&mesh) * 1.3,
            "{id}"
        );
        assert!(spread(&filtered(id, &mesh, -0.2)) < spread(&mesh), "{id}");
    }
}

#[test]
fn relaxing_evens_the_faces_and_keeps_the_shape() {
    let flat = grid(8);
    let mut places = flat.positions().to_vec();
    let inside = |place: &Vec3| (1.0..=7.0).contains(&place.x) && (1.0..=7.0).contains(&place.z);
    for (index, place) in places
        .iter_mut()
        .enumerate()
        .filter(|(_, place)| inside(place))
    {
        place.y = 0.0;
        place.x += if index % 2 == 0 { 0.3 } else { -0.3 };
    }
    let uneven = with_places(&flat, &places);
    let even = filtered("relax", &uneven, 1.0);
    assert!(even.positions().iter().all(|place| place.y.abs() < 1e-5));
    let distance = |mesh: &EditMesh| {
        let lengths = mesh
            .edges()
            .iter()
            .map(|[a, b]| mesh.position(*a).distance(mesh.position(*b)));
        let lengths: Vec<_> = lengths.collect();
        lengths
            .iter()
            .map(|it| (it - 1.0).abs())
            .fold(0.0, f32::max)
    };
    assert!(distance(&even) < distance(&uneven) * 0.5);
}

#[test]
fn relaxing_keeps_a_wave_and_its_corners() {
    let mesh = wave();
    let off = |id: &str| {
        let after = filtered(id, &mesh, 2.0);
        let off = after
            .positions()
            .iter()
            .map(|it| (it.y - (it.x * 3.0).sin() * 0.4).abs());
        off.fold(0.0, f32::max)
    };
    let [relaxed, smoothed] = ["relax", "smooth"].map(off);
    assert!(relaxed < 0.02, "{relaxed}");
    assert!(smoothed > relaxed * 3.0, "{smoothed}");
    for id in ["relax", "smooth"] {
        let after = filtered(id, &mesh, 2.0);
        for corner in [0, 20, 420, 440] {
            assert_eq!(after.position(corner), mesh.position(corner));
        }
    }
}

#[test]
fn a_filter_that_does_the_opposite_stops_at_the_smooth_surface() {
    let mesh = rough();
    for id in ["sharpen", "details"] {
        let smooth = filtered(id, &mesh, -0.5);
        assert_eq!(filtered(id, &mesh, -3.0).positions(), smooth.positions());
    }
}

#[test]
fn a_vertex_that_is_nowhere_does_not_spoil_the_others() {
    let mut mesh = ball(12);
    mesh.positions_mut()[0] = Vec3::NAN;
    for kind in filters().filter(|kind| !kind.changes_colors()) {
        let after = places(&mut work(held(&kind, &mesh), &mesh), 0.5);
        assert!(
            after[1..].iter().all(|place| place.is_finite()),
            "{}",
            kind.id
        );
    }
}

#[test]
fn only_the_borders_of_the_groups_are_relaxed() {
    let mesh = grid(8);
    let mut held = filter("relax_groups", &mesh);
    let center = |face: usize| mesh.face_center(face as u32);
    for (face, group) in held.groups.iter_mut().enumerate() {
        let step = if (center(face).z as u32).is_multiple_of(2) {
            3.0
        } else {
            5.0
        };
        *group = i32::from(center(face).x > step);
    }
    let groups = held.groups.clone();
    let after = places(&mut work(held, &mesh), 0.5);
    let topology = Topology::new(&mesh);
    let places = mesh.positions().iter().zip(&after);
    let mut moved = 0;
    for (vertex, _) in (0..).zip(places).filter(|(_, (a, b))| a != b) {
        let mut around = topology
            .vertex_faces(vertex)
            .map(|face| groups[face as usize]);
        let first = around.next();
        assert!(around.any(|group| Some(group) != first));
        assert!(
            topology
                .vertex_edges(vertex)
                .iter()
                .all(|edge| topology.edge_faces(*edge).count() == 2)
        );
        moved += 1;
    }
    assert!(moved > 8);
}

#[test]
fn the_whole_shape_changes_around_the_pivot() {
    let mesh = cube();
    let larger = filtered("scale", &mesh, 1.0);
    assert!((volume(&larger) / volume(&mesh) - 8.0).abs() < 1e-3);
    let mut held = filter("scale", &mesh);
    held.center = mesh.position(0);
    assert_eq!(places(&mut work(held, &mesh), 0.5)[0], mesh.position(0));
    let long = with_places(
        &ball(12),
        &ball(12)
            .positions()
            .iter()
            .map(|it| *it * Vec3::new(1.0, 3.0, 1.0))
            .collect::<Vec<_>>(),
    );
    let [low, high] = radii(&filtered("sphere", &long, 1.0));
    assert!(high - low < 1e-3 && low > 1.0);
    let ball = ball(12);
    assert!(volume(&filtered("inflate", &ball, 0.5)) > volume(&ball));
    assert!(volume(&filtered("inflate", &ball, -0.5)) < volume(&ball));
    assert!(farthest(ball.positions(), filtered("random", &ball, 1.0).positions()) > 0.05);
}
