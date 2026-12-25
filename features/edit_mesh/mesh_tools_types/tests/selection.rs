use edit_mesh_types::{Domain, Topology, names};
use mesh_testing::{cube, grid};
use mesh_tools_types::{Selection, active, edge_loop, edge_ring, pick, picks};

#[test]
fn what_is_selected_goes_together() {
    let cube = cube();
    let face = Selection::of_faces(&cube, |face| face == 0);
    let counts = |it: &Selection| {
        let domains = [Domain::Vertex, Domain::Edge, Domain::Face];
        domains.map(|domain| it.elements(domain).count())
    };
    assert_eq!(counts(&face), [4, 4, 1]);
    let vertices = Selection::of_vertices(&cube, |vertex| face.vertices[vertex as usize]);
    assert_eq!(vertices, face);
    let edges = Selection::of_edges(&cube, |edge| edge < 2);
    assert_eq!(counts(&edges), [3, 2, 0]);
}

#[test]
fn it_is_kept_in_the_mesh() {
    let mut cube = cube();
    assert!(Selection::of(&cube).is_empty());
    let face = Selection::of_faces(&cube, |face| face == 0);
    face.write(&mut cube);
    assert_eq!(Selection::of(&cube), face);
    assert_eq!(face.normal(&cube), cube.face_normal(0));
    assert_eq!(face.center(&cube), cube.face_center(0));
}

#[test]
fn what_is_hidden_is_not_selected() {
    let mut cube = cube();
    cube.values_mut::<bool>(Domain::Vertex, names::HIDDEN)[0] = true;
    let all = Selection::of_vertices(&cube, |_| true);
    assert_eq!(all.elements(Domain::Vertex).count(), 7);
    assert_eq!(all.elements(Domain::Face).count(), 3);
}

#[test]
fn picked_elements_are_in_order_until_they_are_left_out() {
    let mut cube = cube();
    let select = |mesh: &mut _, vertices: &[u32]| {
        Selection::of_vertices(mesh, |vertex| vertices.contains(&vertex)).write(mesh);
    };
    select(&mut cube, &[1, 4, 6]);
    pick(&mut cube, Domain::Vertex, &[6, 1]);
    pick(&mut cube, Domain::Vertex, &[4]);
    assert_eq!(picks(&cube, Domain::Vertex), [6, 1, 4]);
    pick(&mut cube, Domain::Vertex, &[6]);
    assert_eq!(active(&cube, Domain::Vertex), Some(6));
    select(&mut cube, &[1, 4]);
    select(&mut cube, &[1, 4, 6]);
    assert_eq!(picks(&cube, Domain::Vertex), [1, 4]);
    select(&mut cube, &[]);
    let order = cube.values::<i32>(Domain::Vertex, names::PICKED);
    assert!(order.is_none(), "nothing is left to keep");
}

/// The line goes from left to right, in the second row of the grid.
#[test]
fn a_loop_goes_straight_and_a_ring_across() {
    let grid = grid(4);
    let topology = Topology::new(&grid);
    let find = |a, b| {
        let mut edges = grid.edges().iter();
        edges.position(|ends| *ends == [a, b]).unwrap() as u32
    };
    let inside = find(6, 7);
    let mut line = edge_loop(&grid, &topology, inside);
    line.sort_unstable();
    let mut expected: Vec<_> = (5..9).map(|start| find(start, start + 1)).collect();
    expected.sort_unstable();
    assert_eq!(line, expected);
    assert_eq!(
        edge_loop(&grid, &topology, find(1, 2)).len(),
        16,
        "the border"
    );
    let ring = edge_ring(&grid, &topology, inside);
    assert_eq!(ring.len(), 5);
    assert!(ring.iter().all(|(_, is_flipped)| !is_flipped));
    assert_eq!(edge_ring(&cube(), &Topology::new(&cube()), 0).len(), 4);
}
