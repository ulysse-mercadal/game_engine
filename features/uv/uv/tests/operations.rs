use edit_mesh_types::{Domain, EditMesh, Topology, names};
use glam::Vec2;
use mesh_testing::{cube, grid};
use mesh_tools_types::Selection;
use modeling_types::Operation;
use uv::*;
use uv_types::islands_in_map;

/// The mesh with only these faces selected.
///
/// # Arguments
///
/// * `mesh` - The mesh to start from.
/// * `faces` - Their numbers.
fn select(mut mesh: EditMesh, faces: &[u32]) -> EditMesh {
    Selection::of_faces(&mesh, |face| faces.contains(&face)).write(&mut mesh);
    mesh
}

/// The mesh with all of its faces selected.
///
/// # Arguments
///
/// * `mesh` - The mesh to start from.
fn all(mesh: EditMesh) -> EditMesh {
    let faces: Vec<_> = (0..mesh.count(Domain::Face) as u32).collect();
    select(mesh, &faces)
}

/// How many parts the mesh has in the image.
///
/// # Arguments
///
/// * `mesh` - A mesh with texture coordinates.
fn islands(mesh: &EditMesh) -> usize {
    let faces: Vec<_> = (0..mesh.count(Domain::Face) as u32).collect();
    let uvs = mesh.values::<Vec2>(Domain::Corner, names::UV).unwrap();
    islands_in_map(mesh, &Topology::new(mesh), uvs, &faces).len()
}

/// The texture coordinates around a face.
///
/// # Arguments
///
/// * `mesh` - A mesh with texture coordinates.
/// * `face` - The number of the face.
fn uvs_of(mesh: &EditMesh, face: u32) -> Vec<Vec2> {
    let corners = mesh.face(face).indices();
    corners
        .map(|corner| mesh.value(Domain::Corner, names::UV, corner))
        .collect()
}

#[test]
fn every_operation_needs_faces() {
    let mesh = cube();
    assert!(Unfold::default().apply(&mesh).is_err());
    assert!(ProjectSmart::default().apply(&mesh).is_err());
    assert!(Arrange::default().apply(&mesh).is_err());
    assert!(SeamsFromIslands.apply(&mesh).is_err());
    assert!(ProjectBox { size: 0.0 }.apply(&all(mesh)).is_err());
}

/// From -1 to 1, a face shows the image four times.
#[test]
fn a_cube_is_unfolded_and_projected() {
    let mesh = all(cube());
    for unfolded in [
        Unfold::default().apply(&mesh),
        ProjectSmart::default().apply(&mesh),
    ] {
        assert_eq!(islands(&unfolded.unwrap()), 6);
    }
    let boxed = ProjectBox::default().apply(&mesh).unwrap();
    let [a, _, c, _] = uvs_of(&boxed, 0)[..] else {
        panic!("it has four sides");
    };
    assert_eq!((c - a).abs(), Vec2::splat(2.0));
    assert!(ProjectAround::default().apply(&mesh).is_ok());
}

/// Not mirrored: it turns the other way than on the surface, since images go down.
#[test]
fn a_face_is_projected_from_its_front() {
    let mesh = select(cube(), &[5]);
    for changed in [ProjectFlat.apply(&mesh), FillEach.apply(&mesh)] {
        let uvs = uvs_of(&changed.unwrap(), 5);
        let mut corners: Vec<_> = uvs.iter().map(|uv| uv.round().to_array()).collect();
        corners.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(corners, [[0.0, 0.0], [0.0, 1.0], [1.0, 0.0], [1.0, 1.0]]);
        assert!((uvs[1] - uvs[0]).perp_dot(uvs[2] - uvs[1]) < 0.0);
    }
}

/// In one piece: the border is not cut, but the faces that were not chosen are.
#[test]
fn seams_follow_islands() {
    let mesh = all(cube());
    let apart = ProjectSmart::default().apply(&mesh).unwrap();
    let cut = SeamsFromIslands.apply(&apart).unwrap();
    let seams = cut.values::<bool>(Domain::Edge, names::SEAM).unwrap();
    assert!(seams.iter().all(|is_seam| *is_seam));
    let whole = SeamsFromIslands.apply(&select(grid(3), &[4])).unwrap();
    let seams = whole.values::<bool>(Domain::Edge, names::SEAM).unwrap();
    assert!(!seams.contains(&true));
}

#[test]
fn islands_get_the_same_size() {
    let mut mesh = ProjectSmart::default().apply(&all(cube())).unwrap();
    let first = mesh.face(0).indices();
    let uvs = mesh.values_mut::<Vec2>(Domain::Corner, names::UV);
    for corner in first {
        uvs[corner as usize] *= 0.1;
    }
    let width = |mesh: &EditMesh, face| {
        let uvs = uvs_of(mesh, face);
        uvs[0].distance(uvs[1])
    };
    let evened = Evened.apply(&mesh).unwrap();
    assert!((width(&evened, 0) / width(&evened, 1) - 1.0).abs() < 1e-3);
    let arrange = Arrange {
        evens_sizes: true,
        ..Arrange::default()
    };
    let packed = arrange.apply(&mesh).unwrap();
    assert!((width(&packed, 0) - 0.33).abs() < 0.01);
}
