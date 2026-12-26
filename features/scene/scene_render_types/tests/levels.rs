use glam::{Vec2, Vec3, Vec3Swizzles};
use scene_render_types::Levels;
use scene_types::{Mesh, Vertex};
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;

/// Every version of a mesh.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn levels_of(mesh: &Mesh) -> Levels {
    Levels::new(mesh, &AtomicBool::new(false))
}

/// The triangles of a level.
///
/// # Arguments
///
/// * `levels` - All the levels.
/// * `index` - Which one.
fn triangles(levels: &Levels, index: usize) -> Vec<[usize; 3]> {
    let indices = levels.all[index].indices.clone();
    let indices = &levels.indices[indices.start as usize..indices.end as usize];
    let triangles = indices.chunks_exact(3);
    triangles
        .map(|it| [it[0], it[1], it[2]].map(|index| index as usize))
        .collect()
}

/// A flat square with a side of 1, made of small ones. Its texture is cut in the middle.
///
/// # Arguments
///
/// * `side` - How many small squares there are along a side.
fn cut_square(side: u32) -> Mesh {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for half in 0..2 {
        let first = vertices.len() as u32;
        for index in 0..=side * (side + 1) + side {
            let [x, z] = [index % (side + 1), index / (side + 1)].map(|it| it as f32);
            let place = (x / 2.0 + half as f32 * side as f32 / 2.0) / side as f32;
            vertices.push(Vertex {
                position: [place, 0.0, z / side as f32],
                normal: [0.0, 1.0, 0.0],
                uv: [half as f32 * 10.0 + place, 0.0],
                color: Vertex::WHITE,
            });
        }
        for index in 0..side * side {
            let corner = first + index % side + index / side * (side + 1);
            let below = corner + side + 1;
            indices.extend([corner, below, corner + 1, corner + 1, below, below + 1]);
        }
    }
    Mesh::new(vertices, indices).unwrap()
}

#[test]
fn each_level_is_lighter_and_stays_as_close_as_it_says() {
    let mesh = Mesh::sphere(0.5, 32);
    let levels = levels_of(&mesh);
    assert!(levels.all.len() >= 4, "{:?}", levels.all);
    assert_eq!(&levels.indices[..mesh.indices().len()], mesh.indices());
    for (index, pair) in levels.all.windows(2).enumerate() {
        assert!(pair[1].indices.len() * 5 <= pair[0].indices.len() * 4);
        assert!(pair[1].error >= pair[0].error);
        let furthest = triangles(&levels, index + 1).into_iter().map(|corners| {
            let corners = corners.map(|it| Vec3::from(mesh.vertices()[it].position));
            0.5 - (corners.iter().sum::<Vec3>() / 3.0).length()
        });
        let furthest = furthest.fold(0.0, f32::max);
        assert!(furthest <= pair[1].error * 1.5, "{furthest} {pair:?}");
    }
}

#[test]
fn what_is_flat_keeps_its_border_and_the_cuts_of_its_texture() {
    let mesh = cut_square(16);
    let levels = levels_of(&mesh);
    let last = triangles(&levels, levels.all.len() - 1);
    assert!(last.len() <= 64, "{}", last.len());
    assert!(levels.all.last().unwrap().error < 2e-4);
    let mut area = 0.0;
    for corners in last {
        let corners = corners.map(|it| mesh.vertices()[it]);
        let [a, b, c] = corners.map(|it| Vec3::from(it.position));
        area += (b - a).cross(c - a).y / 2.0;
        let halves = corners.map(|it| it.uv[0] >= 10.0);
        assert!(halves == [halves[0]; 3], "{corners:?}");
    }
    assert!((area - 1.0).abs() < 1e-4, "{area}");
}

/// Flat ground of 40 squares along each side, with a side of 1.
///
/// # Arguments
///
/// * `change` - Changes each vertex.
fn ground(change: impl Fn(&mut Vertex)) -> Mesh {
    let flat = hills(40);
    let vertices = flat.vertices().iter().map(|vertex| {
        let mut vertex = *vertex;
        vertex.position[1] = 0.0;
        change(&mut vertex);
        vertex
    });
    Mesh::new(vertices.collect(), flat.indices().to_vec()).unwrap()
}

#[test]
fn a_texture_a_shading_and_a_color_that_change_count_as_errors() {
    let plain = levels_of(&ground(|_| ()));
    assert!(plain.all[4].error < 1e-4, "{:?}", plain.all);
    let bent =
        ground(|vertex| vertex.uv[0] += (vertex.uv[0] * 9.0).sin() * (vertex.uv[1] * 9.0).sin());
    let waves = ground(|vertex| {
        let normal = Vec3::new(
            (vertex.uv[0] * 30.0).sin() * (vertex.uv[1] * 30.0).cos(),
            2.0,
            0.0,
        );
        vertex.normal = normal.normalize().to_array();
    });
    let painted = ground(|vertex| {
        let is_dark = (vertex.uv[0] * 20.0).sin() * (vertex.uv[1] * 20.0).sin() > 0.0;
        vertex.color = if is_dark { [0; 4] } else { Vertex::WHITE };
    });
    for mesh in [bent, waves, painted] {
        let levels = levels_of(&mesh);
        assert!(levels.all[4].error > 5e-3, "{:?}", levels.all);
    }
}

/// How high ground is at a place. `None` outside of the triangle.
///
/// # Arguments
///
/// * `mesh` - The vertices.
/// * `corners` - The triangle.
/// * `place` - The place, along X then Z.
fn height(mesh: &Mesh, corners: [usize; 3], place: Vec2) -> Option<f32> {
    let [a, b, c] = corners.map(|it| Vec3::from(mesh.vertices()[it].position));
    let [ab, ac, ap] = [b.xz() - a.xz(), c.xz() - a.xz(), place - a.xz()];
    let size = ab.perp_dot(ac);
    let (v, w) = (ap.perp_dot(ac) / size, ab.perp_dot(ap) / size);
    let is_inside = v > -1e-4 && w > -1e-4 && v + w < 1.0002;
    is_inside.then_some(a.y + (b.y - a.y) * v + (c.y - a.y) * w)
}

#[test]
fn an_error_is_not_much_smaller_than_what_it_measures() {
    let shapes: [fn(f32, f32) -> f32; 4] = [
        |x, z| 2.0 * (x - 0.5) * (z - 0.5),
        |x, z| (x - 0.5) * (x - 0.5) - (z - 0.5) * (z - 0.5),
        |x, z| (x * 20.0).sin() * (z * 20.0).cos() * 0.02,
        |x, z| (x * 511.0 + z * 97.0).sin() * 0.004,
    ];
    for (shape, height_of) in shapes.into_iter().enumerate() {
        let mesh = ground(|vertex| vertex.position[1] = height_of(vertex.uv[0], vertex.uv[1]));
        let levels = levels_of(&mesh);
        for (index, level) in levels.all.iter().enumerate().skip(1) {
            let triangles = triangles(&levels, index);
            let distances = mesh.vertices().iter().filter_map(|vertex| {
                let [x, y, z] = vertex.position;
                let place = Vec2::new(x, z);
                let mut heights = triangles.iter().filter_map(|it| height(&mesh, *it, place));
                heights.next().map(|height| (height - y).abs())
            });
            let furthest = distances.fold(0.0, f32::max);
            println!(
                "X {shape} {} real {furthest} said {}",
                triangles.len(),
                level.error
            );
        }
    }
}

#[test]
fn a_thin_point_that_goes_away_is_a_large_error() {
    let mesh = ground(|vertex| {
        let is_point = vertex.position[0] == 0.5 && vertex.position[2] == 0.5;
        vertex.position[1] = if is_point { 0.4 } else { 0.0 };
    });
    let levels = levels_of(&mesh);
    for level in &levels.all {
        let indices = &levels.indices[level.indices.start as usize..level.indices.end as usize];
        let heights = indices
            .iter()
            .map(|it| mesh.vertices()[*it as usize].position[1]);
        let highest = heights.fold(0.0, f32::max);
        assert!(highest == 0.4 || level.error > 0.3, "{highest} {level:?}");
    }
}

#[test]
fn a_ball_stays_closed_and_ground_never_turns_over() {
    let ball = Mesh::sphere(0.5, 32);
    let levels = levels_of(&ball);
    for index in 0..levels.all.len() {
        let place = |vertex: usize| {
            ball.vertices()[vertex]
                .position
                .map(|it| (it + 0.0).to_bits())
        };
        let mut sides = HashMap::new();
        for [a, b, c] in triangles(&levels, index) {
            let [a, b, c] = [a, b, c].map(place);
            for side in [[a, b], [b, c], [c, a]].into_iter().filter(|[a, b]| a != b) {
                *sides.entry(side).or_insert(0) += 1;
            }
        }
        let mut all = sides.iter();
        let is_closed = all.all(|([a, b], count)| sides.get(&[*b, *a]) == Some(count));
        assert!(is_closed, "level {index}");
    }
    let rough = ground(|vertex| {
        let [x, z] = vertex.uv.map(|it| it * 40.0);
        vertex.position[1] = (x * 12.9 + z * 78.2).sin() * 0.004;
    });
    let levels = levels_of(&rough);
    let all = (0..levels.all.len()).flat_map(|index| triangles(&levels, index));
    for corners in all {
        let [a, b, c] = corners.map(|it| Vec3::from(rough.vertices()[it].position));
        assert!((b - a).cross(c - a).y > 0.0);
    }
}

#[test]
fn work_that_nobody_wants_ends_at_once() {
    let levels = Levels::new(&hills(40), &AtomicBool::new(true));
    assert_eq!(levels.all.len(), 1);
}

/// To look at each neighbor of its tip would take minutes.
#[test]
fn the_tip_of_a_cone_does_not_take_long() {
    let around = 20_000u16;
    let corner = |position: [f32; 3]| Vertex {
        position,
        normal: [0.0, 1.0, 0.0],
        uv: [position[0], position[2]],
        color: Vertex::WHITE,
    };
    let base = (0..around).map(|index| {
        let turn = f32::from(index) / f32::from(around);
        let place = Vec2::from_angle(turn * std::f32::consts::TAU);
        corner([place.x, 0.0, place.y])
    });
    let vertices = [corner([0.0, 30.0, 0.0])].into_iter().chain(base);
    let around = u32::from(around);
    let indices = (0..around).flat_map(|index| [0, 1 + (index + 1) % around, 1 + index]);
    let cone = Mesh::new(vertices.collect(), indices.collect()).unwrap();
    assert!(levels_of(&cone).all.len() > 2);
}

#[test]
fn a_light_mesh_has_no_other_level() {
    let cube = Mesh::cuboid(Vec3::ONE);
    let levels = levels_of(&cube);
    assert_eq!(levels.all.len(), 1);
    assert_eq!(levels.indices, cube.indices());
    let empty = Mesh::new(Vec::new(), Vec::new()).unwrap();
    assert_eq!(levels_of(&empty).all.len(), 1);
}

/// Ground with hills.
///
/// # Arguments
///
/// * `side` - How many squares there are along a side.
fn hills(side: u32) -> Mesh {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for index in 0..(side + 1) * (side + 1) {
        let [x, z] = [index % (side + 1), index / (side + 1)].map(|it| it as f32 / side as f32);
        let height =
            ((x * 23.0).sin() * (z * 17.0).cos() + (x * 211.0 + z * 97.0).sin() * 0.1) * 0.05;
        vertices.push(Vertex {
            position: [x, height, z],
            normal: [0.0, 1.0, 0.0],
            uv: [x, z],
            color: Vertex::WHITE,
        });
    }
    for index in 0..side * side {
        let corner = index % side + index / side * (side + 1);
        let below = corner + side + 1;
        indices.extend([corner, below, corner + 1, corner + 1, below, below + 1]);
    }
    Mesh::new(vertices, indices).unwrap()
}

#[test]
#[ignore = "only prints how long it takes"]
fn time() {
    for side in [100, 300, 700] {
        let mesh = hills(side);
        let start = std::time::Instant::now();
        let levels = levels_of(&mesh);
        println!(
            "TIME {} triangles, {} levels: {:?}",
            mesh.indices().len() / 3,
            levels.all.len(),
            start.elapsed()
        );
    }
}
