use edit_mesh_types::{Domain, EditMesh, Relief, names};
use glam::{Vec3, Vec4, vec3};
use mesh_levels_types::{Levels, base_of, with_level_count};
use mesh_operations::{RemeshQuads, RemeshVoxels};
use mesh_testing::{assert_closed, ball, cube, grid, volume};
use mesh_tools_types::{Selection, keep_faces};
use modeling_types::Operation;
use std::collections::HashSet;

/// The settings for a size.
///
/// # Arguments
///
/// * `size` - The one of the cubes.
fn with(size: f32) -> RemeshVoxels {
    RemeshVoxels {
        size,
        ..RemeshVoxels::default()
    }
}

/// A ball whose upper half has other values than the lower one.
fn halves() -> EditMesh {
    let mut ball = ball(16);
    let places = ball.positions().to_vec();
    let mask = ball.values_mut::<f32>(Domain::Vertex, names::MASK);
    for (mask, place) in mask.iter_mut().zip(&places) {
        *mask = f32::from(place.y > 0.0);
    }
    let faces = 0..ball.count(Domain::Face) as u32;
    let is_up: Vec<_> = faces.map(|face| ball.face_center(face).y > 0.0).collect();
    let groups = ball.values_mut::<i32>(Domain::Face, names::GROUP);
    for (group, is_up) in groups.iter_mut().zip(&is_up) {
        *group = i32::from(*is_up) + 3;
    }
    let hidden = ball.values_mut::<bool>(Domain::Face, names::HIDDEN);
    hidden.copy_from_slice(&is_up);
    ball
}

#[test]
fn the_volume_stays_if_the_user_wants_it() {
    for shape in [cube(), ball(24)] {
        let kept = with(0.1).apply(&shape).unwrap();
        assert_closed(&kept);
        let soft = RemeshVoxels {
            keeps_volume: false,
            ..with(0.1)
        };
        let soft = soft.apply(&shape).unwrap();
        let [before, kept, soft] = [&shape, &kept, &soft].map(volume);
        assert!((before - kept).abs() < 0.005 * before, "{before} {kept}");
        assert!(soft < kept && kept < before, "{soft} {kept} {before}");
    }
}

#[test]
fn a_smaller_size_gives_more_faces() {
    let count = |size| with(size).apply(&ball(16)).unwrap().count(Domain::Face);
    let ratio = count(0.05) as f32 / count(0.1) as f32;
    assert!((3.5..4.5).contains(&ratio), "{ratio}");
    let flattened = RemeshVoxels {
        flattens: Some(0.01),
        ..with(0.1)
    };
    let flat = flattened.apply(&cube()).unwrap().count(Domain::Face);
    assert!(flat < with(0.1).apply(&cube()).unwrap().count(Domain::Face) / 4);
}

#[test]
fn what_the_user_sculpted_with_follows() {
    let made = with(0.1).apply(&halves()).unwrap();
    for (vertex, place) in (0..).zip(made.positions()) {
        if place.y.abs() > 0.3 {
            let mask: f32 = made.value(Domain::Vertex, names::MASK, vertex);
            assert!((mask - f32::from(place.y > 0.0)).abs() < 1e-3, "{place}");
        }
    }
    for face in 0..made.count(Domain::Face) as u32 {
        let up = made.face_center(face).y;
        if up.abs() > 0.3 {
            let group: i32 = made.value(Domain::Face, names::GROUP, face);
            assert_eq!(group, i32::from(up > 0.0) + 3);
        }
    }
}

#[test]
fn what_is_hidden_agrees() {
    let made = with(0.1).apply(&halves()).unwrap();
    let is_hidden = |domain, index| made.value::<bool>(domain, names::HIDDEN, index);
    let shown: Vec<_> = (0..)
        .zip(made.faces())
        .filter(|(index, _)| !is_hidden(Domain::Face, *index))
        .collect();
    assert!(!shown.is_empty() && shown.len() < made.count(Domain::Face));
    let mut edges = vec![true; made.count(Domain::Edge)];
    for (_, face) in &shown {
        assert!(
            face.vertices()
                .all(|vertex| !is_hidden(Domain::Vertex, vertex))
        );
        face.edges().for_each(|edge| edges[edge as usize] = false);
    }
    assert_eq!(
        made.values::<bool>(Domain::Edge, names::HIDDEN),
        Some(&*edges)
    );
}

#[test]
fn the_selection_does_not_count_but_follows() {
    let mut cube = cube();
    let nothing = with(0.2).apply(&cube).unwrap();
    assert!(Selection::of(&nothing).is_empty());
    Selection::of_faces(&cube, |_| true).write(&mut cube);
    let all = with(0.2).apply(&cube).unwrap();
    assert!(Selection::of(&all).faces.iter().all(|is_on| *is_on));
    assert_eq!(all.positions(), nothing.positions());
}

#[test]
fn a_mesh_without_a_volume_is_refused() {
    let refused = |size: f32, mesh: &EditMesh| {
        let made = with(size).apply(mesh);
        made.unwrap_err().to_string()
    };
    let nothing = EditMesh::default();
    assert_eq!(refused(0.1, &nothing), "the mesh has no face");
    let flat = grid(4);
    assert_eq!(refused(0.1, &flat), "the mesh has no volume of this size");
    assert_eq!(
        refused(1e-6, &cube()),
        "the size is too small for this mesh"
    );
    assert_eq!(
        refused(f32::NAN, &cube()),
        "the size is too small for this mesh"
    );
}

#[test]
fn flat_faces_do_not_take_the_mask_and_the_groups_with_them() {
    let fine = with(0.1).apply(&cube()).unwrap();
    let mut painted = fine.clone();
    let places = fine.positions().to_vec();
    let mask = painted.values_mut::<f32>(Domain::Vertex, names::MASK);
    for (mask, place) in mask.iter_mut().zip(&places) {
        *mask = f32::from(place.y > 0.9 && place.x.abs() < 0.3 && place.z.abs() < 0.3);
    }
    let is_back = |face: u32| fine.face_center(face).z < 0.0;
    let groups = painted.values_mut::<i32>(Domain::Face, names::GROUP);
    for (face, group) in (0..).zip(groups) {
        *group = i32::from(is_back(face)) + 1;
    }
    let settings = RemeshVoxels {
        flattens: Some(0.01),
        ..with(0.1)
    };
    let made = settings.apply(&painted).unwrap();
    assert!(made.count(Domain::Face) < fine.count(Domain::Face) / 4);
    let mask = made.values::<f32>(Domain::Vertex, names::MASK).unwrap();
    assert!(mask.iter().filter(|mask| **mask > 0.99).count() > 10);
    for face in 0..made.count(Domain::Face) as u32 {
        let away = made.face_center(face).z;
        let group: i32 = made.value(Domain::Face, names::GROUP, face);
        assert!(away.abs() < 0.2 || group == i32::from(away < 0.0) + 1);
    }
}

#[test]
fn what_closes_a_hole_looks_like_what_is_around() {
    let ball = ball(16);
    let is_open = (0..ball.count(Domain::Face) as u32).map(|face| ball.face_center(face).y < -0.7);
    let is_open: Vec<_> = is_open.collect();
    let mut bust = keep_faces(&ball, |face| !is_open[face as usize]);
    bust.values_mut::<bool>(Domain::Face, names::SMOOTH)
        .fill(true);
    bust.values_mut::<i32>(Domain::Face, names::GROUP).fill(4);
    bust.values_mut::<f32>(Domain::Vertex, names::MASK)
        .fill(1.0);
    let made = with(0.1).apply(&bust).unwrap();
    assert_closed(&made);
    let smooth = made.values::<bool>(Domain::Face, names::SMOOTH).unwrap();
    assert!(smooth.iter().all(|is_smooth| *is_smooth));
    let groups = made.values::<i32>(Domain::Face, names::GROUP).unwrap();
    assert!(groups.iter().all(|group| *group == 4));
    let mask = made.values::<f32>(Domain::Vertex, names::MASK).unwrap();
    assert!(mask.iter().all(|mask| *mask > 0.999));
}

#[test]
fn quads_can_be_the_same_on_both_sides() {
    let mut shape = halves();
    for place in shape.positions_mut() {
        place.z += 0.3 * place.x;
    }
    let settings = RemeshQuads {
        count: 1200,
        x: true,
        y: true,
        ..RemeshQuads::default()
    };
    let made = settings.apply(&shape).unwrap();
    assert_closed(&made);
    assert!(made.faces().all(|face| face.len() == 4));
    let count = made.count(Domain::Face);
    assert!((900..1500).contains(&count), "{count}");
    let places: HashSet<_> = made
        .positions()
        .iter()
        .map(|place| place.to_array().map(f32::to_bits))
        .collect();
    for place in made.positions() {
        for across in [vec3(-1.0, 1.0, 1.0), vec3(1.0, -1.0, 1.0)] {
            let across = *place * across;
            assert!(
                places.contains(&across.to_array().map(f32::to_bits)) || across.x * across.y == 0.0
            );
        }
    }
    let smooth = made.values::<bool>(Domain::Face, names::SMOOTH).unwrap();
    assert!(smooth.iter().all(|is_smooth| *is_smooth));
    assert!(Selection::of(&made).faces.iter().all(|is_on| *is_on));
}

/// A sharp edge goes along the mirror, close to it, and a face lies on it.
#[test]
fn quads_are_closed_at_the_mirror() {
    let mut leaning = cube();
    for place in leaning.positions_mut() {
        place.x = place.x.min(0.05 * place.y - 0.02);
    }
    let mut beside = cube();
    beside.positions_mut().iter_mut().for_each(|it| it.x -= 1.0);
    for (shape, wanted) in [(leaning, 7.804), (beside, 16.0)] {
        for count in [100, 2000] {
            let settings = RemeshQuads {
                count,
                x: true,
                ..RemeshQuads::default()
            };
            let made = settings.apply(&shape).unwrap();
            assert_closed(&made);
            assert!((volume(&made) - wanted).abs() < 0.1, "{}", volume(&made));
        }
    }
}

/// The middles of two mirrors go on from each other almost in a straight line, and all the faces are bent.
#[test]
fn quads_are_closed_where_two_mirrors_meet() {
    for bend in [0.0_f32, 1.0, 2.5] {
        let places = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, -bend],
            [0.0, 1.0, bend],
            [-1.0, 0.0, -bend],
            [0.0, -1.0, bend],
            [0.0, 0.0, -3.0 * bend.max(1.0)],
        ];
        let sides = (0..4).map(|side| [1 + side, 1 + (side + 1) % 4]);
        let faces = sides.flat_map(|[a, b]| [vec![0, a, b], vec![5, b, a]]);
        let faces: Vec<_> = faces.collect();
        let shape = EditMesh::new(places.map(Vec3::from).to_vec(), &faces, &[]).unwrap();
        for count in [50, 200, 1000] {
            let settings = RemeshQuads {
                count,
                x: true,
                y: true,
                ..RemeshQuads::default()
            };
            assert_closed(&settings.apply(&shape).unwrap());
        }
    }
}

#[test]
fn quads_are_closed_where_a_mirror_cuts_bent_faces() {
    let mut shape = cube();
    for place in shape.positions_mut() {
        *place += vec3(
            0.3 * place.y * place.z,
            0.4 * place.x * place.z,
            0.5 * place.x * place.y,
        );
    }
    let settings = RemeshQuads {
        count: 300,
        x: true,
        ..RemeshQuads::default()
    };
    assert_closed(&settings.apply(&shape).unwrap());
}

#[test]
fn quads_keep_what_is_hidden() {
    let mut shape = halves();
    shape
        .values_mut::<bool>(Domain::Face, names::SMOOTH)
        .fill(true);
    let settings = RemeshQuads {
        count: 600,
        is_smooth: false,
        ..RemeshQuads::default()
    };
    let made = settings.apply(&shape).unwrap();
    let hidden = made.values::<bool>(Domain::Vertex, names::HIDDEN).unwrap();
    for (is_hidden, place) in hidden.iter().zip(made.positions()) {
        assert!(place.y.abs() < 0.3 || *is_hidden == (place.y > 0.0));
    }
    let smooth = made.values::<bool>(Domain::Face, names::SMOOTH).unwrap();
    assert!(!smooth.contains(&true));
}

#[test]
fn quads_say_why_they_cannot_be_made() {
    let made = RemeshQuads::default().apply(&EditMesh::default());
    assert_eq!(made.unwrap_err().to_string(), "the mesh has no surface");
}

/// The mask, the groups and the colors are painted on the details, and the new mesh has as many levels.
#[test]
fn what_is_painted_on_details_follows() {
    let flat = with_level_count(&cube(), 1);
    let levels = Levels::new(&flat, 1);
    let mut fine = levels.raised(&flat, 1);
    fine.values_mut::<f32>(Domain::Vertex, names::MASK)
        .fill(1.0);
    fine.values_mut::<i32>(Domain::Face, names::GROUP).fill(4);
    fine.values_mut::<Vec4>(Domain::Vertex, names::COLOR)
        .fill(Vec4::ONE);
    let painted = levels.sculpted(&flat, 1, &fine);
    let quads = RemeshQuads {
        count: 100,
        ..RemeshQuads::default()
    };
    let made = [with(0.25).apply(&painted), quads.apply(&painted)];
    for made in made.map(Result::unwrap) {
        assert_eq!(made.relief().map(Relief::level_count), Some(1));
        let base = base_of(&made);
        let mask = base.values::<f32>(Domain::Vertex, names::MASK).unwrap();
        assert!(mask.iter().all(|mask| *mask > 0.999), "{:?}", mask[0]);
        let groups = base.values::<i32>(Domain::Face, names::GROUP).unwrap();
        assert!(groups.iter().all(|group| *group == 4));
        let colors = base.values::<Vec4>(Domain::Vertex, names::COLOR).unwrap();
        assert!(colors.iter().all(|it| it.distance(Vec4::ONE) < 1e-3));
    }
}
