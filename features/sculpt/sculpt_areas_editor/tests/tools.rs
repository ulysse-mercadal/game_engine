use edit_mesh_types::{Domain, EditMesh, Topology};
use glam::{Affine3A, Quat, Vec2};
use mesh_testing::grid;
use sculpt_areas_editor::tools;
use sculpt_types::{
    Area, AreaInput, Outline, SculptCamera, SculptEdit, SculptInput, SculptSymmetry,
};
use std::f32::consts::FRAC_PI_2;

/// How many squares are on each side of the ground.
const SIZE: u32 = 4;

/// What a tool does to the ground, seen from above without perspective: X is to the right, and Z goes down.
///
/// # Arguments
///
/// * `id` - The tool, without the name of the feature.
/// * `mesh` - The ground.
/// * `outline` - What the user draws.
/// * `state` - What the ground has.
fn done(
    id: &str,
    mesh: &EditMesh,
    outline: Outline,
    state: &State,
) -> Result<SculptEdit, &'static str> {
    let id = format!("sculpt.{id}");
    let tool = tools().find(|tool| tool.id == id).unwrap();
    let camera = SculptCamera {
        to_eye: Affine3A::from_quat(Quat::from_rotation_x(FRAC_PI_2)),
        is_flat: true,
    };
    (tool.change)(&AreaInput {
        sculpture: SculptInput {
            mesh,
            topology: &Topology::new(mesh),
            mask: &state.mask,
            groups: &state.groups,
            hidden: &state.hidden,
            face: None,
            seed: 0,
            thickness: 0.0,
            color: glam::Vec4::ZERO,
            tolerance: 0.0,
        },
        area: &Area::new(outline, camera, &SculptSymmetry::NONE),
        is_opposite: state.is_opposite,
        start: None,
        options: &[],
    })
}

/// What the ground has besides its shape, and what the user wants.
struct State {
    mask: Vec<f32>,
    groups: Vec<i32>,
    hidden: Vec<bool>,
    is_opposite: bool,
}

impl State {
    /// Nothing is protected, in a group or put away.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The ground.
    fn new(mesh: &EditMesh) -> Self {
        Self {
            mask: vec![0.0; mesh.count(Domain::Vertex)],
            groups: vec![0; mesh.count(Domain::Face)],
            hidden: vec![false; mesh.count(Domain::Face)],
            is_opposite: false,
        }
    }
}

/// The left half of the ground.
fn left() -> Outline {
    let corners = [[-1.0, 1.0], [2.1, 1.0], [2.1, -9.0], [-1.0, -9.0]];
    Outline::Loop(corners.map(Vec2::from).to_vec())
}

/// Whether the middle of each face is on the left.
///
/// # Arguments
///
/// * `mesh` - The ground.
fn left_faces(mesh: &EditMesh) -> Vec<bool> {
    let faces = 0..mesh.count(Domain::Face) as u32;
    faces.map(|face| mesh.face_center(face).x < 2.1).collect()
}

#[test]
fn the_vertices_of_an_area_are_protected_or_freed() {
    let mesh = grid(SIZE);
    let mut state = State::new(&mesh);
    let mask = |value: f32, other: f32| {
        let places = mesh.positions().iter();
        let mask = places.map(|place| if place.x < 2.1 { value } else { other });
        Ok(SculptEdit::Mask(mask.collect()))
    };
    assert_eq!(done("area_mask", &mesh, left(), &state), mask(1.0, 0.0));
    state.is_opposite = true;
    state.mask.fill(0.5);
    assert_eq!(done("area_mask", &mesh, left(), &state), mask(0.0, 0.5));
}

#[test]
fn the_faces_of_an_area_are_put_away_or_shown() {
    let mesh = grid(SIZE);
    let mut state = State::new(&mesh);
    let hidden = Ok(SculptEdit::Hidden(left_faces(&mesh)));
    assert_eq!(done("area_hide", &mesh, left(), &state), hidden);
    state.is_opposite = true;
    state.hidden.fill(true);
    let shown = left_faces(&mesh).into_iter().map(|is_in| !is_in);
    let shown = Ok(SculptEdit::Hidden(shown.collect()));
    assert_eq!(done("area_hide", &mesh, left(), &state), shown);
}

#[test]
fn the_visible_faces_of_an_area_go_in_a_group() {
    let mesh = grid(SIZE);
    let mut state = State::new(&mesh);
    let first = left_faces(&mesh).iter().position(|is_in| *is_in).unwrap();
    state.hidden[first] = true;
    state.groups.fill(3);
    let grouped = |group: i32| {
        let faces = (0..).zip(left_faces(&mesh));
        let groups =
            faces.map(|(face, is_in): (usize, _)| if is_in && face != first { group } else { 3 });
        Ok(SculptEdit::Groups(groups.collect()))
    };
    assert_eq!(done("area_group", &mesh, left(), &state), grouped(4));
    state.is_opposite = true;
    assert_eq!(done("area_group", &mesh, left(), &state), grouped(0));
}

#[test]
fn what_is_beside_a_line_goes_on_it_as_far_as_it_is_free() {
    let mesh = grid(SIZE);
    let mut state = State::new(&mesh);
    for (mask, place) in state.mask.iter_mut().zip(mesh.positions()) {
        *mask = if place.z < 0.1 { 1.0 } else { 0.0 };
    }
    let line = Outline::Line {
        ends: [Vec2::new(3.0, -9.0), Vec2::new(3.0, 9.0)],
        is_limited: false,
    };
    let Ok(SculptEdit::Places(places)) = done("area_flatten", &mesh, line, &state) else {
        panic!("the places do not change");
    };
    for (before, after) in mesh.positions().iter().zip(places) {
        let x = if before.z < 0.1 {
            before.x
        } else {
            before.x.min(3.0)
        };
        assert!(
            (after - before.with_x(x)).length() < 1e-5,
            "{before}: {after}"
        );
    }
}

#[test]
fn an_empty_area_says_so() {
    let mesh = grid(SIZE);
    let beside = Outline::Loop(
        [[-9.0, 9.0], [-8.0, 9.0], [-8.0, 8.0]]
            .map(Vec2::from)
            .to_vec(),
    );
    for tool in ["area_mask", "area_hide", "area_group"] {
        let result = done(tool, &mesh, beside.clone(), &State::new(&mesh));
        assert_eq!(result, Err("Nothing is in this area"), "{tool}");
    }
}

#[test]
fn a_part_of_the_faces_stays_visible() {
    let mesh = grid(SIZE);
    let mut state = State::new(&mesh);
    let corners = [[-1.0, 1.0], [9.0, 1.0], [9.0, -9.0], [-1.0, -9.0]];
    let all = || Outline::Loop(corners.map(Vec2::from).to_vec());
    let refused = Err("Nothing would be visible anymore");
    assert_eq!(done("area_hide", &mesh, all(), &state), refused);
    state.hidden = left_faces(&mesh).iter().map(|is_in| !is_in).collect();
    assert_eq!(done("area_hide", &mesh, left(), &state), refused);
    state.is_opposite = true;
    let shown = Ok(SculptEdit::Hidden(vec![false; state.hidden.len()]));
    assert_eq!(done("area_hide", &mesh, all(), &state), shown);
}
