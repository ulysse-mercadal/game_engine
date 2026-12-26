use edit_mesh_types::{Domain, EditMesh};
use mesh_operations::EvenDetail;
use mesh_testing::{all, assert_closed, ball, cube, grid, volume};
use mesh_tools_types::Selection;
use modeling_types::Operation;

/// The settings for a length.
///
/// # Arguments
///
/// * `longest` - The longest edge.
fn to(longest: f32) -> EvenDetail {
    EvenDetail {
        longest,
        ..EvenDetail::default()
    }
}

/// The length of the longest edge of a mesh.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn longest(mesh: &EditMesh) -> f32 {
    let edges = mesh.edges().iter();
    let lengths = edges.map(|[a, b]| mesh.position(*a).distance(mesh.position(*b)));
    lengths.fold(0.0, f32::max)
}

#[test]
fn all_the_triangles_are_about_as_large() {
    let made = to(0.25).apply(&all(cube())).unwrap();
    assert_closed(&made);
    assert!(longest(&made) <= 0.25);
    assert!((volume(&made) - volume(&cube())).abs() < 1e-3);
    assert!(Selection::of(&made).faces.iter().all(|is_on| *is_on));
    let light = to(0.5).apply(&all(ball(48))).unwrap();
    assert!(light.count(Domain::Face) * 8 < ball(48).count(Domain::Face));
}

#[test]
fn only_the_selected_faces_change() {
    let mut flat = grid(4);
    let faces = Selection::of_faces(&flat, |face| flat.face_center(face).x < 1.0);
    faces.write(&mut flat);
    let made = to(0.3).apply(&flat).unwrap();
    let whole = made.faces().filter(|face| face.len() == 4).count();
    assert_eq!(whole, 8);
    for face in Selection::of(&made).elements(Domain::Face) {
        assert!(made.face_center(face).x < 1.0);
    }
}

#[test]
fn what_makes_no_sense_is_refused() {
    let refused = |settings: EvenDetail, mesh: &EditMesh| {
        let made = settings.apply(mesh);
        made.unwrap_err().to_string()
    };
    let small = "the size is too small for this mesh";
    for size in [0.0, 1e-5, f32::NAN] {
        assert_eq!(refused(to(size), &all(cube())), small);
    }
    let nothing = EvenDetail {
        cuts: false,
        merges: false,
        ..to(0.1)
    };
    assert_eq!(
        refused(nothing, &all(cube())),
        "it has to cut edges or to merge some"
    );
    assert!(to(0.1).apply(&cube()).is_err());
}
