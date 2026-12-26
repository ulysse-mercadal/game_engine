use edit_mesh_types::EditMesh;
use glam::Vec3;
use mesh_testing::grid;
use sculpt_brushes_editor::brushes;
use sculpt_editor_types::{DetailUse, OwnUnit, SculptBrushKind};
use sculpt_types::{
    DabPlace, PenUse, Reach, SculptBrush, SculptStroke, SculptSurface, SculptSymmetry,
};

/// How large the brushes are.
const RADIUS: f32 = 4.0;

/// A brush as the user finds it first.
///
/// # Arguments
///
/// * `id` - Its id.
fn kind(id: &str) -> SculptBrushKind {
    brushes().find(|brush| brush.id == id).unwrap()
}

/// What the user holds.
///
/// # Arguments
///
/// * `kind` - The brush.
/// * `strength` - How strong it is.
fn held(kind: &SculptBrushKind, strength: f32) -> SculptBrush {
    let mut own = [0.0; 2];
    for (value, setting) in own.iter_mut().zip(kind.own) {
        *value = match setting.unit {
            OwnUnit::Angle => setting.start.to_radians(),
            _ => setting.start,
        };
    }
    SculptBrush {
        effect: kind.effect,
        mark: kind.mark,
        reads_groups: kind.reads_groups,
        slides: kind.slides,
        reach: kind.reach,
        footprint: kind.footprint,
        grip: kind.grip,
        passes: kind.passes,
        falloff: |distance| 1.0 - distance,
        hardness: kind.defaults.hardness,
        smoothing: kind.defaults.smoothing,
        is_front_only: false,
        plane: kind.defaults.plane,
        strength,
        share: if kind.reach == Reach::Below { 0.2 } else { 1.0 },
        own,
        reads_start: kind.reads_start,
        builds_up: kind.defaults.builds_up || !kind.can_build_up,
        pen: PenUse::default(),
        symmetry: SculptSymmetry::NONE,
    }
}

/// Ground with waves, and its middle at the origin.
///
/// # Arguments
///
/// * `height` - How high the waves are.
fn ground(height: f32) -> EditMesh {
    let mut mesh = grid(40);
    for position in mesh.positions_mut() {
        *position -= Vec3::new(20.0, 0.0, 20.0);
        position.y = height * (position.x * 1.3).sin() * (position.z * 0.9).cos();
    }
    mesh
}

/// The mesh once a brush went from the left to the right, over the middle, and up for those that can leave the surface.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `brush` - The brush.
fn stroke(mesh: &EditMesh, brush: SculptBrush) -> EditMesh {
    const START: Vec3 = Vec3::new(-3.0, 0.0, 1.0);
    let mut surface = SculptSurface::new(mesh);
    let mut stroke = SculptStroke::new(brush);
    let rise = if brush.reach == Reach::Below {
        0.0
    } else {
        0.5
    };
    let step = Vec3::new(1.0, rise, 0.0);
    for index in 0..7 {
        let drag = step * index as f32;
        let place = DabPlace {
            center: START + drag,
            radius: RADIUS,
            motion: if index == 0 { Vec3::ZERO } else { step },
            drag,
            turn: index as f32 * 0.2,
            view: Vec3::Y,
            pressure: 1.0,
        };
        stroke.touch(&mut surface, place);
    }
    surface.mesh().clone()
}

/// How far each vertex went.
///
/// # Arguments
///
/// * `before` - The mesh before.
/// * `after` - The mesh after.
fn moves(before: &EditMesh, after: &EditMesh) -> Vec<Vec3> {
    let ends = before.positions().iter().zip(after.positions());
    ends.map(|(from, to)| *to - *from).collect()
}

/// The highest and the lowest places that a stroke moved something by.
///
/// # Arguments
///
/// * `id` - The brush.
/// * `strength` - How strong it is.
fn heights(id: &str, strength: f32) -> [f32; 2] {
    let mesh = ground(0.6);
    let moves = moves(&mesh, &stroke(&mesh, held(&kind(id), strength)));
    let heights = moves.iter().map(|it| it.y);
    [
        heights.clone().fold(0.0, f32::max),
        heights.fold(0.0, f32::min),
    ]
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

/// The vertices move along the waves, and what is on the border stays on it.
#[test]
fn the_brushes_that_slide_keep_the_shape() {
    let mesh = ground(0.6);
    let height = |place: Vec3| 0.6 * (place.x * 1.3).sin() * (place.z * 0.9).cos();
    for (id, strength) in [
        ("sculpt.slide", 1.0),
        ("sculpt.gather", 1.0),
        ("sculpt.gather", -1.0),
    ] {
        let slid = stroke(&mesh, held(&kind(id), strength));
        let moves = moves(&mesh, &slid);
        let largest = moves.iter().map(|it| it.length()).fold(0.0, f32::max);
        assert!(largest > 0.3, "{id} goes {largest}");
        for place in slid.positions() {
            let away = (place.y - height(*place)).abs();
            assert!(away < 0.2, "{id} leaves the surface by {away}");
        }
    }
}

/// The one for borders is left out, as there is none below it.
#[test]
fn every_brush_changes_what_it_touches_and_nothing_else() {
    let mesh = ground(0.6);
    let moves_vertices = |kind: &SculptBrushKind| kind.mark.is_none() && !kind.reads_groups;
    let all = brushes().filter(moves_vertices);
    let all = all.filter(|kind| kind.detail != DetailUse::Only && kind.id != "sculpt.border");
    for kind in all {
        let ways = if kind.ways.is_some() { 2 } else { 1 };
        for strength in [1.0, -1.0].into_iter().take(ways) {
            let moves = moves(&mesh, &stroke(&mesh, held(&kind, strength)));
            let largest = moves.iter().map(|it| it.length()).fold(0.0, f32::max);
            assert!(
                (0.05..12.0).contains(&largest),
                "{} goes {largest}",
                kind.id
            );
            let places = mesh.positions().iter().zip(&moves);
            let mut far = places.filter(|(place, _)| place.z.abs() > RADIUS * 4.3);
            assert!(far.all(|(_, by)| *by == Vec3::ZERO), "{}", kind.id);
        }
    }
}

/// The other side is the same, whatever the brush needs to know.
#[test]
fn every_brush_has_a_symmetry() {
    let mesh = grid_around(24);
    for kind in brushes().filter(|kind| kind.mark.is_none() && !kind.reads_groups) {
        let brush = SculptBrush {
            symmetry: mirror([true, false, false]),
            ..held(&kind, 0.5)
        };
        let sculpted = stroke(&mesh, brush);
        for (index, position) in sculpted.positions().iter().enumerate() {
            let twin = mirrored(&mesh, index);
            let other = sculpted.position(twin as u32) * Vec3::new(-1.0, 1.0, 1.0);
            let error = position.distance(other);
            assert!(error < 1e-2, "{}: {position} is not {other}", kind.id);
        }
    }
}

/// Flat ground with its middle at the origin.
///
/// # Arguments
///
/// * `size` - How many squares are on each side.
fn grid_around(size: u32) -> EditMesh {
    let mut mesh = grid(size);
    for position in mesh.positions_mut() {
        *position -= Vec3::new(size as f32 / 2.0, 0.0, size as f32 / 2.0);
    }
    mesh
}

/// The vertex on the other side of the origin along X.
///
/// # Arguments
///
/// * `mesh` - The mesh before it is sculpted.
/// * `vertex` - The vertex.
fn mirrored(mesh: &EditMesh, vertex: usize) -> usize {
    let place = mesh.positions()[vertex] * Vec3::new(-1.0, 1.0, 1.0);
    let mut others = mesh.positions().iter();
    others.position(|it| it.distance(place) < 1e-4).unwrap()
}

#[test]
fn some_brushes_only_go_one_way() {
    for (id, strength) in [
        ("sculpt.clay", 1.0),
        ("sculpt.clay_strips", 1.0),
        ("sculpt.fill", 1.0),
    ] {
        let [up, down] = heights(id, strength);
        assert!(up > 0.05 && down > -0.01, "{id}: {up} {down}");
        let [up, down] = heights(id, -strength);
        assert!(down < -0.05 && up < 0.01, "{id}: {up} {down}");
    }
    for id in ["sculpt.scrape", "sculpt.trim", "sculpt.two_planes"] {
        let [up, down] = heights(id, 1.0);
        assert!(down < -0.05 && up < 0.01, "{id}: {up} {down}");
    }
}

#[test]
fn a_layer_does_not_go_above_its_height() {
    let mesh = ground(0.0);
    let brush = held(&kind("sculpt.layer"), 1.0);
    let height = brush.own[0];
    let heights = stroke(&mesh, brush);
    let highest = heights
        .positions()
        .iter()
        .map(|it| it.y)
        .fold(0.0, f32::max);
    assert!(
        (height * 0.5..=height * 1.001).contains(&highest),
        "{highest}"
    );
}

#[test]
fn a_layer_keeps_its_height_along_a_locked_axis() {
    let mut mesh = ground(0.0);
    for position in mesh.positions_mut() {
        position.y = position.x * 3.0;
    }
    let brush = SculptBrush {
        symmetry: SculptSymmetry {
            locked: [true, false, false],
            ..SculptSymmetry::NONE
        },
        ..held(&kind("sculpt.layer"), 1.0)
    };
    let once = moves(&mesh, &stroke(&mesh, brush));
    let highest = once.iter().map(|it| it.y.abs()).fold(0.0, f32::max);
    let expected = brush.own[0] / 10_f32.sqrt();
    assert!(once.iter().all(|it| it.x == 0.0));
    assert!(
        (expected * 0.3..=expected * 1.001).contains(&highest),
        "{highest}, not {expected}"
    );
}

#[test]
fn flattening_removes_relief_and_its_opposite_adds_some() {
    let relief = |mesh: &EditMesh| {
        let near = mesh.positions().iter().filter(|it| it.length() < 3.0);
        near.map(|it| it.y * it.y).sum::<f32>()
    };
    let mesh = ground(0.6);
    let after = |id: &str, strength| relief(&stroke(&mesh, held(&kind(id), strength)));
    let before = relief(&mesh);
    for id in ["sculpt.smooth", "sculpt.flatten", "sculpt.plateau"] {
        assert!(after(id, 1.0) < before * 0.7, "{id}");
    }
    assert!(after("sculpt.flatten", -1.0) > before);
    assert!(after("sculpt.sharpen", 1.0) > before);
}

/// The angle is smaller far from the center, but the distance is the same.
#[test]
fn twisting_keeps_the_distances_to_the_center() {
    let mesh = grid_around(12);
    let mut surface = SculptSurface::new(&mesh);
    let place = DabPlace {
        radius: RADIUS,
        turn: 2.0,
        ..DabPlace::default()
    };
    SculptStroke::new(held(&kind("sculpt.twist"), 1.0)).touch(&mut surface, place);
    let ends = mesh.positions().iter().zip(surface.mesh().positions());
    let turned = ends.filter(|(from, to)| from != to);
    let mut count = 0;
    for (from, to) in turned {
        assert!((from.length() - to.length()).abs() < 1e-4);
        count += 1;
    }
    assert!(count > 40);
}

#[test]
fn an_elastic_brush_takes_its_center_along() {
    let mesh = grid_around(60);
    for drag in [Vec3::X, Vec3::Y * 2.0] {
        let mut surface = SculptSurface::new(&mesh);
        let place = DabPlace {
            radius: RADIUS,
            drag,
            ..DabPlace::default()
        };
        SculptStroke::new(held(&kind("sculpt.grab_elastic"), 1.0)).touch(&mut surface, place);
        let moves = moves(&mesh, surface.mesh());
        let center = mesh.positions().iter().position(|it| *it == Vec3::ZERO);
        assert!(moves[center.unwrap()].distance(drag) < 1e-4);
        let largest = moves.iter().map(|it| it.length()).fold(0.0, f32::max);
        assert!(largest < drag.length() * 1.001);
    }
}

#[test]
fn tightening_brings_the_sides_of_the_stroke_closer() {
    let mesh = grid_around(24);
    let near = |place: &Vec3| place.x.abs() < 2.0 && (place.z - 1.0).abs() < 3.0;
    let width = |sculpted: &EditMesh| {
        let ends = mesh.positions().iter().zip(sculpted.positions());
        let ends = ends.filter(|(from, _)| near(from));
        ends.map(|(_, to)| (to.z - 1.0).abs()).sum::<f32>()
    };
    let after = |strength| width(&stroke(&mesh, held(&kind("sculpt.pinch"), strength)));
    let before = width(&mesh);
    assert!(after(1.0) < before * 0.9 && after(-1.0) > before * 1.1);
}

/// Going over the same place for long does not dig further each time.
#[test]
fn flattening_for_long_stays_at_the_surface() {
    let mesh = ground(0.2);
    for id in [
        "sculpt.flatten",
        "sculpt.scrape",
        "sculpt.fill",
        "sculpt.trim",
    ] {
        let mut surface = SculptSurface::new(&mesh);
        let mut stroke = SculptStroke::new(held(&kind(id), 1.0));
        for index in 0..1500 {
            let aside = (index as f32 * 0.07).sin() * RADIUS * 1.5;
            stroke.touch(&mut surface, at(Vec3::X * aside));
        }
        let heights = surface.mesh().positions().iter().map(|it| it.y.abs());
        let farthest = heights.fold(0.0, f32::max);
        assert!(farthest < 0.6, "{id} goes to {farthest}");
    }
}

/// A brush that did not move yet.
///
/// # Arguments
///
/// * `center` - Where it is.
fn at(center: Vec3) -> DabPlace {
    DabPlace {
        center,
        radius: RADIUS,
        view: Vec3::Y,
        ..DabPlace::default()
    }
}

#[test]
fn a_tip_follows_the_brush_however_far_its_points_are() {
    let mesh = grid_around(40);
    for step in [0.2, 0.5, 1.0].map(|share| share * RADIUS) {
        for id in ["sculpt.snake", "sculpt.soft_snake"] {
            let mut surface = SculptSurface::new(&mesh);
            let mut stroke = SculptStroke::new(held(&kind(id), 1.0));
            let count = (RADIUS * 5.0 / step).round() as u32;
            stroke.touch(&mut surface, at(Vec3::ZERO));
            for index in 1..=count {
                let motion = Vec3::Y * step;
                let place = DabPlace {
                    motion,
                    ..at(motion * index as f32)
                };
                stroke.touch(&mut surface, place);
            }
            let heights = surface.mesh().positions().iter().map(|it| it.y);
            let highest = heights.fold(0.0, f32::max);
            assert!((highest - RADIUS * 5.0).abs() < 0.1, "{id}: {highest}");
        }
    }
}

/// Seen from above, counterclockwise goes from X to the opposite of Z. It is the same from below.
#[test]
fn twisting_goes_the_way_of_the_mouse() {
    let mesh = grid_around(12);
    let ahead = mesh.positions().iter().position(|it| *it == Vec3::X);
    for view in [Vec3::Y, Vec3::NEG_Y] {
        let mut surface = SculptSurface::new(&mesh);
        let place = DabPlace {
            turn: 0.5,
            view,
            ..at(Vec3::ZERO)
        };
        SculptStroke::new(held(&kind("sculpt.twist"), 1.0)).touch(&mut surface, place);
        let turned = surface.position(ahead.unwrap() as u32);
        assert!(turned.z * view.y < -0.2, "{turned}");
    }
}
