use edit_mesh_types::{Domain, EditMesh};
use glam::Vec3;
use mesh_testing::{ball, grid};
use sculpt_types::{DabPlace, DrawnSurface, Reach, SculptBrush, SculptStroke, SculptSurface};

/// Raises the surface.
const RAISE: SculptBrush = SculptBrush {
    effect: |_, dab| dab.normal * dab.place.radius * dab.strength * dab.share,
    reach: Reach::Below,
    passes: 1,
    settles: false,
    falloff: |distance| 1.0 - distance,
    strength: 1.0,
    share: 1.0,
    symmetry: [false; 3],
};

/// Moves the surface along.
const GRAB: SculptBrush = SculptBrush {
    effect: |_, dab| dab.place.drag,
    reach: Reach::Start,
    ..RAISE
};

/// Removes bumps.
const SMOOTH: SculptBrush = SculptBrush {
    effect: |sample, dab| (sample.around - sample.position) * dab.strength,
    settles: true,
    falloff: |_| 1.0,
    ..RAISE
};

/// A brush that did not move yet.
///
/// # Arguments
///
/// * `center` - Where it is.
/// * `radius` - Its size.
fn at(center: Vec3, radius: f32) -> DabPlace {
    DabPlace {
        center,
        radius,
        ..DabPlace::default()
    }
}

/// The mesh once a brush touched it.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `brush` - The brush.
/// * `places` - Where it is each time.
fn sculpt(mesh: &EditMesh, brush: SculptBrush, places: &[DabPlace]) -> EditMesh {
    let mut surface = SculptSurface::new(mesh);
    let mut stroke = SculptStroke::new(brush);
    for place in places {
        stroke.touch(&mut surface, *place);
    }
    surface.mesh().clone()
}

#[test]
fn a_brush_is_the_strongest_at_its_center() {
    let mesh = grid(8);
    let center = Vec3::new(4.0, 0.0, 4.0);
    let sculpted = sculpt(&mesh, RAISE, &[at(center, 2.5)]);
    for (before, after) in mesh.positions().iter().zip(sculpted.positions()) {
        let distance = before.distance(center) / 2.5;
        let height = 2.5 * (1.0 - distance.min(1.0));
        assert!(after.distance(*before + Vec3::Y * height) < 1e-5);
    }
    let down = SculptBrush {
        strength: -1.0,
        ..RAISE
    };
    let sculpted = sculpt(&mesh, down, &[at(center, 2.5)]);
    let lowest = sculpted.positions().iter().map(|it| it.y);
    assert_eq!(lowest.fold(0.0, f32::min), -2.5);
}

#[test]
fn a_brush_that_moves_the_surface_along_holds_what_it_touched_first() {
    let mesh = grid(8);
    let center = Vec3::new(4.0, 0.0, 4.0);
    let to = |drag: Vec3| DabPlace {
        center: center + drag,
        drag,
        ..at(center, 2.0)
    };
    let steps = [Vec3::ZERO, Vec3::X * 9.0, Vec3::Y];
    let sculpted = sculpt(&mesh, GRAB, &steps.map(to));
    let once = sculpt(&mesh, GRAB, &[to(Vec3::ZERO), to(Vec3::Y)]);
    assert_eq!(sculpted, once);
    assert!(sculpted.positions().contains(&(center + Vec3::Y)));
}

#[test]
fn every_side_of_a_symmetry_is_sculpted() {
    let mesh = ball(24);
    let brush = SculptBrush {
        symmetry: [true, true, false],
        ..RAISE
    };
    let center = Vec3::new(0.5, 0.6, 0.6);
    let sculpted = sculpt(&mesh, brush, &[at(center, 0.4), at(center * 0.9, 0.4)]);
    let sides = [Vec3::new(-1.0, 1.0, 1.0), Vec3::new(1.0, -1.0, 1.0)];
    for position in sculpted.positions() {
        for side in sides {
            let mut others = sculpted.positions().iter();
            assert!(others.any(|other| other.distance(*position * side) < 1e-3));
        }
    }
    let changed = mesh.positions().iter().zip(sculpted.positions());
    assert!(changed.filter(|(a, b)| a != b).count() > 8);
}

#[test]
fn a_vertex_does_not_go_past_its_neighbors_when_two_sides_meet() {
    let mut mesh = grid(4);
    for position in mesh.positions_mut() {
        *position -= Vec3::new(2.0, 0.0, 2.0);
    }
    let middle = mesh.positions().iter().position(|it| *it == Vec3::ZERO);
    let middle = middle.unwrap();
    mesh.positions_mut()[middle].y = 1.0;
    let brush = SculptBrush {
        symmetry: [true; 3],
        ..SMOOTH
    };
    let sculpted = sculpt(&mesh, brush, &[at(Vec3::Y, 1.1)]);
    assert!(sculpted.position(middle as u32).length() < 1e-6);
}

#[test]
fn smoothing_does_not_shrink_a_border() {
    let mesh = grid(4);
    let sculpted = sculpt(&mesh, SMOOTH, &[at(Vec3::ZERO, 99.0)]);
    let corners = [Vec3::X, Vec3::Z].map(|side| side * 2.0);
    for place in corners {
        assert!(
            sculpted
                .positions()
                .iter()
                .any(|it| it.distance(place) < 1e-6)
        );
    }
}

#[test]
fn nothing_happens_where_there_is_no_surface() {
    let mesh = grid(2);
    for brush in [RAISE, GRAB, SMOOTH] {
        let far = at(Vec3::Y * 9.0, 1.0);
        assert_eq!(sculpt(&mesh, brush, &[far]).positions(), mesh.positions());
    }
}

#[test]
fn a_surface_can_go_back_to_what_it_was() {
    let mesh = ball(16);
    let mut surface = SculptSurface::new(&mesh);
    let mut stroke = SculptStroke::new(RAISE);
    let mut changed = stroke.touch(&mut surface, at(Vec3::X, 0.8));
    assert_ne!(surface.mesh().positions(), mesh.positions());
    let mut back = surface.move_to(&mesh);
    changed.sort_unstable();
    back.sort_unstable();
    assert_eq!(changed, back);
    assert_eq!(surface.mesh().positions(), mesh.positions());
    let normals = SculptSurface::new(&mesh);
    let mut vertices = 0..mesh.count(Domain::Vertex) as u32;
    assert!(vertices.all(|it| surface.normal(it) == normals.normal(it)));
}

#[test]
#[ignore = "only tells how long it takes"]
fn time() {
    let mesh = grid(1000);
    let mut surface = SculptSurface::new(&mesh);
    let corners = mesh.parts_to_move(|_| true).remove(0).corners;
    let drawn = DrawnSurface::new(&surface, &[&corners]);
    for (brush, name) in [(RAISE, "raise"), (SMOOTH, "smooth"), (GRAB, "grab")] {
        let mut stroke = SculptStroke::new(brush);
        for radius in [20.0, 50.0, 150.0] {
            let start = std::time::Instant::now();
            let center = Vec3::new(500.0, 0.0, 500.0);
            let changed = stroke.touch(&mut surface, at(center, radius));
            let touched = start.elapsed();
            drawn.redraw(&surface, &changed);
            let all = start.elapsed();
            println!(
                "{name}, {} vertices: {touched:?}, drawn {all:?}",
                changed.len()
            );
        }
    }
}
