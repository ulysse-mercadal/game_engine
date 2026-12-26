use edit_mesh_types::{Domain, EditMesh, names};
use glam::Vec3;
use mesh_testing::{ball, grid};
use sculpt_types::{
    DabPlace, DrawnSource, DrawnSurface, Facing, Footprint, Guard, Mark, Paint, PenUse, Reach,
    SculptBrush, SculptPlane, SculptStroke, SculptSurface, SculptSymmetry, groups_of,
    is_same_sculpture, mask_of, smooth,
};

/// Raises the surface.
const RAISE: SculptBrush = SculptBrush {
    effect: |_, dab| dab.normal * dab.place.radius * dab.strength * dab.share,
    mark: None,
    reads_groups: false,
    slides: false,
    reach: Reach::Below,
    footprint: Footprint::Ball,
    grip: None,
    cloth: None,
    passes: 1,
    hardness: 0.0,
    smoothing: 0.0,
    is_front_only: false,
    plane: SculptPlane::USUAL,
    own: [0.0; 2],
    reads_start: false,
    builds_up: true,
    paint: Paint::WHITE,
    pen: PenUse {
        strength: false,
        radius: false,
        smoothing: false,
        hardness: false,
    },
    falloff: |distance| 1.0 - distance,
    strength: 1.0,
    share: 1.0,
    symmetry: SculptSymmetry::NONE,
};

/// Moves the surface along.
const GRAB: SculptBrush = SculptBrush {
    effect: |_, dab| dab.place.drag,
    reach: Reach::Start,
    ..RAISE
};

/// Removes bumps.
const SMOOTH: SculptBrush = SculptBrush {
    effect: smooth,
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

/// A symmetry that only mirrors.
///
/// # Arguments
///
/// * `axes` - Along which axes.
fn mirror(axes: [bool; 3]) -> SculptSymmetry {
    SculptSymmetry {
        mirror: axes,
        ..SculptSymmetry::NONE
    }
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
        symmetry: mirror([true, true, false]),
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
        symmetry: mirror([true; 3]),
        ..SMOOTH
    };
    let sculpted = sculpt(&mesh, brush, &[at(Vec3::Y, 1.1)]);
    assert!(sculpted.position(middle as u32).length() < 1e-6);
}

/// Both sides touch what is on the axis, that moves as without a symmetry.
#[test]
fn what_is_between_two_sides_moves_once() {
    let mut mesh = grid(8);
    for position in mesh.positions_mut() {
        *position -= Vec3::new(4.0, 0.0, 4.0);
    }
    let place = DabPlace {
        drag: Vec3::Y,
        ..at(Vec3::ZERO, 2.5)
    };
    for brush in [RAISE, GRAB] {
        let alone = sculpt(&mesh, brush, &[place]);
        for symmetry in [[true, false, false], [true, false, true]] {
            let both = sculpt(
                &mesh,
                SculptBrush {
                    symmetry: mirror(symmetry),
                    ..brush
                },
                &[place],
            );
            for (one, other) in alone.positions().iter().zip(both.positions()) {
                assert!(one.distance(*other) < 1e-5, "{one} {other}");
            }
        }
    }
}

#[test]
fn smoothing_does_not_shrink_a_border() {
    let mesh = grid(4);
    let sculpted = sculpt(&mesh, SMOOTH, &[at(Vec3::ZERO, 99.0)]);
    for (before, after) in mesh.positions().iter().zip(sculpted.positions()) {
        assert!(before.distance(*after) < 1e-6, "{before} {after}");
    }
}

#[test]
fn an_edge_without_a_face_does_not_attract_the_surface() {
    let grid = grid(4);
    let middle = Vec3::new(2.0, 0.0, 2.0);
    let vertex = grid.positions().iter().position(|it| *it == middle);
    let mut positions = grid.positions().to_vec();
    let end = positions.len() as u32;
    positions.push(Vec3::Y * 10.0);
    let faces = 0..grid.count(Domain::Face) as u32;
    let faces: Vec<Vec<u32>> = faces.map(|it| grid.face(it).vertices().collect()).collect();
    let wire = [vertex.unwrap() as u32, end];
    let mesh = EditMesh::new(positions, &faces, &[wire]).unwrap();
    let sculpted = sculpt(&mesh, SMOOTH, &[at(middle, 0.5)]);
    assert!(sculpted.position(wire[0]).distance(middle) < 1e-6);
}

#[test]
fn a_plane_stays_where_the_stroke_found_the_surface() {
    let mut mesh = grid(20);
    for position in mesh.positions_mut() {
        position.y = if position.x < 10.0 { 50.5 } else { 51.5 };
    }
    let read = |plane: SculptPlane, start: Vec3| {
        let brush = SculptBrush {
            effect: |_, dab| dab.normal * (dab.middle.y - 50.0),
            falloff: |_| 1.0,
            plane,
            ..RAISE
        };
        let end = at(Vec3::new(15.0, 51.5, 10.0), 0.5);
        let sculpted = sculpt(&mesh, brush, &[at(start, 0.5), end]);
        let index = mesh
            .positions()
            .iter()
            .position(|it| it.x == 15.0 && it.z == 10.0);
        let index = index.unwrap() as u32;
        sculpted.position(index) - mesh.position(index)
    };
    let usual = SculptPlane::USUAL;
    let first = Vec3::new(5.0, 50.5, 10.0);
    let keeps = SculptPlane {
        keeps_middle: true,
        ..usual
    };
    assert!((read(usual, first).length() - 1.5).abs() < 1e-3);
    assert!((read(keeps, first).length() - 0.5).abs() < 1e-3);
    let beside = Vec3::new(5.0, 0.0, 10.0);
    assert!((read(keeps, beside).length() - 1.5).abs() < 1e-3);
    let steady = SculptPlane {
        steadiness: 0.9,
        ..usual
    };
    assert!((read(steady, beside).length() - 1.5).abs() < 1e-3);
    let up = SculptPlane {
        facing: Facing::Y,
        ..usual
    };
    assert!(read(up, first).distance(Vec3::Y * 1.5) < 1e-3);
}

#[test]
fn a_brush_touches_what_is_in_its_footprint() {
    let mesh = ball(48);
    let count = |footprint, view, is_front_only| {
        let brush = SculptBrush {
            falloff: |_| 1.0,
            footprint,
            is_front_only,
            ..RAISE
        };
        let place = DabPlace {
            view,
            ..at(Vec3::Y, 0.4)
        };
        let sculpted = sculpt(&mesh, brush, &[place]);
        let ends = mesh.positions().iter().zip(sculpted.positions());
        let moved = ends.filter(|(from, to)| from != to).map(|(from, _)| from.y);
        moved.fold([0, 0], |[up, down], y| {
            if y > 0.0 {
                [up + 1, down]
            } else {
                [up, down + 1]
            }
        })
    };
    let [up, down] = count(Footprint::Ball, Vec3::Y, false);
    assert!(up > 0 && down == 0);
    let [up, down] = count(Footprint::Circle, Vec3::Y, false);
    assert!(up > 0 && down == up);
    assert_eq!(count(Footprint::Circle, Vec3::Y, true), [up, 0]);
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
    let mut changed = stroke.touch(&mut surface, at(Vec3::X, 0.8)).moved;
    assert_ne!(surface.mesh().positions(), mesh.positions());
    let mut back = surface.move_to(&mesh).moved;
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
    let part = mesh.parts_to_move(|_| true).remove(0);
    let source = DrawnSource {
        corners: &part.corners,
        faces: &part.faces,
    };
    let drawn = DrawnSurface::new(&surface, &[source]);
    let flat = SculptBrush {
        builds_up: false,
        ..RAISE
    };
    let brushes = [
        (RAISE, "raise"),
        (flat, "raise from the start"),
        (SMOOTH, "smooth"),
        (GRAB, "grab"),
    ];
    for (brush, name) in brushes {
        let mut stroke = SculptStroke::new(brush);
        for radius in [20.0, 50.0, 150.0] {
            let start = std::time::Instant::now();
            let center = Vec3::new(500.0, 0.0, 500.0);
            let changed = stroke.touch(&mut surface, at(center, radius)).moved;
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

/// How high the vertices at some distances of the center are, once a brush went ten times at the same place.
///
/// # Arguments
///
/// * `brush` - The brush. It has a radius of 6.
fn pile(brush: SculptBrush) -> [f32; 4] {
    let mut surface = SculptSurface::new(&grid(32));
    let mut stroke = SculptStroke::new(brush);
    let height =
        |surface: &SculptSurface, distance: u32| surface.position(16 * 33 + 16 + distance).y;
    for _ in 0..10 {
        let top = height(&surface, 0);
        stroke.touch(&mut surface, at(Vec3::new(16.0, top, 16.0), 6.0));
    }
    [0, 3, 5, 7].map(|distance| height(&surface, distance))
}

#[test]
fn relief_only_builds_up_where_the_user_wants_it() {
    let soft = SculptBrush {
        effect: |_, dab| Vec3::Y * dab.place.radius * dab.strength,
        strength: 0.2,
        ..RAISE
    };
    let once = SculptBrush {
        builds_up: false,
        ..soft
    };
    let straight = [12.0, 6.0, 2.0, 0.0];
    for (height, expected) in pile(once).into_iter().zip(straight) {
        assert!((height - expected).abs() < 1e-3, "{height}, not {expected}");
    }
    let piled = pile(soft);
    assert!(piled[2] < 1.0, "{piled:?}");
}

/// A brush that stops or shakes goes on where it went.
#[test]
fn a_brush_keeps_its_way() {
    let along = SculptBrush {
        effect: |_, dab| dab.ahead,
        falloff: |_| 1.0,
        builds_up: true,
        ..RAISE
    };
    let mesh = grid(16);
    let center = Vec3::new(8.0, 0.0, 8.0);
    let way = |motions: &[Vec3]| {
        let place = |motion: &Vec3| DabPlace {
            motion: *motion,
            ..at(center, 0.5)
        };
        let places: Vec<_> = motions.iter().map(place).collect();
        let mut surface = SculptSurface::new(&mesh);
        let mut stroke = SculptStroke::new(along);
        let mut last = Vec3::ZERO;
        for place in places {
            let mut fresh = surface.clone();
            stroke.touch(&mut fresh, place);
            last = fresh.position(8 * 17 + 8) - center;
            surface = SculptSurface::new(&mesh);
        }
        last
    };
    assert!(way(&[Vec3::X, Vec3::ZERO]).distance(Vec3::X) < 1e-5);
    let shaken = way(&[Vec3::X, Vec3::new(0.0, 0.0, 0.02)]);
    assert!(shaken.x > 0.95, "{shaken}");
    assert!(way(&[Vec3::X, Vec3::Z]).distance(Vec3::Z) < 1e-5);
}

#[test]
fn a_stroke_that_is_taken_back_starts_again_from_the_same_surface() {
    let mesh = ball(24);
    let brush = SculptBrush {
        smoothing: 0.5,
        symmetry: mirror([true, false, false]),
        ..RAISE
    };
    let mut surface = SculptSurface::new(&mesh);
    let mut stroke = SculptStroke::new_with_return(brush);
    let places = [Vec3::new(0.3, 0.9, 0.0), Vec3::new(0.9, 0.3, 0.2)];
    stroke.touch(&mut surface, at(places[0], 0.4));
    let changed = stroke.take_back(&mut surface);
    assert_eq!(*surface.mesh(), mesh);
    assert!(!changed.is_empty());
    stroke.touch(&mut surface, at(places[1], 0.4));
    let once = sculpt(&mesh, brush, &[at(places[1], 0.4)]);
    assert_eq!(*surface.mesh(), once);
}

#[test]
fn a_pen_that_is_pushed_softly_does_less() {
    let mesh = grid(16);
    let touched = |pen: PenUse, pressure: f32| {
        let place = DabPlace {
            pressure,
            ..at(Vec3::new(8.0, 0.0, 8.0), 6.0)
        };
        let sculpted = sculpt(&mesh, SculptBrush { pen, ..RAISE }, &[place]);
        let heights = sculpted.positions().iter().map(|it| it.y);
        let highest = heights.clone().fold(0.0, f32::max);
        (highest, heights.filter(|height| *height > 0.0).count())
    };
    let strength = PenUse {
        strength: true,
        ..PenUse::default()
    };
    let radius = PenUse {
        radius: true,
        ..PenUse::default()
    };
    let (highest, count) = touched(PenUse::default(), 0.5);
    assert_eq!(touched(strength, 0.5), (highest * 0.5, count));
    assert_eq!(touched(strength, 1.0), (highest, count));
    assert!(touched(radius, 0.5).1 < count / 3);
}

#[test]
fn copies_go_around_an_axis() {
    let mut mesh = grid(40);
    for position in mesh.positions_mut() {
        *position -= Vec3::new(20.0, 0.0, 20.0);
    }
    let brush = SculptBrush {
        symmetry: SculptSymmetry {
            copies: [1, 4, 1],
            ..SculptSymmetry::NONE
        },
        ..RAISE
    };
    let place = DabPlace {
        motion: Vec3::X,
        ..at(Vec3::new(10.0, 0.0, 3.0), 3.0)
    };
    let sculpted = sculpt(&mesh, brush, &[place]);
    let height = |x: f32, z: f32| {
        let place = |it: &&Vec3| it.x == x && it.z == z;
        sculpted.positions().iter().find(place).unwrap().y
    };
    for (x, z) in [(10.0, 3.0), (3.0, -10.0), (-10.0, -3.0), (-3.0, 10.0)] {
        assert!((height(x, z) - 3.0).abs() < 1e-3, "{x} {z}");
    }
    assert_eq!(height(-10.0, 3.0), height(10.0, -3.0));
}

#[test]
fn a_locked_axis_does_not_move_and_a_repeated_one_moves_everywhere() {
    let mesh = grid(20);
    let brush = SculptBrush {
        effect: |_, _| Vec3::ONE,
        falloff: |_| 1.0,
        symmetry: SculptSymmetry {
            locked: [true, false, false],
            repeated: [true, false, false],
            distance: Vec3::splat(6.0),
            ..SculptSymmetry::NONE
        },
        ..RAISE
    };
    let sculpted = sculpt(&mesh, brush, &[at(Vec3::new(8.0, 0.0, 10.0), 1.5)]);
    let ends = mesh.positions().iter().zip(sculpted.positions());
    let moved = ends.filter(|(from, to)| from != to);
    let mut middles: Vec<_> = moved
        .inspect(|(from, to)| assert_eq!(**to - **from, Vec3::new(0.0, 1.0, 1.0)))
        .filter(|(from, _)| from.z == 10.0)
        .map(|(from, _)| from.x)
        .collect();
    middles.sort_by(f32::total_cmp);
    let expected = [1.0, 2.0, 3.0, 7.0, 8.0, 9.0, 13.0, 14.0, 15.0, 19.0, 20.0];
    assert_eq!(middles, expected);
}

/// Protects what it touches.
const PROTECT: SculptBrush = SculptBrush {
    mark: Some(Mark::Mask(|_, dab| dab.strength * dab.share)),
    ..RAISE
};

#[test]
fn a_brush_protects_a_vertex_at_most_once() {
    let mesh = grid(8);
    let center = Vec3::new(4.0, 0.0, 4.0);
    let half = SculptBrush {
        strength: 0.5,
        ..PROTECT
    };
    let once = sculpt(&mesh, half, &[at(center, 2.5)]);
    assert_eq!(once.positions(), mesh.positions());
    for (place, value) in mesh.positions().iter().zip(mask_of(&once)) {
        let distance = place.distance(center) / 2.5;
        assert!((value - 0.5 * (1.0 - distance.min(1.0))).abs() < 1e-5);
    }
    let often = sculpt(&mesh, PROTECT, &[at(center, 2.5); 5]);
    let largest = mask_of(&often).into_iter().fold(0.0, f32::max);
    assert_eq!(largest, 1.0);
    let release = SculptBrush {
        strength: -1.0,
        ..PROTECT
    };
    let free = sculpt(&often, release, &[at(center, 9.0); 20]);
    let near = free.positions().iter().zip(mask_of(&free));
    let mut near = near.filter(|(place, _)| place.distance(center) < 3.0);
    assert!(near.all(|(_, value)| value == 0.0));
}

#[test]
fn what_is_protected_does_not_move() {
    let mut mesh = grid(8);
    let center = Vec3::new(4.0, 0.0, 4.0);
    let free = sculpt(&mesh, RAISE, &[at(center, 3.0)]);
    let values = mesh.positions().iter().map(|it| it.x / 8.0).collect();
    mesh.set_values::<f32>(Domain::Vertex, names::MASK, values)
        .unwrap();
    let kept = sculpt(&mesh, RAISE, &[at(center, 3.0)]);
    for (free, kept) in free.positions().iter().zip(kept.positions()) {
        let expected = free.y * (1.0 - free.x / 8.0);
        assert!((kept.y - expected).abs() < 1e-5, "{kept} for {expected}");
    }
    mesh.values_mut::<f32>(Domain::Vertex, names::MASK)
        .fill(1.0);
    for brush in [RAISE, GRAB, SMOOTH] {
        let to = DabPlace {
            drag: Vec3::Y,
            ..at(center, 3.0)
        };
        assert_eq!(sculpt(&mesh, brush, &[at(center, 3.0), to]), mesh);
    }
}

#[test]
fn a_stroke_that_protects_is_taken_back() {
    let mesh = ball(24);
    let mut surface = SculptSurface::new(&mesh);
    let brush = SculptBrush {
        symmetry: mirror([true, false, false]),
        ..PROTECT
    };
    let mut stroke = SculptStroke::new_with_return(brush);
    let place = at(Vec3::X, 0.5);
    let touched = stroke.touch(&mut surface, place);
    let values = surface.mask().unwrap();
    let [near, far] = [Vec3::X, -Vec3::X].map(|side| {
        let sides = mesh.positions().iter().zip(values);
        let side = sides.filter(|(it, _)| it.distance(side) < 0.5);
        side.map(|(_, value)| value).sum::<f32>()
    });
    assert!(near > 0.0 && (near - far).abs() < 1e-3, "{near}, {far}");
    assert!(touched.moved.is_empty());
    let back = stroke.take_back(&mut surface);
    let [touched, back] = [touched, back].map(|mut change| {
        change.masked.sort_unstable();
        change
    });
    assert_eq!(back, touched);
    assert!(is_same_sculpture(surface.mesh(), &mesh));
    surface.tidy();
    assert_eq!(*surface.mesh(), mesh);
}

/// Puts faces together.
const GROUP: SculptBrush = SculptBrush {
    mark: Some(Mark::Group),
    ..RAISE
};

/// The same, in the group that is there.
const GO_ON: SculptBrush = SculptBrush {
    strength: -1.0,
    ..GROUP
};

#[test]
fn a_stroke_puts_the_faces_that_it_touches_in_a_group() {
    let mesh = grid(8);
    let place = |x: f32| at(Vec3::new(x, 0.0, 4.0), 1.2);
    let one = sculpt(&mesh, GROUP, &[place(2.0), place(3.0)]);
    assert_eq!(one.positions(), mesh.positions());
    let groups = groups_of(&one);
    for (face, group) in (0..).zip(&groups) {
        let middle = mesh.face_center(face);
        let is_near = [2.0, 3.0]
            .iter()
            .any(|x| middle.distance(place(*x).center) < 1.2);
        assert_eq!(*group, i32::from(is_near), "{middle}");
    }
    let two = sculpt(&one, GROUP, &[place(6.0)]);
    assert_eq!(groups_of(&two).iter().max(), Some(&2));
    let more = groups_of(&sculpt(&two, GO_ON, &[place(3.0), place(5.0)]));
    assert!(more.iter().filter(|group| **group == 1).count() > groups.iter().sum::<i32>() as usize);
    let less = groups_of(&sculpt(&one, GO_ON, &[place(6.0), place(3.0)]));
    assert!(less.iter().sum::<i32>() < groups.iter().sum());
}

#[test]
fn a_stroke_that_groups_is_taken_back() {
    let mesh = ball(24);
    let mut surface = SculptSurface::new(&mesh);
    let brush = SculptBrush {
        symmetry: mirror([true, false, false]),
        ..GROUP
    };
    let mut stroke = SculptStroke::new_with_return(brush);
    let mut touched = stroke.touch(&mut surface, at(Vec3::X, 0.5));
    let groups = surface.groups().unwrap();
    let faces = (0..).zip(groups).filter(|(_, group)| **group > 0);
    let sides = faces.map(|(face, _)| mesh.face_center(face).x.signum() as i32);
    assert_eq!(sides.sum::<i32>(), 0);
    let mut back = stroke.take_back(&mut surface);
    touched.grouped.sort_unstable();
    back.grouped.sort_unstable();
    assert_eq!(touched, back);
    surface.tidy();
    assert_eq!(*surface.mesh(), mesh);
}

#[test]
fn the_border_of_a_group_knows_its_neighbors() {
    let mut mesh = grid(4);
    let is_left = |face: u32| mesh.face_center(face).x < 2.0;
    let faces = 0..mesh.count(Domain::Face) as u32;
    let groups = faces.map(|face| i32::from(is_left(face))).collect();
    mesh.set_values::<i32>(Domain::Face, names::GROUP, groups)
        .unwrap();
    let surface = SculptSurface::new(&mesh);
    for (vertex, place) in (0..).zip(mesh.positions()) {
        let along = surface.along_groups(vertex);
        let is_inside = place.z > 0.0 && place.z < 4.0;
        assert_eq!(along.is_some(), place.x == 2.0 && is_inside, "{place}");
        assert!(along.is_none_or(|middle| middle.distance(*place) < 1e-6));
    }
}

/// Goes to the middle of the border of a group.
const RELAX: SculptBrush = SculptBrush {
    effect: |sample, dab| {
        let way = sample.along_groups.map(|it| it - sample.now.position);
        way.unwrap_or_default() * dab.strength
    },
    reads_groups: true,
    passes: 4,
    strength: 0.5,
    ..RAISE
};

#[test]
fn a_border_gets_flat_after_several_passes() {
    let mut mesh = grid(12);
    let is_left = |face: u32| mesh.face_center(face).x < 6.0;
    let groups = (0..mesh.count(Domain::Face) as u32).map(|face| i32::from(is_left(face)));
    let groups = groups.collect();
    mesh.set_values::<i32>(Domain::Face, names::GROUP, groups)
        .unwrap();
    let away = |place: &Vec3| {
        if (place.z as u32).is_multiple_of(2) {
            0.2
        } else {
            -0.2
        }
    };
    for place in mesh.positions_mut() {
        place.x += if place.x == 6.0 { away(place) } else { 0.0 };
    }
    let after = sculpt(&mesh, RELAX, &[at(Vec3::new(6.0, 0.0, 6.0), 3.0)]);
    let middle = after
        .positions()
        .iter()
        .find(|it| it.distance(Vec3::new(6.0, 0.0, 6.0)) < 0.3);
    assert!((middle.unwrap().x - 6.0).abs() < 0.05, "{middle:?}");
}

/// The brush is smaller than the face, so that it touches no vertex and no middle.
#[test]
fn a_small_brush_puts_the_face_below_it_in_a_group() {
    let mesh = grid(3);
    let place = at(Vec3::new(1.3, 0.0, 1.3), 0.1);
    let one = groups_of(&sculpt(&mesh, GROUP, &[place]));
    let found: Vec<_> = (0..).zip(&one).filter(|(_, group)| **group > 0).collect();
    assert_eq!(found.len(), 1);
    assert!(
        mesh.face_center(found[0].0)
            .distance(Vec3::new(1.5, 0.0, 1.5))
            < 0.1
    );
}

#[test]
fn what_is_protected_stays_in_its_group() {
    let mut mesh = grid(8);
    mesh.values_mut::<f32>(Domain::Vertex, names::MASK)
        .fill(1.0);
    let place = at(Vec3::new(4.0, 0.0, 4.0), 2.0);
    assert_eq!(sculpt(&mesh, GROUP, &[place]), mesh);
}

/// A guard that only leaves what is up to a place along X.
const LEFT: Guard = Guard {
    effect: |input| {
        let place = |vertex: u32| input.surface.position(vertex);
        input.vertices(|vertex| f32::from(u8::from(place(vertex).x <= input.value)))
    },
    value: 4.0,
};

/// The first guard would stop as soon as the surface moves, if it was asked again.
#[test]
fn a_guard_keeps_the_same_part_for_the_whole_stroke() {
    let mesh = grid(8);
    let flat = Guard {
        effect: |input| {
            let place = |vertex: u32| input.surface.position(vertex);
            input.vertices(|vertex| f32::from(u8::from(place(vertex).y == 0.0)))
        },
        value: 0.0,
    };
    let sculpted = |guards: Vec<Guard>| {
        let mut surface = SculptSurface::new(&mesh);
        let mut stroke = SculptStroke::new(RAISE).with_guards(guards);
        for _ in 0..3 {
            stroke.touch(&mut surface, at(Vec3::new(4.0, 0.0, 4.0), 2.5));
        }
        surface.mesh().clone()
    };
    let all = sculpted(Vec::new());
    assert_eq!(sculpted(vec![flat]), all);
    let left = sculpted(vec![flat, LEFT]);
    let ends = mesh.positions().iter().zip(all.positions());
    for ((before, all), left) in ends.zip(left.positions()) {
        let has_moved = before.x <= 4.0 && all != before;
        assert_eq!(left != before, has_moved, "{before}");
    }
}

#[test]
fn a_guard_keeps_faces_in_their_groups() {
    let mesh = grid(8);
    let mut surface = SculptSurface::new(&mesh);
    let mut stroke = SculptStroke::new(GROUP).with_guards(vec![LEFT]);
    stroke.touch(&mut surface, at(Vec3::new(4.0, 0.0, 4.0), 2.5));
    let groups = groups_of(surface.mesh());
    assert!(groups.contains(&1));
    for (face, group) in (0..).zip(groups) {
        assert!(group == 0 || mesh.face_center(face).x < 4.0);
    }
}

/// Another group whose corners are all around the first one is still another group.
#[test]
fn a_guard_that_looks_at_faces_keeps_a_group_of_one_face() {
    let mut mesh = grid(8);
    let middle = Vec3::new(3.5, 0.0, 3.5);
    let faces = 0..mesh.count(Domain::Face) as u32;
    let is_there = |face: &u32| mesh.face_center(*face).distance(middle) < 0.1;
    let other = faces.clone().find(is_there).unwrap() as usize;
    mesh.values_mut::<i32>(Domain::Face, names::GROUP)[other] = 5;
    let mut surface = SculptSurface::new(&mesh);
    let same_group = Guard {
        effect: |input| {
            let own = input.surface.group(input.face);
            input.faces(|face| input.surface.group(face) == own)
        },
        value: 0.0,
    };
    let mut stroke = SculptStroke::new(GROUP).with_guards(vec![same_group]);
    stroke.touch(&mut surface, at(Vec3::new(5.5, 0.0, 3.5), 3.0));
    let groups = groups_of(surface.mesh());
    assert_eq!(groups[other], 5);
    assert!(groups.iter().filter(|group| **group == 6).count() > 4);
}

/// Only leaves what is on the same side along X as where the stroke starts.
const SAME_SIDE: Guard = Guard {
    effect: |input| {
        let own = input.surface.mesh().face_center(input.face).x;
        input.vertices(|vertex| f32::from(u8::from(input.surface.position(vertex).x * own > 0.0)))
    },
    value: 0.0,
};

#[test]
fn a_guard_starts_on_each_side_and_again_once_the_stroke_is_taken_back() {
    let mesh = ball(16);
    let brush = SculptBrush {
        symmetry: mirror([true, false, false]),
        ..RAISE
    };
    let place = at(Vec3::new(0.3, 0.9, 0.0), 0.5);
    let mut surface = SculptSurface::new(&mesh);
    let mut stroke = SculptStroke::new_with_return(brush).with_guards(vec![SAME_SIDE]);
    stroke.touch(&mut surface, place);
    let moved = |surface: &SculptSurface, side: f32| {
        let ends = mesh.positions().iter().zip(surface.mesh().positions());
        let moved = ends.filter(|(before, after)| before.x * side > 0.0 && before != after);
        moved.count()
    };
    assert!(moved(&surface, 1.0) > 0);
    assert_eq!(moved(&surface, 1.0), moved(&surface, -1.0));
    let mut surface = SculptSurface::new(&mesh);
    let mut stroke = SculptStroke::new_with_return(RAISE).with_guards(vec![SAME_SIDE]);
    stroke.touch(&mut surface, place);
    assert_eq!(moved(&surface, -1.0), 0);
    stroke.take_back(&mut surface);
    let place = at(Vec3::new(-0.3, 0.9, 0.0), 0.5);
    stroke.touch(&mut surface, place);
    assert_eq!(moved(&surface, 1.0), 0);
    assert!(moved(&surface, -1.0) > 0);
}

#[test]
fn two_guards_do_not_cancel_each_other() {
    let mesh = grid(8);
    let mut surface = SculptSurface::new(&mesh);
    let nothing = Guard {
        effect: |input| input.vertices(|_| -1.0),
        value: 0.0,
    };
    let mut stroke = SculptStroke::new(RAISE).with_guards(vec![nothing; 2]);
    stroke.touch(&mut surface, at(Vec3::new(4.0, 0.0, 4.0), 2.5));
    assert_eq!(*surface.mesh(), mesh);
}
