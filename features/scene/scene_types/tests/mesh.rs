use glam::Vec3;
use scene_types::{Mesh, MeshChange, MeshError, Vertex};

/// The front of triangles must be on the side of the normals. Some triangles at the
/// poles of a sphere are flat, so they have no front and are left out.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn assert_faces_out(mesh: &Mesh) {
    for triangle in mesh.indices().chunks(3) {
        let corners = [0, 1, 2].map(|i| mesh.vertices()[triangle[i] as usize]);
        let [a, b, c] = corners.map(|corner| Vec3::from(corner.position));
        let front = (b - a).cross(c - a);
        if front.length() > 1e-6 {
            let normal: Vec3 = corners.map(|corner| Vec3::from(corner.normal)).iter().sum();
            assert!(front.dot(normal) > 0.0, "{corners:?}");
        }
    }
}

#[test]
fn shapes_face_out() {
    assert_faces_out(&Mesh::cuboid(Vec3::new(1.0, 2.0, 3.0)));
    assert_faces_out(&Mesh::sphere(2.0, 8));
}

#[test]
fn shapes_have_the_right_size() {
    let cuboid = Mesh::cuboid(Vec3::new(1.0, 2.0, 3.0));
    let corners = cuboid.vertices().iter();
    let corners = corners.map(|vertex| Vec3::from(vertex.position).abs());
    assert!(corners.eq([Vec3::new(0.5, 1.0, 1.5); 24]));
    let sphere = Mesh::sphere(2.0, 8);
    let mut radii = sphere.vertices().iter();
    assert!(radii.all(|vertex| (Vec3::from(vertex.position).length() - 2.0).abs() < 1e-5));
}

#[test]
fn a_mesh_with_wrong_indices_is_refused() {
    let vertices = vec![Vertex::default(); 3];
    let error = Mesh::new(vertices.clone(), vec![0, 1]).unwrap_err();
    assert_eq!(error, MeshError::NotTriangles(2));
    let error = Mesh::new(vertices, vec![0, 1, 3]).unwrap_err();
    assert_eq!(error, MeshError::UnknownVertex { index: 3, count: 3 });
}

#[test]
fn vertices_can_move_in_place() {
    let mut mesh = Mesh::sphere(1.0, 40);
    let last = mesh.vertices().len() as u32 - 1;
    assert!(last > 3000 && mesh.changed_since(0).is_empty());
    let same = mesh.clone();
    let far = [Vec3::X * 9.0, Vec3::Y];
    mesh.move_vertices([(1, far), (600, far)]);
    let moved = mesh.vertices()[600];
    assert_eq!((mesh.edits(), moved.position), (1, [9.0, 0.0, 0.0]));
    assert_eq!(moved.normal, [0.0, 1.0, 0.0]);
    assert_eq!(moved.uv, same.vertices()[600].uv);
    let first = 0..1024;
    assert_eq!(mesh.changed_since(0), std::slice::from_ref(&first));
    mesh.move_vertices([(last, far)]);
    let page = last as usize / 512 * 512..last as usize + 1;
    assert_eq!(mesh.changed_since(1), std::slice::from_ref(&page));
    assert_eq!(mesh.changed_since(0), [first, page]);
    assert!(mesh.changed_since(2).is_empty());
    assert_eq!(mesh.bounds().unwrap()[1].x, 9.0);
    mesh.move_vertices([1, 600, last].map(|index| {
        let vertex = same.vertices()[index as usize];
        (index, [vertex.position, vertex.normal].map(Vec3::from))
    }));
    assert_eq!(mesh, same);
}

#[test]
fn a_change_can_be_changed_back() {
    let mut mesh = Mesh::cuboid(Vec3::ONE);
    let before = mesh.clone();
    let other = Vertex {
        uv: [0.25, 0.75],
        ..mesh.vertices()[3]
    };
    let far = [Vec3::splat(9.0), Vec3::Y];
    let changes = [
        MeshChange::Moves(vec![(2, far)]),
        MeshChange::Colors(vec![(1, [9; 4]), (0, [7; 4])]),
        MeshChange::Vertices(vec![(3, other)]),
        MeshChange::Whole(Mesh::sphere(1.0, 4)),
    ];
    for change in changes {
        let back = mesh.change(change).unwrap();
        assert_ne!(mesh, before);
        mesh.change(back).unwrap();
        assert_eq!(mesh, before);
    }
    let edits = mesh.edits();
    assert_eq!(mesh.change(MeshChange::Moves(vec![(1000, far)])), None);
    assert_eq!(mesh.edits(), edits);
}
