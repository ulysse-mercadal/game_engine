use edit_mesh_types::Domain;
use mesh_testing::cube;
use modeling_types::{Modifier, Places};
use triangulate_modifier::Triangulate;

#[test]
fn faces_with_enough_vertices_are_cut() {
    let faces = |least_vertices| {
        let triangulate = Triangulate { least_vertices };
        let mesh = triangulate.apply(&cube(), &Places::default()).unwrap();
        mesh.count(Domain::Face)
    };
    assert_eq!(faces(4), 12);
    assert_eq!(faces(5), 6);
}
