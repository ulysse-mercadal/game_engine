use edit_mesh_types::{Domain, EditMesh, names};
use glam::Vec3;
use mesh_testing::{ball, cube, grid};
use mesh_tools_types::{MeshRays, Ray};
use sculpt_types::{SculptChange, SculptSurface, is_same_sculpture};

/// Checks that a surface knows the same as a new one with the same mesh.
///
/// # Arguments
///
/// * `surface` - The surface.
fn assert_right(surface: &SculptSurface) {
    let new = SculptSurface::new(surface.mesh());
    for face in 0..new.mesh().count(Domain::Face) as u32 {
        assert_eq!(surface.face_normal(face), new.face_normal(face));
    }
    for vertex in 0..new.mesh().count(Domain::Vertex) as u32 {
        assert_eq!(surface.normal(vertex), new.normal(vertex));
    }
}

/// Moves what is in a ball along the normals.
///
/// # Arguments
///
/// * `surface` - The surface.
/// * `center` - The middle of the ball.
/// * `radius` - Its radius.
fn swell(surface: &mut SculptSurface, center: Vec3, radius: f32) -> Vec<u32> {
    let vertices = surface.within(center, radius).into_iter();
    let moves = vertices.map(|it| (it, surface.position(it) + surface.normal(it) * 0.3));
    let moves: Vec<_> = moves.collect();
    surface.move_vertices(&moves);
    moves.into_iter().map(|(vertex, _)| vertex).collect()
}

#[test]
fn a_ball_finds_the_vertices_that_are_in_it() {
    let mut surface = SculptSurface::new(&ball(60));
    for (center, radius) in [(Vec3::X, 0.3), (Vec3::Y, 0.7), (Vec3::ONE, 0.5)] {
        swell(&mut surface, center, radius);
        for radius in [0.0, 0.2, 0.9, 5.0] {
            let mut found = surface.within(center, radius);
            found.sort_unstable();
            let vertices = 0..surface.mesh().count(Domain::Vertex) as u32;
            let expected = vertices.filter(|it| surface.position(*it).distance(center) <= radius);
            assert_eq!(found, expected.collect::<Vec<_>>());
        }
    }
}

#[test]
fn normals_follow_the_vertices() {
    for mesh in [cube(), grid(70), ball(90)] {
        let mut surface = SculptSurface::new(&mesh);
        assert_right(&surface);
        assert!(!swell(&mut surface, Vec3::X, 1.5).is_empty());
        assert_ne!(surface.mesh(), &mesh);
        assert_right(&surface);
        assert!(!swell(&mut surface, Vec3::ZERO, 99.0).is_empty());
        assert_right(&surface);
    }
}

#[test]
fn what_is_told_to_change_is_all_that_changes() {
    let before = SculptSurface::new(&ball(50));
    let mut surface = before.clone();
    let vertices = surface.within(Vec3::X, 0.4).into_iter();
    let moves: Vec<_> = vertices
        .map(|it| (it, surface.position(it) * 1.2))
        .collect();
    let told = surface.move_vertices(&moves);
    let look = |surface: &SculptSurface, it| (surface.position(it), surface.normal(it));
    let vertices = 0..surface.mesh().count(Domain::Vertex) as u32;
    for vertex in vertices.filter(|vertex| !told.contains(vertex)) {
        assert_eq!(look(&surface, vertex), look(&before, vertex));
    }
    assert!(told.len() > moves.len() && told.len() < before.mesh().count(Domain::Vertex) / 3);
}

/// The hits are the ones of another way to find them.
#[test]
fn a_ray_meets_the_surface_where_it_is_now() {
    let mut surface = SculptSurface::new(&ball(60));
    swell(&mut surface, Vec3::Z, 0.5);
    let rays = MeshRays::new(surface.mesh());
    let mut hits = 0;
    for step in 0..400 {
        let step = step as f32;
        let aside = Vec3::new((step * 0.37).sin(), (step * 0.91).sin(), 0.0) * 1.2;
        let ray = Ray {
            origin: Vec3::Z * 5.0 + aside,
            direction: Vec3::NEG_Z,
        };
        let expected = rays.hit(ray.origin, ray.direction, 0.0..100.0);
        let hit = surface.hit(ray, 0.0..100.0);
        let distances = [
            expected.map(|hit| hit.distance),
            hit.map(|hit| hit.distance),
        ];
        assert_eq!(distances[0], distances[1]);
        if let Some(hit) = hit {
            hits += 1;
            assert!(hit.place.distance(ray.origin - Vec3::Z * hit.distance) < 1e-5);
            assert_eq!(hit.normal, surface.mesh().face_normal(hit.face));
        }
        assert!(surface.hit(ray, 0.0..1.0).is_none());
    }
    assert!(hits > 100);
}

#[test]
fn neighbors_are_at_the_other_end_of_the_edges() {
    let surface = SculptSurface::new(&cube());
    for vertex in 0..8 {
        let neighbors: Vec<_> = surface.neighbors(vertex).collect();
        assert_eq!(neighbors.len(), 3);
        let place = surface.position(vertex);
        let mut far = neighbors
            .iter()
            .map(|it| surface.position(*it).distance(place));
        assert!(far.all(|far| (far - 2.0).abs() < 1e-5));
    }
}

#[test]
fn hidden_faces_are_left_alone() {
    let mut mesh = grid(2);
    mesh.values_mut::<bool>(Domain::Face, names::HIDDEN)[0] = true;
    let mut surface = SculptSurface::new(&mesh);
    let center = mesh.face_center(0);
    let ray = Ray {
        origin: center + Vec3::Y,
        direction: Vec3::NEG_Y,
    };
    assert!(surface.hit(ray, 0.0..9.0).is_none());
    let found = surface.within(center, 99.0);
    assert_eq!(found.len(), mesh.count(Domain::Vertex) - 1);
    let moves: Vec<_> = found.iter().map(|it| (*it, Vec3::ZERO)).collect();
    surface.move_vertices(&moves);
    assert_eq!(surface.face_normal(0), Vec3::ZERO);
}

#[test]
fn a_mesh_without_faces_has_nothing_to_sculpt() {
    let points = EditMesh::new(vec![Vec3::ZERO, Vec3::X], &[], &[[0, 1]]).unwrap();
    for mesh in [EditMesh::default(), points] {
        let mut surface = SculptSurface::new(&mesh);
        assert!(surface.within(Vec3::ZERO, 9.0).is_empty());
        let ray = Ray {
            origin: Vec3::Z,
            direction: Vec3::NEG_Z,
        };
        assert!(surface.hit(ray, 0.0..9.0).is_none());
        assert!(surface.move_vertices(&[]).is_empty());
    }
}

#[test]
#[ignore = "only tells how long it takes"]
fn time() {
    for size in [500, 1000] {
        let mesh = grid(size);
        let start = std::time::Instant::now();
        let mut surface = SculptSurface::new(&mesh);
        println!("{size}²: new {:?}", start.elapsed());
        for radius in [0.02, 0.1, 0.3].map(|share| share * size as f32) {
            let start = std::time::Instant::now();
            let found = surface.within(Vec3::ZERO, radius);
            let within = start.elapsed();
            let moves: Vec<_> = found
                .iter()
                .map(|it| (*it, surface.position(*it) + Vec3::Y))
                .collect();
            surface.move_vertices(&moves);
            let all = start.elapsed();
            let ray = Ray {
                origin: Vec3::Y * 9.0,
                direction: Vec3::NEG_Y,
            };
            let start = std::time::Instant::now();
            surface.hit(ray, 0.0..99.0).unwrap();
            println!(
                "  {} vertices: found {within:?}, moved {all:?}, ray {:?}",
                found.len(),
                start.elapsed()
            );
        }
    }
}

/// A change of the mask only.
///
/// # Arguments
///
/// * `masked` - The vertices.
fn only_masked(masked: Vec<u32>) -> SculptChange {
    SculptChange {
        masked,
        ..SculptChange::default()
    }
}

#[test]
fn a_surface_takes_the_mask_of_another_version() {
    let free = ball(24);
    let mut masked = free.clone();
    masked.values_mut::<f32>(Domain::Vertex, names::MASK)[3] = 0.5;
    let mut surface = SculptSurface::new(&free);
    assert_eq!(surface.mask(), None);
    assert_eq!(surface.move_to(&masked), only_masked(vec![3]));
    assert_eq!(surface.mask().unwrap()[3], 0.5);
    assert!(surface.move_to(&masked).is_empty());
    assert_eq!(surface.move_to(&free), only_masked(vec![3]));
    assert_eq!(surface.mask(), None);
    assert!(!is_same_sculpture(surface.mesh(), &masked));
}

#[test]
fn a_mesh_with_less_faces_is_another_sculpture() {
    let whole = cube();
    let faces: Vec<_> = whole
        .faces()
        .map(|face| face.vertices().collect())
        .collect();
    let made = |faces: &[Vec<u32>], loose: &[[u32; 2]]| {
        EditMesh::new(whole.positions().to_vec(), faces, loose).unwrap()
    };
    assert!(is_same_sculpture(&whole, &made(&faces, &[])));
    assert!(!is_same_sculpture(&whole, &made(&faces[1..], &[])));
    assert!(!is_same_sculpture(&whole, &made(&faces, &[[0, 7]])));
    let mut turned = faces.clone();
    turned[0].reverse();
    assert!(!is_same_sculpture(&whole, &made(&turned, &[])));
}
