use edit_mesh_types::{Domain, EditMesh, names};
use glam::Vec3;
use sculpt_brushes_editor::brushes;
use sculpt_types::{
    DabPlace, Paint, PenUse, SculptBrush, SculptStroke, SculptSurface, SculptSymmetry,
};
use std::f32::consts::{FRAC_PI_2, TAU};

/// How many vertices are around the tube.
const AROUND: u32 = 16;

/// How long the tube is. There are two rings for each meter.
const LENGTH: u32 = 20;

/// A tube along X from the origin, open at both ends, with a radius of 0.5.
fn tube() -> EditMesh {
    rings(
        (0..=LENGTH * 2)
            .map(|index| [index as f32 / 2.0, 0.5])
            .collect(),
    )
}

/// A round shape along X, open at both ends.
///
/// # Arguments
///
/// * `sizes` - Where each ring is along X, and its radius.
fn rings(sizes: Vec<[f32; 2]>) -> EditMesh {
    let ring = |[x, radius]: &[f32; 2]| {
        let [x, radius] = [*x, *radius];
        (0..AROUND).map(move |side| {
            let angle = side as f32 / AROUND as f32 * TAU;
            Vec3::new(x, angle.cos() * radius, angle.sin() * radius)
        })
    };
    let vertices = sizes.iter().flat_map(ring).collect();
    let faces = (1..sizes.len() as u32).flat_map(|index| {
        let index = index - 1;
        (0..AROUND).map(move |side| {
            let [one, other] = [side, (side + 1) % AROUND].map(|side| index * AROUND + side);
            vec![one, one + AROUND, other + AROUND, other]
        })
    });
    EditMesh::new(vertices, &faces.collect::<Vec<_>>(), &[]).unwrap()
}

/// Where the vertices of the tube are once a brush was pulled, with where they were.
///
/// # Arguments
///
/// * `id` - The brush.
/// * `own` - What only this brush has.
/// * `strength` - How strong it is.
/// * `place` - Where the brush is and goes.
fn pulled(id: &str, own: [f32; 2], strength: f32, place: DabPlace) -> Vec<[Vec3; 2]> {
    let brush = held(id, own, strength);
    pulled_on(&tube(), brush, place)
}

/// The same on any mesh.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `brush` - What the user holds.
/// * `place` - Where the brush is and goes.
fn pulled_on(mesh: &EditMesh, brush: SculptBrush, place: DabPlace) -> Vec<[Vec3; 2]> {
    let mut surface = SculptSurface::new(mesh);
    SculptStroke::new(brush).touch(&mut surface, place);
    let after = surface.mesh().positions().iter().copied();
    let both = mesh.positions().iter().copied().zip(after);
    both.map(|(from, to)| [from, to]).collect()
}

/// What the user holds.
///
/// # Arguments
///
/// * `id` - The brush.
/// * `own` - What only this brush has.
/// * `strength` - How strong it is.
fn held(id: &str, own: [f32; 2], strength: f32) -> SculptBrush {
    let kind = brushes().find(|brush| brush.id == id).unwrap();
    SculptBrush {
        effect: kind.effect,
        reach: kind.reach,
        footprint: kind.footprint,
        grip: kind.grip,
        cloth: kind.cloth,
        mark: None,
        passes: 1,
        falloff: |distance| 1.0 - distance,
        hardness: 0.0,
        smoothing: 0.0,
        is_front_only: false,
        plane: kind.defaults.plane,
        strength,
        share: 1.0,
        own,
        reads_start: false,
        reads_groups: false,
        slides: false,
        builds_up: true,
        paint: Paint::default(),
        pen: PenUse::default(),
        symmetry: SculptSymmetry::NONE,
    }
}

#[test]
fn a_limb_bends_at_its_joint_with_all_that_is_beyond() {
    let place = DabPlace {
        center: Vec3::new(15.0, 0.5, 0.0),
        radius: 3.0,
        drag: Vec3::Y * 3.0,
        view: Vec3::Z,
        ..DabPlace::default()
    };
    let moved = pulled("sculpt.pose", [0.4, 0.0], 1.0, place);
    for [from, to] in &moved {
        match from.x {
            x if x < 11.0 => assert_eq!(from, to),
            x if x > 13.0 => assert!(to.y - from.y > 0.3, "{from} goes to {to}"),
            _ => {}
        }
    }
    let end = moved.iter().filter(|[from, _]| from.x > 13.0);
    let end: Vec<_> = end.collect();
    let length = |index: usize| end[0][index].distance(end[end.len() - 1][index]);
    assert!(
        (length(0) - length(1)).abs() < 1e-3,
        "the limb is not rigid"
    );
}

#[test]
fn a_limb_turns_around_itself() {
    let place = DabPlace {
        center: Vec3::new(19.0, 0.5, 0.0),
        radius: 3.0,
        turn: FRAC_PI_2,
        view: Vec3::X,
        ..DabPlace::default()
    };
    let moved = pulled("sculpt.pose", [0.2, 0.0], -1.0, place);
    let from_axis = |place: Vec3| place.with_x(0.0).length();
    for [from, to] in moved.iter().filter(|[from, _]| from.x > 18.0) {
        assert!(from.distance(*to) > 0.5, "{from} goes to {to}");
        assert!(from_axis(*to) < 1.0, "{from} goes to {to}");
    }
}

#[test]
fn a_whole_border_changes_and_the_other_one_stays() {
    let place = DabPlace {
        center: Vec3::new(20.0, 0.5, 0.0),
        radius: 2.0,
        turn: 1.0,
        view: Vec3::X,
        drag: Vec3::new(0.5, 0.5, 0.0),
        ..DabPlace::default()
    };
    for effect in 0..5 {
        let moved = pulled("sculpt.border", [effect as f32, 0.0], 1.0, place);
        for [from, to] in moved {
            if from.x < 18.0 {
                assert_eq!(from, to, "{effect}");
            }
            if from.x == 20.0 {
                assert!(from.distance(to) > 0.2, "{effect}: {from} goes to {to}");
            }
            let size = to.with_x(0.0).length();
            match effect {
                0 | 3 if from.x == 20.0 => assert!(size > 0.7, "{effect}: {size}"),
                1 => assert!((size - 0.5).abs() < 1e-3, "{size}"),
                2 => assert!((size - 0.5).abs() < 1e-3 && to.x >= from.x, "{size}"),
                _ => {}
            }
        }
    }
}

#[test]
fn a_brush_for_borders_does_nothing_far_from_one() {
    let place = DabPlace {
        center: Vec3::new(10.0, 0.5, 0.0),
        radius: 2.0,
        drag: Vec3::Y,
        ..DabPlace::default()
    };
    let moved = pulled("sculpt.border", [0.0; 2], 1.0, place);
    assert!(moved.iter().all(|[from, to]| from == to));
}

#[test]
fn a_joint_that_is_farther_still_follows_the_brush() {
    let place = DabPlace {
        center: Vec3::new(15.0, 0.5, 0.0),
        radius: 2.0,
        drag: Vec3::Y * 0.5,
        ..DabPlace::default()
    };
    let highest = [0.0, 0.5, 1.0].map(|offset| {
        let moved = pulled("sculpt.pose", [0.5, offset], 1.0, place);
        moved
            .iter()
            .map(|[from, to]| to.y - from.y)
            .fold(0.0, f32::max)
    });
    assert!(highest[0] > highest[1] && highest[1] > highest[2] && highest[2] > 0.5);
}

/// The hand has many more vertices than the body.
#[test]
fn the_body_is_the_largest_part_and_not_the_finest_one() {
    let body = (0..20).map(|index| [index as f32 / 2.0, 1.0]);
    let hand = (0..60).map(|index| [10.0 + index as f32 / 20.0, 0.5]);
    let mesh = rings(body.chain(hand).collect());
    let place = DabPlace {
        center: Vec3::new(10.5, 0.5, 0.0),
        radius: 1.2,
        drag: Vec3::Y,
        ..DabPlace::default()
    };
    for [from, to] in pulled_on(&mesh, held("sculpt.pose", [0.5, 0.0], 1.0), place) {
        assert!(from.x > 8.0 || from == to, "the body moves at {from}");
        assert!(from.x < 12.5 || from != to, "the hand stays at {from}");
    }
}

#[test]
fn both_sides_of_a_mirror_turn_as_reflections() {
    let mut mesh = tube();
    mesh.positions_mut().iter_mut().for_each(|it| it.x -= 10.0);
    let symmetry = SculptSymmetry {
        mirror: [true, false, false],
        ..SculptSymmetry::NONE
    };
    for id in ["sculpt.pose", "sculpt.border"] {
        for view in [
            Vec3::Z,
            Vec3::new(0.01, 0.0, 1.0),
            Vec3::new(-0.01, 0.0, 1.0),
        ] {
            let place = DabPlace {
                center: Vec3::new(9.5, 0.0, 0.5),
                radius: 2.0,
                turn: 0.7,
                view,
                ..DabPlace::default()
            };
            let brush = match id {
                "sculpt.pose" => held(id, [0.5, 0.0], -1.0),
                _ => held(id, [1.0, 0.0], 1.0),
            };
            let moved = pulled_on(&mesh, SculptBrush { symmetry, ..brush }, place);
            for [from, to] in &moved {
                let other = |place: Vec3| place * Vec3::new(-1.0, 1.0, 1.0);
                let mut twin = moved
                    .iter()
                    .filter(|it| it[0].distance(other(*from)) < 1e-4);
                let twin = twin.next().unwrap()[1];
                assert!(twin.distance(other(*to)) < 1e-2, "{id}: {from}");
            }
            assert!(moved.iter().any(|[from, to]| from.distance(*to) > 0.2));
        }
    }
}

#[test]
fn what_is_hidden_stays() {
    let mut mesh = tube();
    let faces = 0..mesh.count(Domain::Face) as u32;
    let is_away: Vec<_> = faces.map(|face| mesh.face_center(face).x > 18.0).collect();
    let hidden = mesh.values_mut::<bool>(Domain::Face, names::HIDDEN);
    hidden.copy_from_slice(&is_away);
    let place = DabPlace {
        center: Vec3::new(16.0, 0.5, 0.0),
        radius: 2.0,
        drag: Vec3::Y,
        ..DabPlace::default()
    };
    let moved = pulled_on(&mesh, held("sculpt.pose", [0.5, 0.0], 1.0), place);
    assert!(moved.iter().all(|[from, to]| from.x < 18.1 || from == to));
    assert!(moved.iter().any(|[from, to]| from != to));
}
