use edit_mesh_types::{Domain, EditMesh, names};
use glam::Vec3;
use mesh_testing::grid;
use sculpt_brushes_editor::brushes;
use sculpt_types::{
    Cloth, ClothArea, ClothFeel, DabPlace, Paint, PenUse, Reach, SculptBrush, SculptStroke,
    SculptSurface, SculptSymmetry,
};

/// How large the brushes are.
const RADIUS: f32 = 4.0;

/// How many times a brush touches the cloth.
const DABS: u32 = 12;

/// A brush that moves cloth.
///
/// # Arguments
///
/// * `id` - Its id, without what they all start with.
/// * `change` - Changes what the cloth is made of.
fn held(id: &str, change: impl Fn(&mut ClothFeel)) -> SculptBrush {
    let id = format!("sculpt.cloth_{id}");
    let kind = brushes().find(|brush| brush.id == id).unwrap();
    let Cloth { drive, mut feel } = kind.cloth.unwrap();
    change(&mut feel);
    SculptBrush {
        effect: kind.effect,
        mark: None,
        reads_groups: false,
        slides: false,
        reach: kind.reach,
        footprint: kind.footprint,
        grip: kind.grip,
        cloth: Some(Cloth { drive, feel }),
        passes: 1,
        falloff: |distance| 1.0 - distance,
        hardness: 0.0,
        smoothing: 0.0,
        is_front_only: false,
        plane: kind.defaults.plane,
        strength: 1.0,
        share: if kind.reach == Reach::Below { 0.4 } else { 1.0 },
        own: [0.3, 0.0],
        reads_start: false,
        builds_up: true,
        paint: Paint::default(),
        pen: PenUse::default(),
        symmetry: SculptSymmetry::NONE,
    }
}

/// Flat cloth with its middle at the origin.
fn cloth() -> EditMesh {
    let mut mesh = grid(40);
    for place in mesh.positions_mut() {
        *place -= Vec3::new(20.0, 0.0, 20.0);
    }
    mesh
}

/// Goes over cloth, from a point.
///
/// # Arguments
///
/// * `stroke` - The brush.
/// * `surface` - The cloth.
/// * `start` - The point.
/// * `way` - How far the brush goes each time.
fn go(stroke: &mut SculptStroke, surface: &mut SculptSurface, start: Vec3, way: Vec3) {
    for step in 0..DABS {
        let drag = way * step as f32;
        let place = DabPlace {
            center: start + drag,
            radius: RADIUS,
            motion: if step == 0 { Vec3::ZERO } else { way },
            drag,
            ..DabPlace::default()
        };
        stroke.touch(surface, place);
    }
}

/// How far each vertex of flat cloth goes when a brush pulls it up from its middle, or goes over it.
///
/// # Arguments
///
/// * `brush` - The brush.
fn moves(brush: SculptBrush) -> Vec<(Vec3, Vec3)> {
    let way = match brush.reach {
        Reach::Start => Vec3::Y * 0.5,
        _ => Vec3::X * 0.5,
    };
    let mesh = cloth();
    let mut surface = SculptSurface::new(&mesh);
    go(&mut SculptStroke::new(brush), &mut surface, Vec3::ZERO, way);
    let places = mesh.positions().iter().copied();
    places
        .zip(surface.mesh().positions().iter().copied())
        .map(|(before, after)| (before, after - before))
        .collect()
}

/// The longest of some motions.
///
/// # Arguments
///
/// * `moves` - From where each vertex moves, and how far.
fn longest(moves: &[(Vec3, Vec3)]) -> f32 {
    moves.iter().map(|(_, by)| by.length()).fold(0.0, f32::max)
}

#[test]
fn cloth_follows_beyond_the_brush_and_stops_at_the_end_of_its_reach() {
    let moves = moves(held("grab", |_| {}));
    let around = |least: f32, most: f32| {
        let is_there = move |(from, _): &&(Vec3, Vec3)| (least..most).contains(&from.length());
        let there = moves.iter().filter(is_there);
        there.map(|(_, by)| by.length()).fold(0.0, f32::max)
    };
    let pulled = around(0.0, 0.1);
    assert!((pulled - 5.5).abs() < 1e-3, "{pulled}");
    let beyond = around(RADIUS + 0.5, RADIUS * 1.5);
    assert!(beyond > 0.2, "{beyond}");
    assert_eq!(around(RADIUS * 2.5, f32::INFINITY), 0.0);
}

#[test]
fn flat_cloth_folds_when_it_has_no_room() {
    for id in ["fold", "gather", "grow", "drag"] {
        let moves = moves(held(id, |_| {}));
        let high = moves.iter().map(|(_, by)| by.y.abs()).fold(0.0, f32::max);
        assert!(high > 0.05, "{id}: {high}");
    }
}

#[test]
fn heavy_cloth_moves_less_and_so_does_cloth_that_remembers() {
    let usual = longest(&moves(held("push", |_| {})));
    let heavy = longest(&moves(held("push", |feel| feel.mass = 4.0)));
    let stiff = longest(&moves(held("push", |feel| feel.memory = 0.5)));
    assert!(heavy < usual * 0.75, "{heavy} {usual}");
    assert!(stiff < usual * 0.75, "{stiff} {usual}");
    assert!(longest(&moves(held("push", |feel| feel.memory = 1.0))) < 0.01);
}

#[test]
fn the_border_and_what_is_protected_stay_in_place() {
    let mut mesh = cloth();
    let mask: Vec<_> = mesh
        .positions()
        .iter()
        .map(|it| f32::from(it.x > 2.0))
        .collect();
    mesh.set_values(Domain::Vertex, names::MASK, mask).unwrap();
    for id in ["grab", "bend_border", "inflate"] {
        let brush = held(id, |feel| {
            feel.pins_border = true;
            feel.area = ClothArea::Whole;
        });
        let mut surface = SculptSurface::new(&mesh);
        let start = Vec3::NEG_X * 18.0;
        go(
            &mut SculptStroke::new(brush),
            &mut surface,
            start,
            Vec3::Y * 0.3,
        );
        let mut moved = 0;
        for (before, after) in mesh.positions().iter().zip(surface.mesh().positions()) {
            let is_kept = before.x > 2.0 || before.x.abs() == 20.0 || before.z.abs() == 20.0;
            assert!(!is_kept || before == after, "{id}: {before}");
            moved += u32::from(before != after);
        }
        assert!(moved > 100, "{id}: {moved}");
    }
}

#[test]
fn cloth_moves_around_the_brush_or_only_around_its_start() {
    let far = |area: ClothArea| {
        let brush = held("push", |feel| {
            feel.area = area;
            feel.reach = 1.0;
        });
        let mut surface = SculptSurface::new(&cloth());
        let start = Vec3::NEG_X * 10.0;
        go(
            &mut SculptStroke::new(brush),
            &mut surface,
            start,
            Vec3::X * 2.0,
        );
        let near = surface.within(Vec3::X * 8.0, 2.0);
        near.iter().any(|vertex| surface.position(*vertex).y != 0.0)
    };
    assert!(far(ClothArea::Brush));
    assert!(!far(ClothArea::Start));
}

#[test]
fn cloth_that_is_taken_back_starts_again_from_nothing() {
    let mesh = cloth();
    let brush = held("inflate", |_| {});
    let mut surface = SculptSurface::new(&mesh);
    let mut stroke = SculptStroke::new_with_return(brush);
    go(&mut stroke, &mut surface, Vec3::ZERO, Vec3::X);
    let once = surface.mesh().clone();
    stroke.take_back(&mut surface);
    assert_eq!(surface.mesh().positions(), mesh.positions());
    go(&mut stroke, &mut surface, Vec3::ZERO, Vec3::X);
    assert_eq!(surface.mesh().positions(), once.positions());
}

#[test]
fn a_locked_axis_keeps_cloth_flat() {
    let brush = SculptBrush {
        symmetry: SculptSymmetry {
            locked: [false, true, false],
            ..SculptSymmetry::NONE
        },
        ..held("drag", |_| {})
    };
    let moves = moves(brush);
    assert!(longest(&moves) > 0.5);
    assert!(moves.iter().all(|(_, by)| by.y == 0.0));
}

#[test]
fn cloth_that_is_held_goes_with_the_brush_as_far_as_it_goes() {
    let mesh = cloth();
    let brush = held("grab", |feel| feel.area = ClothArea::Brush);
    let mut surface = SculptSurface::new(&mesh);
    go(
        &mut SculptStroke::new(brush),
        &mut surface,
        Vec3::ZERO,
        Vec3::Y * 2.0,
    );
    let ends = surface.mesh().edges().iter();
    let lengths = ends.map(|ends| {
        let [a, b] = ends.map(|end| surface.position(end));
        a.distance(b)
    });
    let longest = lengths.fold(0.0, f32::max);
    assert!(longest < 12.0, "{longest}");
    let top = surface.mesh().positions().iter().map(|it| it.y);
    assert!((top.fold(0.0, f32::max) - 22.0).abs() < 1e-3);
}

#[test]
fn a_long_drag_at_once_leaves_the_time_to_follow() {
    let brush = held("grab", |_| {});
    let place = DabPlace {
        radius: RADIUS,
        ..DabPlace::default()
    };
    let pulled = |drags: &[f32]| {
        let mut surface = SculptSurface::new(&cloth());
        let mut stroke = SculptStroke::new(brush);
        for drag in [0.0].iter().chain(drags) {
            let drag = Vec3::Y * *drag;
            stroke.touch(&mut surface, DabPlace { drag, ..place });
        }
        surface.mesh().clone()
    };
    assert_eq!(
        pulled(&[6.0]).positions(),
        pulled(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]).positions()
    );
}

#[test]
fn smoothing_leaves_the_border_that_is_held() {
    let mut mesh = cloth();
    for place in mesh.positions_mut() {
        place.y = place.x * place.x * 0.05;
    }
    let brush = SculptBrush {
        smoothing: 1.0,
        ..held("inflate", |feel| feel.pins_border = true)
    };
    let mut surface = SculptSurface::new(&mesh);
    let start = Vec3::new(-3.0, 0.0, 19.0);
    go(
        &mut SculptStroke::new(brush),
        &mut surface,
        start,
        Vec3::X * 0.5,
    );
    let places = mesh.positions().iter().zip(surface.mesh().positions());
    let mut border = places.filter(|(before, _)| before.z == 20.0);
    assert!(border.all(|(before, after)| before == after));
    assert_ne!(surface.mesh().positions(), mesh.positions());
}

#[test]
fn a_side_of_the_symmetry_that_is_reached_later_moves_too() {
    let mut mesh = cloth();
    for place in mesh.positions_mut() {
        place.x += 12.0;
    }
    let brush = SculptBrush {
        symmetry: SculptSymmetry {
            mirror: [true, false, false],
            ..SculptSymmetry::NONE
        },
        ..held("push", |feel| feel.area = ClothArea::Start)
    };
    let mut surface = SculptSurface::new(&mesh);
    go(
        &mut SculptStroke::new(brush),
        &mut surface,
        Vec3::X * 24.0,
        Vec3::NEG_X * 2.0,
    );
    let near = surface.within(Vec3::NEG_X * 3.0, 3.0);
    assert!(near.iter().any(|vertex| surface.position(*vertex).y < -0.1));
}

#[test]
fn cloth_is_the_same_on_all_the_turns_of_a_star() {
    let brush = SculptBrush {
        symmetry: SculptSymmetry {
            copies: [1, 4, 1],
            ..SculptSymmetry::NONE
        },
        ..held("grab_random", |_| {})
    };
    let mut surface = SculptSurface::new(&cloth());
    let start = Vec3::X * 9.0;
    go(
        &mut SculptStroke::new(brush),
        &mut surface,
        start,
        Vec3::Y * 0.5,
    );
    let places = surface.mesh().positions();
    let turned = |place: Vec3| Vec3::new(place.z, place.y, -place.x);
    for (from, to) in cloth().positions().iter().zip(places) {
        let twin = cloth()
            .positions()
            .iter()
            .position(|it| *it == turned(*from));
        let error = places[twin.unwrap()].distance(turned(*to));
        assert!(error < 1e-2, "{from}: {error}");
    }
}

#[test]
fn a_brush_for_borders_leaves_cloth_that_has_none_below() {
    for id in ["bend_border", "twist_border"] {
        assert_eq!(longest(&moves(held(id, |_| {}))), 0.0, "{id}");
    }
}

/// How long the longest edge of a mesh is.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn longest_edge(mesh: &EditMesh) -> f32 {
    let edges = mesh.edges().iter().map(|edge| {
        let [a, b] = edge.map(|vertex| mesh.position(vertex));
        a.distance(b)
    });
    edges.fold(0.0, f32::max)
}

#[test]
fn cloth_does_not_grow_without_end() {
    let mesh = cloth();
    let mut stroke = SculptStroke::new(held("grow", |_| {}));
    let mut surface = SculptSurface::new(&mesh);
    for _ in 0..20 {
        go(&mut stroke, &mut surface, Vec3::ZERO, Vec3::ZERO);
    }
    let edges = [&mesh, surface.mesh()].map(longest_edge);
    assert!(edges[1] < edges[0] * 6.0, "{edges:?}");
}
