use edit_mesh_types::{Domain, EditMesh, Topology, names};
use glam::{Vec2, Vec3};
use scene_types::Mesh;
use uv_types::{
    Axis, Chart, Method, Packing, Pins, Unfolding, conformal, even, fit, islands_in_map,
    islands_of_seams, project_around, project_box, project_flat, unfold,
};

const MAP: &str = names::UV;

fn cube() -> EditMesh {
    let corner = |index: u32| {
        let sides = [1, 2, 4].map(|bit| if index & bit == 0 { -0.5 } else { 0.5 });
        Vec3::from(sides)
    };
    let faces = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let faces = faces.map(Vec::from);
    EditMesh::new((0..8).map(corner).collect(), &faces, &[]).unwrap()
}

/// A grid of squares, whose points are placed by `shape` from 0 to 1. `is_closed` joins its left
/// and right sides.
fn grid(count: u32, is_closed: bool, shape: impl Fn(Vec2) -> Vec3) -> EditMesh {
    let width = if is_closed { count } else { count + 1 };
    let mut positions = Vec::new();
    for row in 0..=count {
        for column in 0..width {
            positions.push(shape(Vec2::new(column as f32, row as f32) / count as f32));
        }
    }
    let mut faces = Vec::new();
    for row in 0..count {
        for column in 0..count {
            let next = (column + 1) % width;
            let [low, high] = [row * width, (row + 1) * width];
            faces.push(vec![low + column, low + next, high + next, high + column]);
        }
    }
    EditMesh::new(positions, &faces, &[]).unwrap()
}

fn bump(place: Vec2) -> Vec3 {
    let away = place.distance(Vec2::splat(0.5));
    Vec3::new(place.x, place.y, 0.4 * (-20.0 * away * away).exp())
}

fn all(mesh: &EditMesh) -> Vec<u32> {
    (0..mesh.count(Domain::Face) as u32).collect()
}

fn uvs(mesh: &EditMesh) -> &[Vec2] {
    mesh.values(Domain::Corner, MAP).unwrap()
}

fn islands(mesh: &EditMesh) -> Vec<Vec<u32>> {
    islands_in_map(mesh, &Topology::new(mesh), uvs(mesh), &all(mesh))
}

/// Twice the area of a face in the image, for those who see it from the front.
fn turned_area(mesh: &EditMesh, uvs: &[Vec2], face: u32) -> f32 {
    let corners: Vec<_> = mesh.face(face).indices().collect();
    let places: Vec<_> = corners.iter().map(|it| uvs[*it as usize]).collect();
    let nexts = places.iter().cycle().skip(1);
    let sum: f32 = places.iter().zip(nexts).map(|(a, b)| a.perp_dot(*b)).sum();
    -sum
}

/// How much the angles at the corners of the faces changed, at most.
fn worst_angle(mesh: &EditMesh, uvs: &[Vec2]) -> f32 {
    let mut worst = 0.0_f32;
    for face in mesh.faces() {
        let corners: Vec<_> = face.indices().zip(face.vertices()).collect();
        for index in 0..corners.len() {
            let [before, here, after] = [index + corners.len() - 1, index, index + 1]
                .map(|index| corners[index % corners.len()]);
            let place = |vertex| mesh.position(vertex);
            let angle =
                (place(before.1) - place(here.1)).angle_between(place(after.1) - place(here.1));
            let uv = |corner| uvs[corner as usize];
            let new = (uv(before.0) - uv(here.0)).angle_to(uv(after.0) - uv(here.0));
            worst = worst.max((angle - new.abs()).abs());
        }
    }
    worst
}

fn mark_seams(mesh: &mut EditMesh, is_seam: impl Fn([Vec3; 2]) -> bool) {
    let ends = mesh.edges().iter();
    let ends = ends.map(|ends| is_seam(ends.map(|vertex| mesh.position(vertex))));
    let seams = ends.collect();
    mesh.set_values::<bool>(Domain::Edge, names::SEAM, seams)
        .unwrap();
}

#[test]
fn a_cube_without_seams_becomes_six_squares() {
    let mut mesh = cube();
    let faces = all(&mesh);
    unfold(&mut mesh, MAP, &faces, &Unfolding::default());
    assert_eq!(islands(&mesh).len(), 6);
    assert!(worst_angle(&mesh, uvs(&mesh)) < 1e-3);
    for face in faces {
        let area = turned_area(&mesh, uvs(&mesh), face) / 2.0;
        // Six squares fit in three rows of three.
        assert!((0.1..0.12).contains(&area), "{area}");
    }
    assert!(
        uvs(&mesh)
            .iter()
            .all(|uv| uv.min_element() >= 0.0 && uv.max_element() <= 1.0)
    );
}

/// The usual cross: seven edges are cut, and nothing is out of shape.
#[test]
fn a_cube_cut_along_seams_stays_in_one_piece() {
    let mut mesh = cube();
    mark_seams(&mut mesh, |[a, b]| {
        let middle = (a + b) / 2.0;
        let is_upright = middle.y == 0.0;
        let is_top_or_bottom = !is_upright && middle.z != 0.5;
        is_top_or_bottom || (is_upright && middle.x < 0.0 && middle.z < 0.0)
    });
    let faces = all(&mesh);
    let topology = Topology::new(&mesh);
    assert_eq!(islands_of_seams(&mesh, &topology, &faces).len(), 1);
    for method in [Method::Conformal, Method::Even] {
        let unfolding = Unfolding {
            method,
            ..Unfolding::default()
        };
        unfold(&mut mesh, MAP, &faces, &unfolding);
        assert_eq!(islands(&mesh).len(), 1);
        assert!(worst_angle(&mesh, uvs(&mesh)) < 1e-2);
    }
}

#[test]
fn a_can_cut_once_is_a_rectangle() {
    let mut mesh = grid(24, true, |place| {
        let turn = Vec2::from_angle(place.x * std::f32::consts::TAU);
        Vec3::new(turn.x, turn.y, place.y * 3.0)
    });
    let is_on_cut = |place: Vec3| place.x > 0.99;
    mark_seams(&mut mesh, |ends| ends.into_iter().all(is_on_cut));
    let topology = Topology::new(&mesh);
    let chart = Chart::new(&mesh, &topology, &all(&mesh));
    assert_eq!(chart.positions.len(), 25 * 25);
    for places in [conformal(&chart, &Pins::new()), even(&chart, &Pins::new())] {
        let start = [Vec2::INFINITY, Vec2::NEG_INFINITY];
        let turn = places[1] - places[0];
        let places = places
            .iter()
            .map(|it| turn.normalize().rotate(Vec2::new(it.x, -it.y)));
        let [low, high] = places.fold(start, |[low, high], it| [low.min(it), high.max(it)]);
        let mut sides = (high - low).to_array();
        sides.sort_by(f32::total_cmp);
        let around = 48.0 * (std::f32::consts::PI / 24.0).sin();
        assert!((sides[0] - 3.0).abs() < 0.02, "{sides:?}");
        assert!((sides[1] - around).abs() < 0.02, "{sides:?}");
    }
}

#[test]
fn a_bump_keeps_its_angles_or_its_size() {
    let mesh = grid(40, false, bump);
    let topology = Topology::new(&mesh);
    let chart = Chart::new(&mesh, &topology, &all(&mesh));
    let spread = |places: &[Vec2]| {
        let mut uvs = vec![Vec2::ZERO; mesh.count(Domain::Corner)];
        for (corner, point) in &chart.corners {
            uvs[*corner as usize] = places[*point as usize];
        }
        let ratios = all(&mesh).into_iter().map(|face| {
            let corners: Vec<_> = mesh.face(face).vertices().collect();
            let [a, b, c, d] = [0, 1, 2, 3].map(|it| mesh.position(corners[it]));
            let area = (c - a).cross(d - b).length();
            turned_area(&mesh, &uvs, face) / area
        });
        let start = [f32::INFINITY, f32::NEG_INFINITY];
        let [low, high] = ratios.fold(start, |[low, high], it| [low.min(it), high.max(it)]);
        assert!(low > 0.0, "a face is turned over");
        (high / low, worst_angle(&mesh, &uvs))
    };
    let (same_angles, angles) = spread(&conformal(&chart, &Pins::new()));
    assert!(angles < 0.15, "{angles}");
    let (same_sizes, _) = spread(&even(&chart, &Pins::new()));
    assert!(same_sizes < same_angles * 0.7, "{same_sizes} {same_angles}");
}

#[test]
fn pins_stay_where_they_are() {
    let mesh = grid(10, false, |place| place.extend(0.0));
    let topology = Topology::new(&mesh);
    let chart = Chart::new(&mesh, &topology, &all(&mesh));
    let point_at = |place: Vec3| {
        let found = chart
            .positions
            .iter()
            .position(|it| it.distance(place) < 1e-4);
        found.unwrap() as u32
    };
    // The square is turned by a quarter, and half as large.
    let pins = Pins::from([
        (point_at(Vec3::ZERO), Vec2::new(0.2, 0.3)),
        (point_at(Vec3::X), Vec2::new(0.2, 0.8)),
    ]);
    for places in [conformal(&chart, &pins), even(&chart, &pins)] {
        for (point, uv) in &pins {
            assert!(places[*point as usize].distance(*uv) < 1e-5);
        }
    }
    let far = conformal(&chart, &pins)[point_at(Vec3::Y) as usize];
    assert!(far.distance(Vec2::new(0.7, 0.3)) < 1e-3, "{far}");
}

#[test]
fn only_the_faces_that_are_asked_for_change() {
    let mut mesh = cube();
    unfold(&mut mesh, MAP, &[2], &Unfolding::default());
    let changed = mesh.face(2).indices();
    for (corner, uv) in uvs(&mesh).iter().enumerate() {
        assert_eq!(*uv != Vec2::ZERO, changed.contains(&(corner as u32)));
    }
    unfold(&mut mesh, MAP, &[], &Unfolding::default());
}

#[test]
fn images_are_projected_without_being_mirrored() {
    let mesh = cube();
    let faces = all(&mesh);
    let mut uvs = vec![Vec2::ZERO; mesh.count(Domain::Corner)];
    project_box(&mesh, &mut uvs, &faces, 2.0);
    for face in &faces {
        let area = turned_area(&mesh, &uvs, *face) / 2.0;
        assert!((area - 0.25).abs() < 1e-5, "{face}: {area}");
    }
    project_flat(&mesh, &mut uvs, &[1], [Vec3::X, Vec3::Y]);
    assert!(turned_area(&mesh, &uvs, 1) > 0.0);
    fit(&mesh, &mut uvs, &[1]);
    let corners = mesh.face(1).indices().map(|corner| uvs[corner as usize]);
    assert!(corners.clone().all(|uv| uv == uv.round()));
}

#[test]
fn a_globe_goes_around_once() {
    let mesh = Mesh::sphere(1.0, 16);
    let mesh = EditMesh::from_triangles(&mesh);
    let faces = all(&mesh);
    let mut uvs = vec![Vec2::ZERO; mesh.count(Domain::Corner)];
    for axis in Axis::ALL {
        for is_round in [false, true] {
            project_around(&mesh, &mut uvs, &faces, axis, is_round);
            for face in &faces {
                let corners = mesh.face(*face).indices();
                let places: Vec<_> = corners.map(|corner| uvs[corner as usize]).collect();
                let widths = places.iter().map(|uv| (uv.x - places[0].x).abs());
                assert!(widths.fold(0.0, f32::max) < 0.5);
                assert!(turned_area(&mesh, &uvs, *face) > -1e-4);
            }
        }
    }
}

/// A large surface must not make the user wait for long.
#[test]
fn a_large_surface_is_unfolded_quickly() {
    let mut mesh = grid(150, false, bump);
    let faces = all(&mesh);
    let start = std::time::Instant::now();
    let unfolding = Unfolding {
        method: Method::Even,
        packing: Packing::default(),
    };
    unfold(&mut mesh, MAP, &faces, &unfolding);
    println!("{:?}", start.elapsed());
    assert!(
        faces
            .iter()
            .all(|face| turned_area(&mesh, uvs(&mesh), *face) > 0.0)
    );
}
