use edit_mesh_types::{Domain, EditMesh, names};
use glam::Vec3;
use mesh_detail_types::Detail;
use mesh_testing::{assert_closed, ball, grid, volume};
use scene_types::{Mesh, MeshChange, Vertex};
use sculpt_types::{
    DabPlace, DrawnSource, FineDrawn, FineSurface, Footprint, Guard, Paint, PenUse, Reach,
    SculptBrush, SculptPlane, SculptStroke, SculptSurface, SculptSymmetry,
};
use std::collections::BTreeMap;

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

/// Leaves the surface where it is.
const REST: SculptBrush = SculptBrush {
    effect: |_, _| Vec3::ZERO,
    ..RAISE
};

/// Small triangles.
const SMALL: Detail = Detail {
    longest: 0.05,
    cuts: true,
    merges: true,
};

/// A brush on the top of a ball, that goes along X.
///
/// # Arguments
///
/// * `side` - Where it is along X.
fn on_top(side: f32) -> DabPlace {
    DabPlace {
        center: Vec3::new(side, 1.0, 0.0),
        radius: 0.3,
        motion: Vec3::X * 0.1,
        ..DabPlace::default()
    }
}

/// The mesh once a brush touched it.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `stroke` - What the user does.
/// * `places` - Where the brush is each time.
fn sculpt(mesh: &EditMesh, mut stroke: SculptStroke, places: &[DabPlace]) -> EditMesh {
    let first = SculptSurface::new(mesh);
    let mut fine = FineSurface::new(&first);
    for place in places {
        stroke.touch_fine(&first, &mut fine, *place, &SMALL);
    }
    fine.mesh()
}

/// How many vertices of a mesh a condition is true for.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `is_wanted` - The condition, for their places.
fn count(mesh: &EditMesh, is_wanted: impl Fn(Vec3) -> bool) -> usize {
    mesh.positions().iter().filter(|it| is_wanted(**it)).count()
}

#[test]
fn there_is_more_detail_below_the_brush_only() {
    let ball = ball(16);
    let places = [-0.1, 0.0, 0.1].map(on_top);
    let raised = sculpt(&ball, SculptStroke::new(RAISE), &places);
    assert_closed(&raised);
    assert!(volume(&raised) > volume(&ball) * 1.01);
    let near = |place: Vec3| place.distance(Vec3::Y) < 0.3;
    assert!(count(&raised, near) > count(&ball, near) * 5);
    let is_low = |place: Vec3| place.y < 0.3;
    assert_eq!(count(&raised, is_low), count(&ball, is_low));
    let whole = raised.faces().filter(|face| face.len() == 4).count();
    assert!(whole > ball.count(Domain::Face) / 2);
}

#[test]
fn a_brush_that_moves_nothing_only_changes_the_triangles() {
    let flat = grid(8);
    let place = DabPlace {
        center: Vec3::new(4.0, 0.0, 4.0),
        radius: 1.5,
        ..DabPlace::default()
    };
    let made = sculpt(&flat, SculptStroke::new(REST), &[place]);
    assert!(made.positions().iter().all(|place| place.y == 0.0));
    assert!(made.count(Domain::Vertex) > flat.count(Domain::Vertex) * 10);
}

#[test]
fn both_sides_of_a_symmetry_get_the_same_detail() {
    let brush = SculptBrush {
        symmetry: SculptSymmetry {
            mirror: [false, true, false],
            ..SculptSymmetry::NONE
        },
        ..RAISE
    };
    let made = sculpt(&ball(16), SculptStroke::new(brush), &[on_top(0.0)]);
    assert_closed(&made);
    let [up, down] = [1.0, -1.0].map(|side| count(&made, |place| place.y * side > 0.9));
    assert!(up > 100 && up.abs_diff(down) < up / 10, "{up} {down}");
}

#[test]
fn what_is_kept_from_the_brush_stays_as_it_is() {
    let mut masked = ball(16);
    let places = masked.positions().to_vec();
    let mask = masked.values_mut::<f32>(Domain::Vertex, names::MASK);
    for (mask, place) in mask.iter_mut().zip(&places) {
        *mask = f32::from(place.x > 0.0);
    }
    let guard = Guard {
        effect: |input| input.vertices(|it| f32::from(input.surface.position(it).x <= 0.0)),
        value: 0.0,
    };
    let guarded = SculptStroke::new(RAISE).with_guards(vec![guard]);
    let made = [
        sculpt(&masked, SculptStroke::new(RAISE), &[on_top(0.0)]),
        sculpt(&ball(16), guarded, &[on_top(0.0)]),
    ];
    for made in made {
        assert_closed(&made);
        for before in places.iter().filter(|place| place.x > 0.0) {
            assert!(made.positions().contains(before), "{before}");
        }
        let near = |side: f32| count(&made, |place| place.x * side > 0.05 && place.y > 0.9);
        assert!(near(-1.0) > near(1.0) * 5);
    }
}

#[test]
fn a_ray_meets_what_the_brush_made() {
    let first = SculptSurface::new(&ball(16));
    let mut fine = FineSurface::new(&first);
    let ray = mesh_tools_types::Ray {
        origin: Vec3::new(0.01, 5.0, 0.02),
        direction: Vec3::NEG_Y,
    };
    let before = fine.hit(ray, 0.0..10.0).unwrap();
    assert!((before.distance - 4.0).abs() < 0.02 && before.normal.y > 0.9);
    let mut stroke = SculptStroke::new(RAISE);
    for _ in 0..3 {
        stroke.touch_fine(&first, &mut fine, on_top(0.0), &SMALL);
    }
    let after = fine.hit(ray, 0.0..10.0).unwrap();
    assert!(after.distance < before.distance - 0.2);
    let missed = mesh_tools_types::Ray {
        origin: Vec3::new(3.0, 5.0, 0.0),
        ..ray
    };
    assert_eq!(fine.hit(missed, 0.0..10.0), None);
}

/// The corners of the triangles of a mesh, in an order that does not depend on the one of the triangles. What has no area
/// is left out.
///
/// # Arguments
///
/// * `mesh` - What is drawn.
fn drawn_corners(mesh: &Mesh) -> BTreeMap<[u32; 3], Vec<Vertex>> {
    let mut corners = BTreeMap::new();
    for triangle in mesh.indices().chunks(3) {
        let all = [0, 1, 2].map(|it| mesh.vertices()[triangle[it] as usize]);
        let [a, b, c] = all.map(|it| Vec3::from(it.position));
        if (b - a).cross(c - a).length() > 1e-9 {
            for vertex in all {
                let key = vertex.position.map(f32::to_bits);
                corners.entry(key).or_insert_with(Vec::new).push(vertex);
            }
        }
    }
    corners
}

/// What is changed little by little is the same as what is drawn for the mesh at the end.
#[test]
fn what_is_drawn_follows_the_brush() {
    let mut mesh = ball(16);
    mesh.values_mut::<bool>(Domain::Face, names::SMOOTH)
        .fill(true);
    let materials = mesh.values_mut::<i32>(Domain::Face, names::MATERIAL);
    let half = materials.len() / 3;
    materials[..half].fill(1);
    mesh.values_mut::<f32>(Domain::Vertex, names::MASK)
        .fill(0.25);
    let first = SculptSurface::new(&mesh);
    let mut fine = FineSurface::new(&first);
    let parts = mesh.parts_to_move(|_| true);
    let sources = parts.iter().zip(["a", "b"]).map(|(part, name)| {
        let source = DrawnSource {
            corners: &part.corners,
            faces: &part.faces,
        };
        (name.to_owned(), source)
    });
    let sources: Vec<_> = sources.collect();
    let (mut drawn, start) = FineDrawn::new(&fine, &sources);
    let mut meshes: BTreeMap<String, Mesh> = BTreeMap::new();
    let mut apply = |changes: Vec<(String, MeshChange)>| {
        for (name, change) in changes {
            let mesh = meshes
                .entry(name)
                .or_insert_with(|| Mesh::cuboid(Vec3::ZERO));
            mesh.change(change).unwrap();
        }
        meshes.values().cloned().collect::<Vec<_>>()
    };
    apply(start);
    let mut stroke = SculptStroke::new(RAISE);
    let tiny = Detail {
        longest: 0.012,
        ..SMALL
    };
    for (step, detail) in [SMALL, tiny, SMALL].into_iter().enumerate() {
        let place = on_top(step as f32 * 0.1);
        let changed = stroke.touch_fine(&first, &mut fine, place, &detail);
        let seen = apply(drawn.redraw(&fine, changed));
        let expected = fine.mesh().parts_to_move(|_| true);
        assert_eq!(seen.len(), expected.len());
        for ((seen, expected), masks) in seen.iter().zip(&expected).zip(drawn.masks().iter()) {
            let [seen_corners, corners] = [seen, &expected.mesh].map(drawn_corners);
            assert!(seen_corners.keys().eq(corners.keys()));
            let mut worst = 0.0f32;
            for (place, all) in &seen_corners {
                let other = Vec3::from(corners[place][0].normal);
                worst = worst.max(Vec3::from(all[0].normal).distance(other));
            }
            assert!(worst < 0.35, "{worst}");
            assert_eq!(masks.count(), seen.vertices().len());
        }
    }
    assert!(fine.triangle_count() > 5000);
}

#[test]
#[ignore = "only tells how long it takes"]
fn time() {
    let mesh = grid(500);
    let first = SculptSurface::new(&mesh);
    let start = std::time::Instant::now();
    let mut fine = FineSurface::new(&first);
    let part = mesh.parts_to_move(|_| true).remove(0);
    println!("start: {:?}", start.elapsed());
    let source = DrawnSource {
        corners: &part.corners,
        faces: &part.faces,
    };
    let (mut drawn, _) = FineDrawn::new(&fine, &[(String::new(), source)]);
    println!("start, drawn: {:?}", start.elapsed());
    let mut stroke = SculptStroke::new(RAISE);
    for (radius, longest) in [(5.0, 0.5), (5.0, 0.2), (20.0, 0.5), (20.0, 0.5)] {
        let place = DabPlace {
            center: Vec3::new(250.0, 0.0, 250.0),
            radius,
            ..DabPlace::default()
        };
        let detail = Detail { longest, ..SMALL };
        let start = std::time::Instant::now();
        let changed = stroke.touch_fine(&first, &mut fine, place, &detail);
        let touched = start.elapsed();
        let changes = drawn.redraw(&fine, changed);
        println!(
            "{radius}: {touched:?}, drawn {:?}, {} triangles, {} changes",
            start.elapsed(),
            fine.triangle_count(),
            changes.len()
        );
    }
}

/// The pieces of the surface are still those of the shape before the first stroke.
#[test]
fn a_stroke_does_not_depend_on_the_ones_before() {
    let mut old = SculptSurface::new(&ball(24));
    let mut first = SculptStroke::new(RAISE);
    for step in 0..5 {
        first.touch(&mut old, on_top(step as f32 * 0.15));
    }
    first.end(&mut old);
    let new = SculptSurface::new(old.mesh());
    let results = [&old, &new].map(|surface| {
        let mut fine = FineSurface::new(surface);
        let mut stroke = SculptStroke::new(RAISE);
        for step in 0..8 {
            stroke.touch_fine(surface, &mut fine, on_top(step as f32 * 0.07), &SMALL);
        }
        stroke.end_fine(surface, &mut fine, &SMALL);
        fine.mesh()
    });
    assert!(results[0] == results[1]);
}

#[test]
fn what_is_put_away_is_not_cut_beside_the_brush() {
    let mut half = grid(8);
    let centers = (0..half.count(Domain::Face) as u32).map(|face| half.face_center(face).x);
    let centers: Vec<_> = centers.collect();
    let hidden = half.values_mut::<bool>(Domain::Face, names::HIDDEN);
    for (hidden, x) in hidden.iter_mut().zip(centers) {
        *hidden = x > 4.0;
    }
    let place = DabPlace {
        center: Vec3::new(3.5, 0.0, 4.0),
        radius: 2.5,
        ..DabPlace::default()
    };
    let made = sculpt(&half, SculptStroke::new(REST), &[place]);
    let is_far = |place: Vec3| place.x > 5.0;
    assert_eq!(count(&made, is_far), count(&half, is_far));
    let is_seen = |place: Vec3| place.x < 4.0;
    assert!(count(&made, is_seen) > count(&half, is_seen) * 10);
}
