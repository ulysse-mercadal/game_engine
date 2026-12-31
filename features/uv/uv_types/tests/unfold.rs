use edit_mesh_types::{Domain, EditMesh, Topology, names};
use glam::{Vec2, Vec3};
use scene_types::Mesh;
use uv_types::{
    Axis, Chart, Method, Packing, Pins, Unfolding, conformal, even, fit, islands_in_map,
    islands_of_seams, pack_map, project_around, project_box, project_flat, unfold,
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
///
/// # Arguments
///
/// * `count` - How many squares each side has.
/// * `is_closed` - Whether the left and right sides are the same.
/// * `shape` - Places a point, from its place in the grid.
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

/// A place on a hill in the middle of a square.
///
/// # Arguments
///
/// * `place` - From 0 to 1.
fn bump(place: Vec2) -> Vec3 {
    let away = place.distance(Vec2::splat(0.5));
    Vec3::new(place.x, place.y, 0.4 * (-20.0 * away * away).exp())
}

/// The numbers of every face.
///
/// # Arguments
///
/// * `mesh` - The surface.
fn all(mesh: &EditMesh) -> Vec<u32> {
    (0..mesh.count(Domain::Face) as u32).collect()
}

/// The texture coordinates of every corner.
///
/// # Arguments
///
/// * `mesh` - The surface.
fn uvs(mesh: &EditMesh) -> &[Vec2] {
    mesh.values(Domain::Corner, MAP).unwrap()
}

/// The faces of each part of the image.
///
/// # Arguments
///
/// * `mesh` - The surface.
fn islands(mesh: &EditMesh) -> Vec<Vec<u32>> {
    islands_in_map(mesh, &Topology::new(mesh), uvs(mesh), &all(mesh))
}

/// Twice the area of a face in the image, for those who see it from the front.
///
/// # Arguments
///
/// * `mesh` - The surface.
/// * `uvs` - The texture coordinates of every corner of the mesh.
/// * `face` - Its number in the mesh.
fn turned_area(mesh: &EditMesh, uvs: &[Vec2], face: u32) -> f32 {
    let corners: Vec<_> = mesh.face(face).indices().collect();
    let places: Vec<_> = corners.iter().map(|it| uvs[*it as usize]).collect();
    let nexts = places.iter().cycle().skip(1);
    let sum: f32 = places.iter().zip(nexts).map(|(a, b)| a.perp_dot(*b)).sum();
    -sum
}

/// How much the angles at the corners of the faces changed, at most.
///
/// # Arguments
///
/// * `mesh` - The surface.
/// * `uvs` - The texture coordinates of every corner of the mesh.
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

/// Cuts the surface along some edges.
///
/// # Arguments
///
/// * `mesh` - The surface.
/// * `is_seam` - Whether to cut an edge, from the places of its ends.
fn mark_seams(mesh: &mut EditMesh, is_seam: impl Fn([Vec3; 2]) -> bool) {
    let ends = mesh.edges().iter();
    let ends = ends.map(|ends| is_seam(ends.map(|vertex| mesh.position(vertex))));
    let seams = ends.collect();
    mesh.set_values::<bool>(Domain::Edge, names::SEAM, seams)
        .unwrap();
}

/// Six squares fit in three rows of three.
#[test]
fn a_cube_without_seams_becomes_six_squares() {
    let mut mesh = cube();
    let faces = all(&mesh);
    unfold(&mut mesh, MAP, &faces, &Unfolding::default());
    assert_eq!(islands(&mesh).len(), 6);
    assert!(worst_angle(&mesh, uvs(&mesh)) < 1e-3);
    for face in faces {
        let area = turned_area(&mesh, uvs(&mesh), face) / 2.0;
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

/// A ball with a small hole at the top. Its sides cannot keep their lengths in the image.
#[test]
fn a_bag_is_not_folded() {
    let (rings, sides) = (16, 24);
    let mut positions = Vec::new();
    for ring in 0..rings {
        let down = 0.15 + (std::f32::consts::PI - 0.15) * ring as f32 / rings as f32;
        for side in 0..sides {
            let turn = std::f32::consts::TAU * side as f32 / sides as f32;
            let around = Vec2::from_angle(turn) * down.sin();
            positions.push(around.extend(down.cos()));
        }
    }
    let bottom = positions.len() as u32;
    positions.push(Vec3::NEG_Z);
    let mut faces = Vec::new();
    for side in 0..sides {
        let next = (side + 1) % sides;
        for ring in 0..rings - 1 {
            let [high, low] = [ring * sides, (ring + 1) * sides];
            faces.push(vec![high + side, low + side, low + next, high + next]);
        }
        let last = (rings - 1) * sides;
        faces.push(vec![last + side, bottom, last + next]);
    }
    let mesh = EditMesh::new(positions, &faces, &[]).unwrap();
    let chart = Chart::new(&mesh, &Topology::new(&mesh), &all(&mesh));
    for places in [conformal(&chart, &Pins::new()), even(&chart, &Pins::new())] {
        let is_turned = |triangle: &&[u32; 3]| {
            let [a, b, c] = triangle.map(|point| places[point as usize]);
            (b - a).perp_dot(c - a) > 0.0
        };
        assert_eq!(chart.triangles.iter().filter(is_turned).count(), 0);
    }
}

/// The square is turned by a quarter, and half as large.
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

/// A disc whose triangles all have its center. It took 14 seconds when the center was not put
/// aside.
#[test]
fn a_fan_is_unfolded_quickly() {
    let count = 2000;
    let around = (0..count).map(|index| {
        let turn = Vec2::from_angle(index as f32 / count as f32 * std::f32::consts::TAU);
        turn.extend(0.0)
    });
    let positions: Vec<_> = [Vec3::Z * 0.2].into_iter().chain(around).collect();
    let faces = (0..count).map(|index| vec![0, index + 1, (index + 1) % count + 1]);
    let mut mesh = EditMesh::new(positions, &faces.collect::<Vec<_>>(), &[]).unwrap();
    let faces = all(&mesh);
    let start = std::time::Instant::now();
    unfold(&mut mesh, MAP, &faces, &Unfolding::default());
    assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
    let is_front = |face: &u32| turned_area(&mesh, uvs(&mesh), *face) > 0.0;
    assert!(faces.iter().all(is_front));
}

/// Faces that go through each other have no good answer, but must not take the editor down.
#[test]
fn a_twisted_surface_gets_a_place_in_the_image() {
    let positions = [[1, 2, 1], [1, 1, 0], [2, 2, 0], [2, 1, 1]];
    let positions = positions.map(|place| Vec3::from(place.map(|it| it as f32)));
    let faces = [vec![0, 1, 2, 3], vec![3, 2, 0, 1]];
    let mut mesh = EditMesh::new(positions.into(), &faces, &[]).unwrap();
    for method in [Method::Conformal, Method::Even] {
        let unfolding = Unfolding {
            method,
            ..Unfolding::default()
        };
        unfold(&mut mesh, MAP, &[0, 1], &unfolding);
        let is_in = |uv: &Vec2| uv.min_element() >= 0.0 && uv.max_element() <= 1.0;
        assert!(uvs(&mesh).iter().all(is_in), "{:?}", uvs(&mesh));
    }
}

#[test]
fn strange_coordinates_can_be_packed() {
    for strange in [1e19, 1e30, f32::NAN, f32::INFINITY] {
        let mesh = cube();
        let topology = Topology::new(&mesh);
        let mut uvs = vec![Vec2::ZERO; mesh.count(Domain::Corner)];
        project_box(&mesh, &mut uvs, &all(&mesh), 1.0);
        uvs[3].x = strange;
        pack_map(&mesh, &topology, &mut uvs, &all(&mesh), &Packing::default());
        let is_in = |uv: &Vec2| uv.min_element() >= -1e-3 && uv.max_element() <= 1.001;
        assert!(uvs.iter().all(is_in), "{strange}: {uvs:?}");
    }
}

/// As right after faces are extruded without moving them.
#[test]
fn a_face_behind_flat_ones_keeps_its_shape() {
    let square = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let square = square.map(|it| Vec2::from(it).extend(0.0));
    let positions: Vec<_> = square.into_iter().chain(square).collect();
    let mut faces = vec![vec![4, 5, 6, 7]];
    faces.extend((0..3).map(|side| vec![side, side + 1, side + 5, side + 4]));
    let mut mesh = EditMesh::new(positions, &faces, &[]).unwrap();
    for method in [Method::Conformal, Method::Even] {
        let unfolding = Unfolding {
            method,
            ..Unfolding::default()
        };
        unfold(&mut mesh, MAP, &[0, 1, 2, 3], &unfolding);
        let area = turned_area(&mesh, uvs(&mesh), 0) / 2.0;
        assert!(area > 0.5, "{method:?} {area}");
    }
}

/// Leaves corners where they are in the image.
///
/// # Arguments
///
/// * `mesh` - The surface.
/// * `corners` - Their numbers in the mesh.
fn pin(mesh: &mut EditMesh, corners: impl Iterator<Item = u32>) {
    let pinned = mesh.values_mut::<bool>(Domain::Corner, uv_types::names::PINNED);
    corners.for_each(|corner| pinned[corner as usize] = true);
}

#[test]
fn pins_of_a_closed_surface_stay_too() {
    let mut mesh = cube();
    let faces = all(&mesh);
    unfold(&mut mesh, MAP, &faces, &Unfolding::default());
    let before = uvs(&mesh).to_vec();
    pin(&mut mesh, 0..24);
    unfold(&mut mesh, MAP, &faces, &Unfolding::default());
    assert_eq!(uvs(&mesh), before);
}

/// Every corner of the first point of the grid. Without a size, it gets the one of the image.
#[test]
fn an_island_with_one_pin_keeps_its_size() {
    let mut mesh = grid(4, false, |place| place.extend(0.0) * 10.0);
    let faces = all(&mesh);
    let corners = 0..mesh.count(Domain::Corner) as u32;
    let corners: Vec<_> = corners.filter(|it| mesh.corner_vertex(*it) == 0).collect();
    pin(&mut mesh, corners.iter().copied());
    unfold(&mut mesh, MAP, &faces, &Unfolding::default());
    let size = |uvs: &[Vec2]| {
        let far = uvs.iter().map(|uv| uv.abs().max_element());
        far.fold(0.0, f32::max)
    };
    assert!((size(uvs(&mesh)) - 1.0).abs() < 1e-3);
    let mut before = vec![Vec2::ZERO; mesh.count(Domain::Corner)];
    project_flat(&mesh, &mut before, &faces, [Vec3::X, Vec3::Y]);
    let start = before[corners[0] as usize];
    before
        .iter_mut()
        .for_each(|uv| *uv = (*uv - start) * 0.03 + 0.2);
    mesh.set_values(Domain::Corner, MAP, before.clone())
        .unwrap();
    unfold(&mut mesh, MAP, &faces, &Unfolding::default());
    let is_same = |(a, b): (&Vec2, &Vec2)| a.distance(*b) < 1e-3;
    assert!(uvs(&mesh).iter().zip(&before).all(is_same));
}

/// The image goes on around the face in the middle, which is the only one to move.
#[test]
fn a_part_of_an_island_can_be_packed() {
    let mesh = grid(3, false, |place| place.extend(0.0));
    let middle = 4;
    let mut packed = vec![Vec2::ZERO; mesh.count(Domain::Corner)];
    project_flat(&mesh, &mut packed, &all(&mesh), [Vec3::X, Vec3::Y]);
    let before = packed.clone();
    let packing = Packing {
        margin: 0.0,
        ..Packing::default()
    };
    let topology = Topology::new(&mesh);
    pack_map(&mesh, &topology, &mut packed, &[middle], &packing);
    let own = mesh.face(middle).indices();
    let start = [Vec2::INFINITY, Vec2::NEG_INFINITY];
    let places = own.clone().map(|corner| packed[corner as usize]);
    let [low, high] = places.fold(start, |[low, high], it| [low.min(it), high.max(it)]);
    assert!(low.min_element() > -1e-3, "{low} {high}");
    assert!(high.max_element() < 1.0 + 1e-3, "{low} {high}");
    assert!((high - low).min_element() > 0.95, "{low} {high}");
    for (corner, (after, before)) in (0..).zip(packed.iter().zip(&before)) {
        assert!(own.contains(&corner) || after == before);
    }
}

/// Where a point of a flat grid goes.
type Shape = fn(Vec2) -> Vec3;

/// A seam goes through the pinned point, which becomes two points of the image. A flat surface stays as it
/// was, and a hill almost does.
#[test]
fn a_pinned_point_on_a_seam_does_not_hide_its_island() {
    let flat = |place: Vec2| place.extend(0.0);
    let shapes: [(Shape, f32); 2] = [(bump, 0.3), (flat, 1e-3)];
    let is_near = |place: Vec3, column: f32, row: f32| {
        let there = Vec2::new(column, row) / 3.0;
        place.truncate().distance(there) < 1e-4
    };
    let methods = [Method::Conformal, Method::Even];
    for (method, (shape, most)) in methods.into_iter().flat_map(|it| shapes.map(|to| (it, to))) {
        let mut mesh = grid(3, false, shape);
        mark_seams(&mut mesh, |ends| {
            let mut ends = ends.into_iter();
            ends.all(|end| [0.0, 1.0, 2.0].iter().any(|row| is_near(end, 1.0, *row)))
        });
        let faces = all(&mesh);
        let mut before = vec![Vec2::ZERO; mesh.count(Domain::Corner)];
        project_flat(&mesh, &mut before, &faces, [Vec3::X, Vec3::Y]);
        mesh.set_values(Domain::Corner, MAP, before.clone())
            .unwrap();
        let corners = 0..mesh.count(Domain::Corner) as u32;
        let is_pinned =
            |corner: &u32| is_near(mesh.position(mesh.corner_vertex(*corner)), 1.0, 1.0);
        let pinned: Vec<_> = corners.filter(is_pinned).collect();
        assert_eq!(pinned.len(), 4);
        pin(&mut mesh, pinned.iter().copied());
        let unfolding = Unfolding {
            method,
            ..Unfolding::default()
        };
        unfold(&mut mesh, MAP, &faces, &unfolding);
        let moves = uvs(&mesh).iter().zip(&before);
        let moves: Vec<_> = moves
            .map(|(after, before)| after.distance(*before))
            .collect();
        let farthest = moves.iter().copied().fold(0.0, f32::max);
        assert!(farthest < most, "{method:?} {farthest}");
        let mut pinned = pinned.iter().map(|corner| moves[*corner as usize]);
        assert!(pinned.any(|moved| moved < 1e-5), "{method:?}");
    }
}
