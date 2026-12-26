use glam::Vec3;
use scene_render_types::Levels;
use scene_types::{Mesh, Vertex};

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
    let levels = Levels::new(&mesh);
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
        assert!(
            furthest <= pair[1].error * 1.5 + 2e-3,
            "{furthest} {pair:?}"
        );
    }
}

#[test]
fn what_is_flat_keeps_its_border_and_the_cuts_of_its_texture() {
    let mesh = cut_square(16);
    let levels = Levels::new(&mesh);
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

#[test]
fn a_light_mesh_has_no_other_level() {
    let cube = Mesh::cuboid(Vec3::ONE);
    let levels = Levels::new(&cube);
    assert_eq!(levels.all.len(), 1);
    assert_eq!(levels.indices, cube.indices());
    let empty = Mesh::new(Vec::new(), Vec::new()).unwrap();
    assert_eq!(Levels::new(&empty).all.len(), 1);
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
        let levels = Levels::new(&mesh);
        println!(
            "TIME {} triangles, {} levels: {:?}",
            mesh.indices().len() / 3,
            levels.all.len(),
            start.elapsed()
        );
    }
}
