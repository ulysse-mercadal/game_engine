use edit_mesh_types::{Domain, EditMesh, Topology, names};
use glam::{Affine3A, Vec3};
use mesh_testing::{cube, grid};
use sculpt_commands_editor::commands;
use sculpt_types::{SculptEdit, SculptInput};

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
    (command.change)(&SculptInput {
        mesh,
        topology: &Topology::new(mesh),
        mask: &state.mask,
        groups: &state.groups,
        hidden: &state.hidden,
        face: state.face,
        seed: state.seed,
    })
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
    let ids = commands().filter_map(|command| command.id.strip_prefix("sculpt."));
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
