use edit_mesh_types::{Domain, EditMesh, Topology, names};
use glam::{Affine3A, Vec3, Vec4};
use mesh_testing::{assert_closed, ball, cube, grid, volume};
use sculpt_commands_editor::{commands, pivots};
use sculpt_editor_types::CommandKind;
use sculpt_types::{PivotInput, SculptEdit, SculptInput};

/// How many squares are on each side of the ground.
const SIZE: u32 = 6;

/// The vertex of the ground at a place.
///
/// # Arguments
///
/// * `mesh` - The ground.
/// * `x` - Its place along X.
/// * `z` - Its place along Z.
fn at(mesh: &EditMesh, x: u32, z: u32) -> usize {
    let place = Vec3::new(x as f32, 0.0, z as f32);
    let mut places = mesh.positions().iter();
    let is_there = |it: &Vec3| (*it - place).with_y(0.0).length() < 0.1;
    places.position(is_there).unwrap()
}

/// What a command makes of a mesh, with the mask, the groups and what is put away that it is given.
///
/// # Arguments
///
/// * `id` - The command, without the name of the feature.
/// * `mesh` - The mesh.
/// * `state` - The rest.
fn done(id: &str, mesh: &EditMesh, state: &State) -> Result<SculptEdit, &'static str> {
    let id = format!("sculpt.{id}");
    let command = commands().find(|command| command.id == id).unwrap();
    state.read(mesh, |input| (command.change)(input))
}

/// What a mesh has besides its shape.
#[derive(Clone)]
struct State {
    mask: Vec<f32>,
    groups: Vec<i32>,
    hidden: Vec<bool>,
    face: Option<u32>,
    seed: u32,
}

impl State {
    /// Nothing is protected, in a group or put away.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    fn new(mesh: &EditMesh) -> Self {
        Self {
            mask: vec![0.0; mesh.count(Domain::Vertex)],
            groups: vec![0; mesh.count(Domain::Face)],
            hidden: vec![false; mesh.count(Domain::Face)],
            face: None,
            seed: 0,
        }
    }

    /// Gives a sculpture to what needs it.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `use_it` - What needs it.
    fn read<T>(&self, mesh: &EditMesh, use_it: impl FnOnce(&SculptInput) -> T) -> T {
        use_it(&SculptInput {
            mesh,
            topology: &Topology::new(mesh),
            mask: &self.mask,
            groups: &self.groups,
            hidden: &self.hidden,
            face: self.face,
            seed: self.seed,
            thickness: 0.2,
            color: Vec4::ONE,
            tolerance: 0.2,
        })
    }
}

/// The mask once it is changed.
///
/// # Arguments
///
/// * `id` - The command, without the name of the feature.
/// * `mesh` - The mesh.
/// * `mask` - The mask before.
/// * `seed` - For what is at random.
fn changed(id: &str, mesh: &EditMesh, mask: &[f32], seed: u32) -> Vec<f32> {
    let state = State {
        mask: mask.to_vec(),
        seed,
        face: Some(0),
        ..State::new(mesh)
    };
    match done(id, mesh, &state) {
        Ok(SculptEdit::Mask(mask)) => mask,
        other => panic!("{id} gives {other:?}"),
    }
}

/// The groups that a command makes.
///
/// # Arguments
///
/// * `id` - The command, without the name of the feature.
/// * `mesh` - The mesh.
/// * `state` - What it has before.
fn grouped(id: &str, mesh: &EditMesh, state: &State) -> Vec<i32> {
    match done(id, mesh, state) {
        Ok(SculptEdit::Groups(groups)) => groups,
        other => panic!("{id} gives {other:?}"),
    }
}

/// What a command puts away.
///
/// # Arguments
///
/// * `id` - The command, without the name of the feature.
/// * `mesh` - The mesh.
/// * `state` - What it has before.
fn hidden(id: &str, mesh: &EditMesh, state: &State) -> Vec<bool> {
    match done(id, mesh, state) {
        Ok(SculptEdit::Hidden(hidden)) => hidden,
        other => panic!("{id} gives {other:?}"),
    }
}

/// How many groups there are.
///
/// # Arguments
///
/// * `groups` - The one of each face.
fn count(groups: &[i32]) -> usize {
    let mut groups = groups.to_vec();
    groups.sort_unstable();
    groups.dedup();
    groups.len()
}

/// Flat ground where only the middle is protected.
fn dot() -> (EditMesh, Vec<f32>, usize) {
    let mesh = grid(SIZE);
    let middle = at(&mesh, 3, 3);
    let mut mask = vec![0.0; mesh.positions().len()];
    mask[middle] = 1.0;
    (mesh, mask, middle)
}

#[test]
fn every_mask_stays_between_nothing_and_all() {
    let (mesh, mask, _) = dot();
    let mask = changed("mask_smooth", &mesh, &mask, 0);
    let ids = commands().filter(|command| command.kind != CommandKind::Take);
    let ids = ids.filter_map(|command| command.id.strip_prefix("sculpt."));
    let by_group = ["mask_group_borders", "mask_random_groups"];
    let ids = ids.filter(|id| id.starts_with("mask_") && !by_group.contains(id));
    for id in ids {
        let new = changed(id, &mesh, &mask, 4);
        assert_eq!(new.len(), mask.len(), "{id}");
        assert!(new.iter().all(|it| (0.0..=1.0).contains(it)), "{id}");
        assert_ne!(new, mask, "{id} changes nothing");
    }
}

#[test]
fn a_mask_grows_and_shrinks_by_one_edge() {
    let (mesh, mask, middle) = dot();
    let grown = changed("mask_grow", &mesh, &mask, 0);
    assert_eq!(grown.iter().sum::<f32>(), 5.0);
    assert_eq!(grown[at(&mesh, 3, 4)], 1.0);
    assert_eq!(changed("mask_shrink", &mesh, &grown, 0), mask);
    let smooth = changed("mask_smooth", &mesh, &mask, 0);
    assert_eq!([smooth[middle], smooth[at(&mesh, 2, 3)]], [0.5, 0.125]);
    let hard = changed("mask_sharpen", &mesh, &smooth, 0);
    assert!(hard[middle] > smooth[middle]);
}

#[test]
fn the_contrast_leaves_the_middle() {
    let mesh = grid(1);
    let mask = [0.0, 0.3, 0.5, 0.8];
    let more = changed("mask_more_contrast", &mesh, &mask, 0);
    for (found, expected) in more.iter().zip([0.0, 0.2, 0.5, 0.95]) {
        assert!((found - expected).abs() < 1e-6, "{more:?}");
    }
    let less = changed("mask_less_contrast", &mesh, &more, 0);
    assert!((less[1] - 0.3).abs() < 1e-6);
    let opposite = changed("mask_invert", &mesh, &mask, 0);
    assert_eq!(opposite, [1.0, 0.7, 0.5, 1.0 - 0.8]);
}

#[test]
fn the_shape_gives_a_mask() {
    let (mut mesh, mask, middle) = dot();
    let borders = changed("mask_borders", &mesh, &mask, 0);
    assert_eq!(borders.iter().sum::<f32>(), (SIZE * 4) as f32);
    assert_eq!(borders[middle], 0.0);
    let top = at(&mesh, 1, 1);
    mesh.positions_mut()[middle].y = -1.0;
    mesh.positions_mut()[top].y = 1.0;
    let hollows = changed("mask_hollows", &mesh, &mask, 0);
    assert_eq!([hollows[middle], hollows[top]], [1.0, 0.0]);
}

#[test]
fn chance_gives_one_value_to_each_part() {
    let count = grid(2).positions().len();
    let mesh = grid(2).joined(&grid(2), Affine3A::IDENTITY);
    let mask = vec![0.0; count * 2];
    let parts = changed("mask_random_parts", &mesh, &mask, 1);
    let (first, second) = parts.split_at(count);
    assert!(first.iter().all(|it| *it == first[0]));
    assert!(second.iter().all(|it| *it == second[0]));
    assert_ne!(first[0], second[0]);
    let one = changed("mask_random", &mesh, &mask, 1);
    assert_ne!(one[0], one[1]);
    assert_ne!(one, changed("mask_random", &mesh, &mask, 2));
}

/// The ground with its left half in the group 1, and the rest in the group 2.
fn halves() -> (EditMesh, State) {
    let mesh = grid(SIZE);
    let faces = 0..mesh.count(Domain::Face) as u32;
    let is_left = |face| mesh.face_center(face).x < SIZE as f32 / 2.0;
    let groups = faces.map(|face| if is_left(face) { 1 } else { 2 });
    let state = State {
        groups: groups.collect(),
        ..State::new(&mesh)
    };
    (mesh, state)
}

#[test]
fn a_mask_follows_the_groups() {
    let (mesh, state) = halves();
    let mask = |id: &str| match done(id, &mesh, &state) {
        Ok(SculptEdit::Mask(mask)) => mask,
        other => panic!("{id} gives {other:?}"),
    };
    let borders = mask("mask_group_borders");
    for (place, value) in mesh.positions().iter().zip(&borders) {
        assert_eq!(*value == 1.0, place.x == 3.0, "{place}");
    }
    let random = mask("mask_random_groups");
    assert_eq!(random[at(&mesh, 0, 0)], random[at(&mesh, 1, 5)]);
    assert_ne!(random[at(&mesh, 0, 0)], random[at(&mesh, 6, 0)]);
}

#[test]
fn a_new_group_takes_some_faces() {
    let (mut mesh, mut state) = halves();
    state.mask[at(&mesh, 0, 0)] = 1.0;
    assert_eq!(
        done("group_mask", &mesh, &state),
        Err("No face is protected")
    );
    state.mask.fill(1.0);
    assert_eq!(count(&grouped("group_mask", &mesh, &state)), 1);
    state.hidden[0] = true;
    let visible = grouped("group_visible", &mesh, &state);
    assert_eq!((visible[0], visible[1]), (state.groups[0], 3));
    assert_eq!(
        done("group_selected", &mesh, &state),
        Err("No face is selected")
    );
    mesh.values_mut::<bool>(Domain::Face, names::SELECTED)[4] = true;
    let selected = grouped("group_selected", &mesh, &state);
    assert_eq!((selected[4], count(&selected)), (3, 3));
}

#[test]
fn the_group_below_the_mouse_grows_and_shrinks() {
    let (mesh, mut state) = halves();
    assert_eq!(
        done("group_grow", &mesh, &state),
        Err("Point at a face first")
    );
    state.face = state
        .groups
        .iter()
        .position(|it| *it == 1)
        .map(|it| it as u32);
    let size = |groups: &[i32]| groups.iter().filter(|group| **group == 1).count();
    let grown = grouped("group_grow", &mesh, &state);
    assert_eq!(size(&grown), 24);
    state.groups = grown;
    let shrunk = grouped("group_shrink", &mesh, &state);
    assert_eq!(size(&shrunk), 18);
}

#[test]
fn faces_are_put_in_groups_by_what_separates_them() {
    let cube = cube();
    let state = State::new(&cube);
    let number = |id: &str, mesh: &EditMesh| count(&grouped(id, mesh, &state));
    assert_eq!(number("group_parts", &cube), 1);
    assert_eq!(number("group_normals", &cube), 6);
    assert_eq!(number("group_borders", &cube), 1);
    assert_eq!(number("group_materials", &cube), 1);
    assert_eq!(done("group_seams", &cube, &state), Err("No edge is marked"));
    let flags = [("group_seams", names::SEAM), ("group_sharp", names::SHARP)];
    for (id, name) in flags {
        let mut marked = cube.clone();
        marked.values_mut::<bool>(Domain::Edge, name).fill(true);
        assert_eq!(number(id, &marked), 6, "{id}");
    }
    let amounts = [
        ("group_creases", names::CREASE),
        ("group_bevels", names::BEVEL_WEIGHT),
    ];
    for (id, name) in amounts {
        let mut marked = cube.clone();
        marked.values_mut::<f32>(Domain::Edge, name).fill(0.4);
        assert_eq!(done(id, &marked, &state), Err("No edge is marked"));
        marked.values_mut::<f32>(Domain::Edge, name).fill(0.6);
        assert_eq!(number(id, &marked), 6, "{id}");
    }
}

#[test]
fn the_highest_group_can_be_hidden() {
    let cube = cube();
    let mut state = State::new(&cube);
    state.groups[0] = i32::MAX;
    state.hidden[0] = true;
    let groups = grouped("group_normals", &cube, &state);
    assert_eq!(groups[0], i32::MAX);
    assert_eq!(count(&groups), 6);
}

#[test]
fn other_colors_leave_the_same_groups() {
    let (mesh, mut state) = halves();
    state.groups[0] = 0;
    state.seed = 7;
    let groups = grouped("group_colors", &mesh, &state);
    assert_eq!((groups[0], count(&groups)), (0, 3));
    assert_ne!(groups, state.groups);
}

#[test]
fn a_group_is_put_away_or_left_alone() {
    let (mesh, mut state) = halves();
    assert_eq!(
        done("hide_group", &mesh, &state),
        Err("Point at a face first")
    );
    state.face = Some(0);
    let of = |group: i32| state.groups.iter().map(move |it| *it == group);
    let (own, other) = (state.groups[0], 3 - state.groups[0]);
    let without: Vec<_> = of(own).collect();
    assert_eq!(hidden("hide_group", &mesh, &state), without);
    let alone: Vec<_> = of(other).collect();
    assert_eq!(hidden("show_group", &mesh, &state), alone);
    assert_eq!(
        done("show_others", &mesh, &state),
        Err("Nothing would be visible anymore")
    );
    state.hidden = alone;
    assert!(!hidden("show_group", &mesh, &state).contains(&true));
    assert_eq!(hidden("show_others", &mesh, &state), without);
    assert!(!hidden("show_all", &mesh, &state).contains(&true));
    let away = |hidden: &[bool]| hidden.iter().filter(|it| **it).count();
    assert_eq!(away(&hidden("show_more", &mesh, &state)), 12);
    assert_eq!(away(&hidden("show_less", &mesh, &state)), 24);
    state.mask.fill(1.0);
    assert_eq!(
        done("hide_masked", &mesh, &state),
        Err("Nothing would be visible anymore")
    );
}

#[test]
fn what_is_put_away_never_joins_a_new_group() {
    let (mesh, mut state) = halves();
    let away = state.groups.iter().map(|group| *group == 2);
    state.hidden = away.collect();
    let groups = grouped("group_parts", &mesh, &state);
    let is_kept = |(face, is_hidden): (usize, &bool)| (groups[face] == 2) == *is_hidden;
    assert!(state.hidden.iter().enumerate().all(is_kept));
    state.groups.fill(1);
    assert_eq!(count(&grouped("group_colors", &mesh, &state)), 1);
}

/// What a command leaves in the mesh, if it changes it, and what it puts in another object.
///
/// # Arguments
///
/// * `id` - The command, without the name of the feature.
/// * `mesh` - The mesh.
/// * `state` - What it has before.
fn split(id: &str, mesh: &EditMesh, state: &State) -> (Option<EditMesh>, EditMesh) {
    match done(id, mesh, state) {
        Ok(SculptEdit::Split { rest, object }) => (rest.map(|rest| *rest), *object),
        other => panic!("{id} gives {other:?}"),
    }
}

/// A ball whose top is protected.
fn half_ball() -> (EditMesh, State) {
    let mesh = ball(16);
    let state = State {
        mask: mask_of(&mesh, |place| place.y > -0.01),
        ..State::new(&mesh)
    };
    (mesh, state)
}

/// Protects vertices fully.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `is_protected` - Whether to protect the one at each place.
fn mask_of(mesh: &EditMesh, is_protected: impl Fn(Vec3) -> bool) -> Vec<f32> {
    let places = mesh.positions().iter();
    places
        .map(|place| f32::from(u8::from(is_protected(*place))))
        .collect()
}

#[test]
fn what_is_protected_is_copied_with_a_thickness() {
    let (mesh, state) = half_ball();
    let (rest, copy) = split("mask_extract", &mesh, &state);
    assert_eq!(rest, None);
    assert_closed(&copy);
    let height = copy.positions().iter().map(|place| place.y);
    assert!((height.fold(0.0, f32::max) - 1.2).abs() < 0.01);
    assert!(volume(&copy) > 0.0);
    assert!(copy.values::<f32>(Domain::Vertex, names::MASK).is_none());
}

#[test]
fn what_is_protected_is_sliced_off() {
    let (mesh, state) = half_ball();
    let (rest, piece) = split("mask_split", &mesh, &state);
    let rest = rest.unwrap();
    let faces = [&rest, &piece].map(|part| part.count(Domain::Face));
    assert_eq!(faces[0] + faces[1], mesh.count(Domain::Face));
    assert!(rest.positions().iter().all(|place| place.y < 0.01));
    assert!(piece.positions().iter().all(|place| place.y > -0.01));
    match done("mask_slice", &mesh, &state) {
        Ok(SculptEdit::Mesh(open)) => assert_eq!(*open, rest),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_slice_is_closed_by_a_group() {
    let mut mesh = ball(16);
    let edges = mesh.count(Domain::Edge);
    let seams = mesh.values_mut::<bool>(Domain::Edge, names::SEAM);
    seams.fill(true);
    let two = mesh.joined(&mesh, Affine3A::from_translation(Vec3::X * 5.0));
    let state = State {
        mask: mask_of(&two, |place| place.y > 0.5 || place.y < -0.5),
        ..State::new(&two)
    };
    let Ok(SculptEdit::Mesh(closed)) = done("mask_slice_closed", &two, &state) else {
        panic!("it is not closed")
    };
    assert_closed(&closed);
    let groups = closed.values::<i32>(Domain::Face, names::GROUP).unwrap();
    assert_eq!(groups.iter().filter(|group| **group == 1).count(), 4);
    let seams = closed.values::<bool>(Domain::Edge, names::SEAM).unwrap();
    assert!(seams.iter().all(|is_seam| *is_seam) && seams.len() < edges * 2);
}

#[test]
fn a_part_can_only_be_taken_if_there_is_one() {
    let mesh = cube();
    let nothing = State::new(&mesh);
    let all = State {
        mask: vec![1.0; 8],
        ..nothing.clone()
    };
    for id in [
        "mask_extract",
        "mask_slice",
        "mask_slice_closed",
        "mask_split",
    ] {
        assert!(done(id, &mesh, &nothing).is_err());
        assert_eq!(done(id, &mesh, &all).is_ok(), id == "mask_extract");
    }
}

#[test]
fn the_group_below_the_mouse_is_copied() {
    let (mesh, mut state) = halves();
    assert!(done("group_extract", &mesh, &state).is_err());
    state.face = Some(0);
    let expected = state.groups.iter().filter(|it| **it == state.groups[0]);
    let expected = expected.count();
    let (rest, copy) = split("group_extract", &mesh, &state);
    assert_eq!(rest, None);
    assert_closed(&copy);
    assert!(copy.count(Domain::Face) > expected * 2);
}

#[test]
fn a_group_is_sliced_off_and_the_mask_stays() {
    let (mut mesh, mut state) = halves();
    let mask = mesh.values_mut::<f32>(Domain::Vertex, names::MASK);
    mask.fill(0.5);
    state.mask.fill(0.5);
    state.face = Some(0);
    let Ok(SculptEdit::Mesh(rest)) = done("group_slice", &mesh, &state) else {
        panic!("it is not sliced")
    };
    assert_eq!(rest.count(Domain::Face), mesh.count(Domain::Face) / 2);
    let mask = rest.values::<f32>(Domain::Vertex, names::MASK).unwrap();
    assert!(mask.iter().all(|value| *value == 0.5));
}

/// The ground with some faces in the group 1, that the user points at.
///
/// # Arguments
///
/// * `size` - How many squares it has on each side.
/// * `is_in` - Whether to put in it the one at a row and a column.
fn with_group(size: u32, is_in: impl Fn(u32, u32) -> bool) -> (EditMesh, State) {
    let mesh = grid(size);
    let cells = (0..mesh.count(Domain::Face) as u32).map(|face| {
        let center = mesh.face_center(face);
        i32::from(is_in(center.x as u32, center.z as u32))
    });
    let mut state = State::new(&mesh);
    state.groups = cells.collect();
    state.face = state
        .groups
        .iter()
        .position(|group| *group == 1)
        .map(|it| it as u32);
    (mesh, state)
}

#[test]
fn a_copy_of_faces_that_touch_at_a_vertex_is_closed() {
    let (mesh, state) = with_group(4, |x, z| (x + z) % 2 == 0);
    let (_, copy) = split("group_extract", &mesh, &state);
    assert_closed(&copy);
    assert_eq!(copy.count(Domain::Vertex), 8 * 8);
}

/// Slices a part of a mesh off and closes it.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `is_protected` - What to slice off.
fn slice(mesh: &EditMesh, is_protected: impl Fn(Vec3) -> bool) -> Result<EditMesh, &'static str> {
    let state = State {
        mask: mask_of(mesh, is_protected),
        ..State::new(mesh)
    };
    match done("mask_slice_closed", mesh, &state)? {
        SculptEdit::Mesh(closed) => Ok(*closed),
        other => panic!("{other:?}"),
    }
}

#[test]
fn holes_that_touch_are_closed_one_by_one() {
    let mesh = ball(16);
    let middle = mesh.count(Domain::Face) as u32 / 2;
    let topology = Topology::new(&mesh);
    let sides: Vec<_> = mesh
        .face(middle)
        .edges()
        .flat_map(|edge| topology.edge_faces(edge))
        .collect();
    let mut selected = mesh.clone();
    let hidden =
        (0..mesh.count(Domain::Face) as u32).map(|face| !sides.contains(&face) || face == middle);
    let state = State {
        mask: vec![1.0; mesh.count(Domain::Vertex)],
        hidden: hidden.collect(),
        ..State::new(&mesh)
    };
    selected
        .values_mut::<bool>(Domain::Face, names::HIDDEN)
        .copy_from_slice(&state.hidden);
    let Ok(SculptEdit::Mesh(closed)) = done("mask_slice_closed", &selected, &state) else {
        panic!("it is not closed")
    };
    assert_closed(&closed);
    assert_eq!(closed.count(Domain::Face), mesh.count(Domain::Face));
    let hidden = closed.values::<bool>(Domain::Face, names::HIDDEN).unwrap();
    assert_eq!(hidden.iter().filter(|hidden| !**hidden).count(), 4);
}

#[test]
fn a_cut_through_a_hole_is_not_closed() {
    let ball = ball(16);
    let is_side = |face: u32| ball.face_center(face).x > 0.9;
    let open = mesh_tools_types::keep_faces(&ball, |face| !is_side(face));
    assert!(slice(&open, |place| place.y > -0.01).is_err());
    let closed = slice(&open, |place| place.x < -0.5).unwrap();
    assert!(closed.count(Domain::Face) < open.count(Domain::Face));
}

#[test]
fn a_slice_leaves_what_has_no_face() {
    let ball = ball(16);
    let mut places = ball.positions().to_vec();
    places.push(Vec3::Y * 3.0);
    let far = places.len() as u32 - 1;
    let faces: Vec<Vec<u32>> = ball.faces().map(|face| face.vertices().collect()).collect();
    let mesh = EditMesh::new(places, &faces, &[[0, far]]).unwrap();
    let closed = slice(&mesh, |place| place.y > 0.5).unwrap();
    let ends = closed
        .edges()
        .iter()
        .map(|ends| ends.map(|end| closed.position(end).y));
    let mut wires = ends.filter(|ends| ends.contains(&3.0));
    let [a, b] = wires.next().unwrap();
    assert_eq!(a.min(b), 1.0);
}

/// Where a pivot is.
///
/// # Arguments
///
/// * `id` - The pivot, without the name of the feature.
/// * `mesh` - The mesh.
/// * `state` - What the mesh has besides its shape.
/// * `mirror` - Along which axes the other side does the same.
fn pivot(id: &str, mesh: &EditMesh, state: &State, mirror: [bool; 3]) -> Option<Vec3> {
    let id = format!("sculpt.pivot_{id}");
    let pivot = pivots().find(|pivot| pivot.id == id).unwrap();
    state.read(mesh, |input| (pivot.place)(&PivotInput::new(input, mirror)))
}

#[test]
fn a_pivot_is_in_one_of_two_parts_that_do_the_same() {
    let mesh = ball(24);
    let mut state = State::new(&mesh);
    let across = |state: &State, mirror: bool| {
        ["free", "border"].map(|id| pivot(id, &mesh, state, [mirror, false, false]))
    };
    let whole = across(&state, true)[0].unwrap();
    assert!(whole.length() < 1e-5);
    let sides = mesh
        .positions()
        .iter()
        .map(|place| f32::from(u8::from(place.x.abs() < 0.3)));
    state.mask = sides.collect();
    for place in across(&state, true) {
        assert!(place.unwrap().x > 0.2);
    }
    for place in across(&state, false) {
        assert!(place.unwrap().x.abs() < 1e-5);
    }
}

#[test]
fn a_pivot_follows_the_mask_and_what_is_put_away() {
    let mesh = grid(4);
    let mut state = State::new(&mesh);
    let place = |id: &str, state: &State| pivot(id, &mesh, state, [false; 3]);
    let close = |place: Option<Vec3>, x: f32| {
        let goal = Vec3::new(x, 0.0, 2.0);
        assert!(place.unwrap().distance(goal) < 1e-5, "{place:?}");
    };
    close(place("free", &state), 2.0);
    assert_eq!(place("border", &state), None);
    assert_eq!(place("origin", &state), Some(Vec3::ZERO));
    let sides = mesh
        .positions()
        .iter()
        .map(|place| f32::from(u8::from(place.x < 1.5)));
    state.mask = sides.collect();
    close(place("free", &state), 3.0);
    close(place("border", &state), 1.5);
    state.mask.fill(0.0);
    for (face, hidden) in state.hidden.iter_mut().enumerate() {
        *hidden = mesh.face_center(face as u32).x > 2.0;
    }
    close(place("free", &state), 1.0);
    let ends = mesh
        .positions()
        .iter()
        .map(|place| f32::from(u8::from(place.x < 0.5 || place.x > 3.5)));
    state.mask = ends.collect();
    close(place("border", &state), 0.5);
    state.mask.fill(1.0);
    assert_eq!(place("free", &state), None);
}

/// The colors that a command makes.
///
/// # Arguments
///
/// * `id` - The command, without the name of the feature.
/// * `mesh` - The mesh.
/// * `state` - What it has before.
fn colored(id: &str, mesh: &EditMesh, state: &State) -> Vec<Vec4> {
    match done(id, mesh, state) {
        Ok(SculptEdit::Colors(colors)) => colors.values,
        other => panic!("{id} gives {other:?}"),
    }
}

#[test]
fn what_is_free_is_covered_and_uncovered() {
    let mut mesh = grid(3);
    let mut state = State::new(&mesh);
    state.mask[0] = 1.0;
    state.mask[1] = 0.5;
    let filled = colored("colors_fill", &mesh, &state);
    assert_eq!(filled[..3], [Vec4::ZERO, Vec4::ONE * 0.5, Vec4::ONE]);
    mesh.values_mut::<Vec4>(Domain::Vertex, names::COLOR)
        .fill(Vec4::W);
    let removed = colored("colors_none", &mesh, &state);
    assert_eq!(removed[..3], [Vec4::W, Vec4::W * 0.5, Vec4::ZERO]);
}

#[test]
fn a_mask_can_take_the_color_that_is_pointed_at() {
    let mut mesh = grid(8);
    let places = mesh.positions().to_vec();
    let colors = mesh.values_mut::<Vec4>(Domain::Vertex, names::COLOR);
    for (color, place) in colors.iter_mut().zip(&places) {
        *color = if place.x < 3.5 { Vec4::ONE } else { Vec4::W };
    }
    let mut state = State::new(&mesh);
    assert!(done("mask_color", &mesh, &state).is_err());
    let faces = 0..mesh.count(Domain::Face) as u32;
    state.face = faces
        .into_iter()
        .find(|face| mesh.face_center(*face).x < 2.0);
    let mask = mask_below(&mesh, &state);
    for (mask, place) in mask.iter().zip(&places) {
        assert_eq!(*mask, f32::from(u8::from(place.x < 3.5)));
    }
}

/// The mask of the color that is pointed at.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `state` - What it has before.
fn mask_below(mesh: &EditMesh, state: &State) -> Vec<f32> {
    match done("mask_color", mesh, state) {
        Ok(SculptEdit::Mask(mask)) => mask,
        other => panic!("{other:?}"),
    }
}

/// The corners of a vertex keep their own colors, and the mask takes the one of the face.
#[test]
fn faces_can_have_different_colors_at_the_same_vertex() {
    let mut mesh = grid(8);
    let is_white = |face: usize| mesh.face_center(face as u32).x < 4.0;
    let corners = mesh.faces().enumerate().flat_map(|(face, corners)| {
        let color = if is_white(face) { Vec4::ONE } else { Vec4::W };
        vec![color; corners.len()]
    });
    let corners: Vec<_> = corners.collect();
    let face = (0..mesh.count(Domain::Face)).find(|face| !is_white(*face));
    mesh.set_values(Domain::Corner, names::COLOR, corners.clone())
        .unwrap();
    let mut state = State::new(&mesh);
    state.face = face.map(|face| face as u32);
    state.mask.fill(0.99);
    let removed = colored("colors_none", &mesh, &state);
    for (before, after) in corners.iter().zip(removed) {
        assert!(before.distance(after) < 0.021, "{before} {after}");
    }
    let mask = mask_below(&mesh, &state);
    for (mask, place) in mask.iter().zip(mesh.positions()) {
        assert_eq!(*mask, f32::from(u8::from(place.x >= 4.0)));
    }
}

/// The ground with a bump, its middle in the group 1, and what is around in no group.
fn bump() -> (EditMesh, State) {
    let mut mesh = grid(12);
    let middle = Vec3::new(6.0, 0.0, 6.0);
    for place in mesh.positions_mut() {
        place.y = (3.0 - place.distance(middle)).max(0.0) + place.x * place.x * 0.05;
    }
    let mut state = State::new(&mesh);
    for (face, group) in (0..).zip(&mut state.groups) {
        let center = mesh.face_center(face).with_y(0.0);
        *group = i32::from((center - middle).abs().max_element() < 4.0);
    }
    state.face = state
        .groups
        .iter()
        .position(|group| *group == 1)
        .map(|it| it as u32);
    (mesh, state)
}

/// Where a command puts the vertices.
///
/// # Arguments
///
/// * `id` - The command.
/// * `mesh` - The mesh.
/// * `state` - The rest.
fn placed(id: &str, mesh: &EditMesh, state: &State) -> Vec<Vec3> {
    match done(id, mesh, state) {
        Ok(SculptEdit::Places(places)) => places,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_group_becomes_fair() {
    let (mesh, mut state) = bump();
    let center = at(&mesh, 6, 6);
    let slope = |places: &[Vec3]| places[center].y;
    let film = placed("group_fair", &mesh, &state);
    let smooth = placed("group_fair_slopes", &mesh, &state);
    let ground = 6.0 * 6.0 * 0.05;
    assert!(slope(mesh.positions()) > ground + 2.5);
    assert!((slope(&smooth) - ground).abs() < 0.2, "{}", slope(&smooth));
    assert!(slope(&film) > ground + 0.2, "{}", slope(&film));
    let edge = at(&mesh, 2, 6);
    for places in [&film, &smooth] {
        assert_eq!(places[edge], mesh.positions()[edge]);
        assert_eq!(places[0], mesh.positions()[0]);
    }
    state.mask[center] = 1.0;
    let held = placed("group_fair", &mesh, &state);
    assert_eq!(held[center], mesh.positions()[center]);
}

#[test]
fn a_group_without_a_border_does_not_become_fair() {
    let mesh = ball(8);
    let mut state = State::new(&mesh);
    state.groups.fill(1);
    state.face = Some(0);
    let nothing = Err("Nothing inside this group can move");
    assert_eq!(done("group_fair", &mesh, &state), nothing);
    state.groups.fill(0);
    assert_eq!(
        done("group_fair", &mesh, &state),
        Err("This face is in no group")
    );
}

#[test]
fn a_group_is_sliced_off() {
    let (mesh, state) = bump();
    let taken = state.groups.iter().filter(|group| **group == 1).count();
    let Ok(SculptEdit::Mesh(rest)) = done("group_slice", &mesh, &state) else {
        panic!("nothing is sliced off");
    };
    assert_eq!(rest.count(Domain::Face), mesh.count(Domain::Face) - taken);
    let whole = State {
        groups: vec![1; state.groups.len()],
        ..state
    };
    assert_eq!(
        done("group_slice", &mesh, &whole),
        Err("Nothing would be left")
    );
}

/// Without a slope around it, the ground is flat again, however large it is.
#[test]
fn a_large_group_becomes_fair_too() {
    let mut mesh = grid(150);
    let middle = Vec3::new(75.0, 0.0, 75.0);
    for place in mesh.positions_mut() {
        *place = place.with_y(0.0);
        place.y = (50.0 - place.distance(middle)).max(0.0);
    }
    let mut state = State::new(&mesh);
    state.groups.fill(1);
    state.face = Some(0);
    for command in ["group_fair", "group_fair_slopes"] {
        let places = placed(command, &mesh, &state);
        let highest = places.iter().map(|place| place.y.abs()).fold(0.0, f32::max);
        assert!(highest < 0.05, "{command} leaves {highest}");
    }
}
