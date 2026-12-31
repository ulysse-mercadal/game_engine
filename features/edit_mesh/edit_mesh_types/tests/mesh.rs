use edit_mesh_types::{
    Domain, EditMesh, EditMeshError, MeshBuilder, Mix, NearPoints, Relief, ReplaceMesh, StoredMesh,
    Topology, Values, Weight, Weights, names, newell_normal, triangulate,
};
use engine_api::ecs::World;
use engine_api::{Assets, Command};
use glam::{Affine3A, Vec2, Vec3, Vec4};
use scene_types::{Mesh, Vertex, color_of};

fn cube() -> EditMesh {
    EditMesh::from_triangles(&Mesh::cuboid(Vec3::ONE))
}

/// One square with everything that a mesh can have.
fn square() -> EditMesh {
    let positions = vec![Vec3::ZERO, Vec3::X, Vec3::new(1.0, 1.0, 0.0), Vec3::Y];
    let mut mesh = EditMesh::new(positions, &[vec![0, 1, 2, 3]], &[]).unwrap();
    let uvs = vec![Vec2::new(0.0, 1.0), Vec2::ONE, Vec2::X, Vec2::ZERO];
    mesh.set_values(Domain::Corner, names::UV, uvs).unwrap();
    mesh.values_mut::<bool>(Domain::Edge, names::SEAM)[0] = true;
    mesh.values_mut::<i32>(Domain::Face, names::MATERIAL)[0] = 1;
    mesh.set_materials(vec!["wood".to_owned(), "stone".to_owned()]);
    let weight = |group, value| Weight { group, value };
    let weights = vec![
        vec![weight(1, 0.5), weight(0, 0.5)],
        vec![weight(0, 1.0)],
        vec![],
        vec![weight(1, 1.0)],
    ];
    let groups = vec!["arm".to_owned(), "hand".to_owned()];
    let weights = Weights::new(groups, weights).unwrap();
    mesh.set_weights(weights).unwrap();
    mesh
}

#[test]
fn wrong_meshes_are_refused() {
    let positions = vec![Vec3::ZERO, Vec3::X, Vec3::Y];
    let make = |faces: &[Vec<u32>], edges: &[[u32; 2]]| {
        EditMesh::new(positions.clone(), faces, edges).unwrap_err()
    };
    let unknown = |element, vertex| EditMeshError::UnknownVertex {
        element,
        index: 0,
        vertex,
    };
    assert_eq!(make(&[vec![0, 1, 3]], &[]), unknown("face", 3));
    assert_eq!(make(&[], &[[0, 7]]), unknown("edge", 7));
    assert_eq!(make(&[vec![0, 1]], &[]), EditMeshError::WrongFace(0));
    assert_eq!(make(&[vec![0, 1, 0, 2]], &[]), EditMeshError::WrongFace(0));
    assert_eq!(make(&[], &[[0, 0]]), EditMeshError::WrongEdge(0));
    assert_eq!(make(&[], &[[0, 1], [1, 0]]), EditMeshError::WrongEdge(1));
}

#[test]
fn values_need_one_item_for_each_element() {
    let error = square().set_values(Domain::Face, "height", vec![1.0, 2.0]);
    let error = error.unwrap_err().to_string();
    assert_eq!(error, "`height` has 2 values for 1 faces");
}

/// The faces of a cube are flat, so nothing has to say that its edges are sharp.
#[test]
fn the_vertices_of_triangles_become_one() {
    let cube = cube();
    let counts = [Domain::Vertex, Domain::Edge, Domain::Face].map(|it| cube.count(it));
    assert_eq!(counts, [8, 18, 12]);
    assert_eq!(cube.uv_maps().collect::<Vec<_>>(), [names::UV]);
    assert_eq!(cube.attributes().len(), 1);
}

#[test]
fn what_is_drawn_is_the_same_as_what_was_read() {
    for mesh in [Mesh::cuboid(Vec3::ONE), Mesh::sphere(1.0, 8)] {
        let parts = EditMesh::from_triangles(&mesh).parts();
        let [part] = &parts[..] else {
            panic!("there is one material");
        };
        for vertex in part.mesh.vertices() {
            let normal = Vec3::from(vertex.normal);
            let same = mesh.vertices().iter().any(|it| {
                Vec3::from(it.position).distance(vertex.position.into()) < 1e-5
                    && it.uv == vertex.uv
                    && Vec3::from(it.normal).dot(normal) > 0.98
            });
            assert!(same, "{vertex:?}");
        }
    }
}

#[test]
fn smooth_faces_share_their_normals() {
    let mut cube = cube();
    let count = cube.parts()[0].mesh.vertices().len();
    assert_eq!(count, 24);
    cube.values_mut::<bool>(Domain::Face, names::SMOOTH)
        .fill(true);
    let normals = cube.corner_normals(&Topology::new(&cube));
    for (corner, normal) in normals.iter().enumerate() {
        let outside = cube.position(cube.corner_vertex(corner as u32)).normalize();
        assert!(normal.dot(outside) > 0.999, "{normal} is not {outside}");
    }
    cube.values_mut::<bool>(Domain::Edge, names::SHARP)
        .fill(true);
    let normals = cube.corner_normals(&Topology::new(&cube));
    assert!(
        normals
            .iter()
            .all(|normal| normal.max_element().max(-normal.min_element()) == 1.0)
    );
}

#[test]
fn neighbors_are_found() {
    let cube = cube();
    let topology = Topology::new(&cube);
    for edge in 0..cube.count(Domain::Edge) as u32 {
        assert_eq!(topology.edge_faces(edge).count(), 2);
        for corner in topology.edge_corners(edge) {
            assert_eq!(cube.corner_edge(*corner), edge);
            assert_eq!(topology.previous(topology.next(*corner)), *corner);
        }
        for vertex in cube.edges()[edge as usize] {
            assert!(topology.vertex_edges(vertex).contains(&edge));
        }
    }
    for vertex in 0..8 {
        let mut faces = topology.vertex_faces(vertex);
        assert!(faces.all(|face| cube.face(face).vertices().any(|it| it == vertex)));
    }
}

/// Cuts the square in two, from the middle of its bottom to the middle of its top.
///
/// # Arguments
///
/// * `square` - The mesh of the square.
fn cut(square: &EditMesh) -> EditMesh {
    let mut builder = MeshBuilder::new(square);
    let [a, b, c, d] = [0, 1, 2, 3].map(|vertex| builder.copy_vertex(vertex));
    let bottom = builder.vertex(Vec3::X * 0.5, Mix::between(0, 1, 0.5));
    let top = builder.vertex(Vec3::new(0.5, 1.0, 0.0), Mix::between(2, 3, 0.5));
    builder.edge([a, bottom], Mix::copy(0));
    builder.edge([bottom, b], Mix::copy(0));
    let left = [
        (a, Mix::copy(0)),
        (bottom, Mix::between(0, 1, 0.5)),
        (top, Mix::between(2, 3, 0.5)),
        (d, Mix::copy(3)),
    ];
    let right = [
        (bottom, Mix::between(0, 1, 0.5)),
        (b, Mix::copy(1)),
        (c, Mix::copy(2)),
        (top, Mix::between(2, 3, 0.5)),
    ];
    builder.face(left, Mix::copy(0));
    builder.face(right, Mix::copy(0));
    builder.finish()
}

#[test]
fn new_elements_get_the_attributes_of_the_old_ones() {
    let cut = cut(&square());
    let uvs = cut.values::<Vec2>(Domain::Corner, names::UV).unwrap();
    assert_eq!(uvs[1], Vec2::new(0.5, 1.0));
    assert_eq!(uvs[2], Vec2::new(0.5, 0.0));
    let materials = cut.values::<i32>(Domain::Face, names::MATERIAL);
    assert_eq!(materials, Some(&[1, 1][..]));
    let seams = cut.values::<bool>(Domain::Edge, names::SEAM).unwrap();
    assert_eq!(seams.iter().filter(|seam| **seam).count(), 2);
    let weights = cut.weights();
    assert_eq!([weights.value(4, 0), weights.value(4, 1)], [0.75, 0.25]);
    assert_eq!([weights.value(5, 0), weights.value(5, 1)], [0.0, 0.5]);
}

#[test]
fn a_face_without_a_surface_is_not_added() {
    let square = square();
    let mut builder = MeshBuilder::new(&square);
    let first = builder.copy_vertex(0);
    let second = builder.copy_vertex(1);
    assert_eq!(
        builder.copy_face(0, |vertex| [first, second][vertex as usize / 2]),
        None
    );
    assert_eq!(
        builder.copy_face(0, |vertex| [first, second][vertex as usize % 2]),
        None
    );
    assert_eq!(builder.finish().count(Domain::Corner), 0);
}

#[test]
fn a_file_keeps_everything() {
    let mut mesh = cut(&square());
    let loose = EditMesh::new(vec![Vec3::ZERO; 3], &[], &[[2, 0]]).unwrap();
    for (name, values) in [("a", vec![1.5, -2.0]), ("b", vec![0.0, f32::MAX])] {
        mesh.set_values(Domain::Face, name, values).unwrap();
    }
    mesh.set_drawn_uv(names::UV);
    for mesh in [mesh, loose, cube(), EditMesh::default()] {
        assert_eq!(EditMesh::from_bytes(&mesh.to_bytes()), Ok(mesh));
    }
}

/// Whatever byte is wrong, it must not panic.
#[test]
fn a_damaged_file_is_refused() {
    let bytes = square().to_bytes();
    for length in 0..bytes.len() {
        assert!(EditMesh::from_bytes(&bytes[..length]).is_err(), "{length}");
    }
    let mut recent = bytes.clone();
    recent[8] = 200;
    assert_eq!(EditMesh::from_bytes(&recent), Err(EditMeshError::TooRecent));
    assert_eq!(EditMesh::from_bytes(b"{}"), Err(EditMeshError::NotAMesh));
    for index in 0..bytes.len() {
        let mut wrong = bytes.clone();
        wrong[index] ^= 0xff;
        if let Ok(mesh) = EditMesh::from_bytes(&wrong) {
            mesh.parts();
        }
    }
}

#[test]
fn values_with_another_type_are_replaced() {
    let mut mesh = square();
    mesh.values_mut::<f32>(Domain::Face, names::MATERIAL)[0] = 2.0;
    assert_eq!(mesh.values::<i32>(Domain::Face, names::MATERIAL), None);
    let found = mesh
        .attributes()
        .iter()
        .filter(|it| it.name == names::MATERIAL);
    let found: Vec<_> = found.map(|it| &*it.values).collect();
    assert_eq!(found, [&Values::Float(vec![2.0])]);
}

/// The third point of this arrow goes inside.
#[test]
fn hollow_faces_are_filled_without_going_out() {
    let points = [[0.0, 0.0], [2.0, 1.0], [0.5, 1.0], [0.0, 2.0]];
    let points = points.map(|[x, y]| Vec3::new(x, y, 0.0));
    let triangles = triangulate(&points);
    let area = |[a, b, c]: [usize; 3]| (points[b] - points[a]).cross(points[c] - points[a]).z / 2.0;
    assert_eq!(triangles.len(), 2);
    assert!(triangles.iter().all(|it| area(*it) > 0.0), "{triangles:?}");
}

#[test]
fn parts_follow_materials() {
    let mut mesh = cut(&square());
    mesh.values_mut::<i32>(Domain::Face, names::MATERIAL)[0] = 0;
    let parts = mesh.parts();
    assert_eq!(
        parts.iter().map(|part| part.material).collect::<Vec<_>>(),
        [0, 1]
    );
    assert_eq!(parts[0].faces, [0, 0]);
    assert_eq!(parts[1].faces, [1, 1]);
    let vertices = parts[1].mesh.vertices().iter().zip(&parts[1].vertices);
    for (vertex, source) in vertices {
        assert_eq!(Vec3::from(vertex.position), mesh.position(*source));
    }
}

#[test]
fn replacing_a_mesh_can_be_undone() {
    let mut world = World::new();
    world.insert_resource(Assets::default());
    let path = "models/a.mesh";
    let stored = |world: &World| {
        let assets = world.resource::<Assets>().unwrap();
        assets.get::<StoredMesh>(path).map(|it| it.0.clone())
    };
    let undo = Box::new(ReplaceMesh::new(path, cube())).apply(&mut world);
    let undo = Box::new(ReplaceMesh::new(path, square()))
        .apply(&mut world)
        .map(|second| (undo.unwrap(), second));
    let (first, second) = undo.unwrap();
    assert_eq!(*stored(&world).unwrap(), square());
    let redo = second.apply(&mut world).unwrap();
    assert_eq!(*stored(&world).unwrap(), cube());
    redo.apply(&mut world).unwrap();
    assert_eq!(*stored(&world).unwrap(), square());
    first.apply(&mut world).unwrap();
    assert!(stored(&world).is_none());
}

/// The first point and the first place to look are on each side of the edge of a box.
#[test]
fn points_almost_at_the_same_place_are_found() {
    let mut near = NearPoints::new(0.1);
    near.insert(Vec3::splat(-0.02), 1);
    near.insert(Vec3::new(5.0, 0.0, 0.0), 2);
    assert_eq!(near.find(Vec3::splat(0.02)), Some(1));
    assert_eq!(near.find(Vec3::new(4.95, 0.0, 0.0)), Some(2));
    assert_eq!(near.find(Vec3::new(4.8, 0.0, 0.0)), None);
}

#[test]
fn points_at_the_very_same_place_are_found() {
    let mut near = NearPoints::new(0.0);
    let places = [Vec3::ZERO, Vec3::splat(-3.7), Vec3::splat(1e6), Vec3::X];
    for (index, place) in (0..).zip(places) {
        near.insert(place, index);
    }
    for (index, place) in (0..).zip(places) {
        assert_eq!(near.find(place), Some(index));
        assert_eq!(near.find(place + Vec3::Y * 0.1), None);
    }
    assert_eq!(near.find(-Vec3::ZERO), Some(0));
}

/// The distance is smaller than the step between two numbers that far.
#[test]
fn points_are_found_far_from_the_center() {
    let mut near = NearPoints::new(0.001);
    for index in 0..100 {
        near.insert(Vec3::new(1e8 + index as f32 * 8.0, -1e8, 0.0), index);
    }
    assert_eq!(near.find(Vec3::new(1e8 + 80.0, -1e8, 0.0)), Some(10));
    assert_eq!(near.find(Vec3::new(1e8 + 80.0, -1e8, 0.1)), None);
}

#[test]
fn a_selection_does_not_change_what_is_seen() {
    let mesh = square();
    let mut selected = mesh.clone();
    selected.values_mut::<bool>(Domain::Face, names::SELECTED)[0] = true;
    assert!(mesh != selected && mesh.looks_like(&selected));
    let mut moved = mesh.clone();
    moved.positions_mut()[0].x -= 1.0;
    assert!(!mesh.looks_like(&moved));
    let mut heavier = mesh.clone();
    heavier.values_mut::<bool>(Domain::Edge, names::SEAM)[1] = true;
    assert!(!mesh.looks_like(&heavier));
}

#[test]
fn a_face_with_many_sides_is_cut_quickly() {
    let count = 5000;
    let on_star = |index: usize| {
        let angle = index as f32 / count as f32 * std::f32::consts::TAU;
        let radius = if index % 100 < 50 { 1.0 } else { 0.8 };
        Vec3::new(angle.cos(), angle.sin(), 0.0) * radius
    };
    let points: Vec<_> = (0..count).map(on_star).collect();
    let start = std::time::Instant::now();
    let triangles = triangulate(&points);
    assert!(start.elapsed().as_secs() < 5);
    assert_eq!(triangles.len(), count - 2);
    let area = |[a, b, c]: &[usize; 3]| {
        let [a, b, c] = [a, b, c].map(|index| points[*index]);
        (b - a).cross(c - a).z / 2.0
    };
    let whole: f32 = newell_normal(points.iter().copied()).z / 2.0;
    let sum: f32 = triangles.iter().map(area).sum();
    assert!((sum - whole).abs() < 1e-2, "{sum} is not {whole}");
    assert!(triangles.iter().all(|it| area(it) > -1e-4));
}

#[test]
fn no_texture_coordinates_are_lost_once_joined() {
    let mut first = cube();
    let mut second = cube();
    let drawn = first.drawn_uv().unwrap().to_owned();
    first
        .values_mut::<Vec2>(Domain::Corner, &drawn)
        .fill(Vec2::X);
    let values = second.values::<Vec2>(Domain::Corner, &drawn).unwrap();
    let values = values.to_vec();
    second.remove_values(Domain::Corner, &drawn);
    second
        .values_mut::<Vec2>(Domain::Corner, "other")
        .copy_from_slice(&values);
    second
        .values_mut::<Vec2>(Domain::Corner, &drawn)
        .fill(Vec2::Y);
    second.set_drawn_uv("other");
    let joined = first.joined(&second, glam::Affine3A::IDENTITY);
    let count = values.len();
    let part = |name: &str| {
        let all = joined.values::<Vec2>(Domain::Corner, name).unwrap();
        all[count..].to_vec()
    };
    assert_eq!(part(&drawn), values);
    assert_eq!(part("other"), vec![Vec2::Y; count]);
}

/// What covers half of the material with black halves its light.
#[test]
fn colors_are_drawn_over_the_material() {
    let mut mesh = square();
    let half = Vec4::W / 2.0;
    let red = Vec4::new(1.0, 0.0, 0.0, 1.0);
    let colors = vec![Vec4::ZERO, red, half, Vec4::W];
    let grey = color_of(Vec3::splat(0.5));
    let drawn = [[255; 3], [255, 0, 0], grey, [0; 3]];
    for domain in [Domain::Vertex, Domain::Corner] {
        mesh.remove_values(domain, names::COLOR);
        mesh.set_values(domain, names::COLOR, colors.clone())
            .unwrap();
        let part = mesh.parts().remove(0);
        for (vertex, source) in part.mesh.vertices().iter().zip(part.vertices) {
            let [red, green, blue, _] = vertex.color;
            assert_eq!([red, green, blue], drawn[source as usize]);
        }
        mesh.remove_values(domain, names::COLOR);
    }
}

/// Two faces can have different colors at the same vertex.
#[test]
fn the_colors_of_triangles_are_kept() {
    let model = Mesh::cuboid(Vec3::ONE);
    let colors = (0..).zip(model.vertices());
    let vertices = colors.map(|(index, vertex)| Vertex {
        color: [index * 10, 0, 255, 255],
        ..*vertex
    });
    let painted = Mesh::new(vertices.collect(), model.indices().to_vec()).unwrap();
    let mesh = EditMesh::from_triangles(&painted);
    assert_eq!(mesh.count(Domain::Vertex), 8);
    let drawn = mesh.parts().remove(0).mesh;
    let sorted = |mesh: &Mesh| {
        let mut colors: Vec<_> = mesh.vertices().iter().map(|it| it.color).collect();
        colors.sort_unstable();
        colors
    };
    assert_eq!(sorted(&drawn), sorted(&painted));
    assert!(cube().paint().is_none());
}

#[test]
fn a_dense_ball_is_smooth() {
    for count in [32, 256] {
        let ball = EditMesh::from_triangles(&Mesh::sphere(1.0, count));
        let smooth = ball.values::<bool>(Domain::Face, names::SMOOTH);
        assert!(
            smooth.is_some_and(|smooth| !smooth.contains(&false)),
            "{count}"
        );
        assert!(ball.values::<bool>(Domain::Edge, names::SHARP).is_none());
    }
    let flat = cube().values::<bool>(Domain::Face, names::SMOOTH).is_none();
    assert!(flat);
}

/// Where the second mesh goes when two are joined.
fn aside() -> Affine3A {
    Affine3A::from_translation(Vec3::X * 3.0)
}

const RED: Vec4 = Vec4::new(1.0, 0.0, 0.0, 1.0);
const GREEN: Vec4 = Vec4::new(0.0, 1.0, 0.0, 1.0);

/// A cube with a single color.
///
/// # Arguments
///
/// * `domain` - What has the color.
/// * `color` - The color.
fn colored(domain: Domain, color: Vec4) -> EditMesh {
    let mut cube = cube();
    cube.values_mut::<Vec4>(domain, names::COLOR).fill(color);
    cube
}

#[test]
fn colors_of_corners_and_of_vertices_are_joined() {
    let red = colored(Domain::Corner, RED);
    let green = colored(Domain::Vertex, GREEN);
    let count = red.count(Domain::Corner) as u32;
    for (first, second, colors) in [(&red, &green, [RED, GREEN]), (&green, &red, [GREEN, RED])] {
        let joined = first.joined(second, aside());
        let paint = joined.paint().unwrap();
        for corner in 0..joined.count(Domain::Corner) as u32 {
            let color = paint.at(corner, joined.corner_vertex(corner));
            assert_eq!(color, colors[(corner / count) as usize], "{corner}");
        }
    }
}

/// The mask of the first mesh goes from 0 to 1 along the first side of each square.
#[test]
fn what_is_painted_stays_when_the_other_mesh_has_more_levels() {
    let [mut few, mut many] = [cube(), cube()];
    let corners = few.count(Domain::Corner);
    let mut relief = Relief::flat(corners, 1);
    let mask = [0.0f32, 1.0, 0.0, 1.0].repeat(corners);
    relief.paint(Domain::Vertex, names::MASK, Some(mask));
    let groups: Vec<_> = (1..=corners as i32).collect();
    relief.paint(Domain::Face, names::GROUP, Some(groups.clone()));
    few.set_relief(Some(relief)).unwrap();
    many.set_relief(Some(Relief::flat(corners, 2))).unwrap();
    let painted = [0.0f32, 0.5, 1.0].repeat(3 * corners);
    let nothing = vec![0.0f32; 9 * corners];
    let cells: Vec<_> = groups.iter().flat_map(|group| [*group; 4]).collect();
    for is_first in [true, false] {
        let (joined, wanted) = match is_first {
            true => (
                few.joined(&many, aside()),
                [&painted[..], &nothing].concat(),
            ),
            false => (
                many.joined(&few, aside()),
                [&nothing[..], &painted].concat(),
            ),
        };
        let relief = joined.relief().unwrap();
        let mask = relief.painted::<f32>(Domain::Vertex, names::MASK);
        assert_eq!(mask, Some(&wanted[..]));
        let groups = relief.painted::<i32>(Domain::Face, names::GROUP).unwrap();
        let start = if is_first { 0 } else { 4 * corners };
        assert_eq!(groups[start..start + 4 * corners], cells);
    }
}
