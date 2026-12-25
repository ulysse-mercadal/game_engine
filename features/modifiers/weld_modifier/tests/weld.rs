use edit_mesh_types::Domain;
use mesh_testing::grid;
use modeling_types::{Modifier, Places};
use weld_modifier::Weld;

#[test]
fn only_close_vertices_are_merged() {
    let weld = |distance| {
        let weld = Weld { distance };
        let mesh = weld.apply(&grid(2), &Places::default()).unwrap();
        mesh.count(Domain::Vertex)
    };
    assert_eq!(weld(0.5), 9);
    assert_eq!(weld(-1.0), 9);
    assert!(weld(1.1) < 9);
}
