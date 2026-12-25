use glam::Vec3;
use scene_types::{Mesh, MeshError, Vertex};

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
