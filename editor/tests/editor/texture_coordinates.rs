//! Texture coordinates changed in the workspace "UV".

use crate::window::*;
use edit_mesh_types::{Domain, EditMesh, EditableMesh, StoredMesh, names};
use editor::{Editor, Project};
use editor_api::egui::accesskit::Role;
use editor_api::egui::{Event, Key, Modifiers, Pos2, Rect, pos2, vec2};
use egui_kittest::kittest::Queryable;
use engine_api::ecs::Entity;
use engine_api::{Assets, Task, Tasks};
use glam::Vec2;
use mesh_tools_types::Selection;
use scene_types::Transform;
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};

const WORKSPACE: &str = "Espace de travail UV";
const PATH: &str = "models/square.mesh";

/// Four squares that fill the image, with its middle at a corner of each.
pub fn squares() -> EditMesh {
    let mut mesh = mesh_testing::grid(2);
    let places = mesh.values_mut::<Vec2>(Domain::Corner, names::UV);
    places.iter_mut().for_each(|place| *place /= 2.0);
    mesh
}

/// An editor where an object that has a mesh is selected.
///
/// # Arguments
///
/// * `project` - The project.
/// * `mesh` - The mesh.
pub fn editor_of(project: &Project, mesh: EditMesh) -> (Editor, Entity) {
    let mut editor = editor(project);
    let logic = [&uv::ENGINE_PLUGIN];
    let logic = logic.map(|plugin| (plugin.create)()).into();
    let panels = vec![(uv_editor::EDITOR_PLUGIN.create)()];
    editor.install(logic, panels).expect("the plugins start");
    let world = editor.world_mut();
    let mut assets = world.resource_mut::<Assets>().unwrap();
    assets.insert(PATH, StoredMesh(Arc::new(mesh)));
    drop(assets);
    let path = PATH.to_owned();
    let object = world
        .spawn((EditableMesh { path }, Transform::default()))
        .unwrap();
    editor.selection().select(object);
    (editor, object)
}

/// The workspace of the texture coordinates, with an object that has a mesh.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn open_mesh(mesh: EditMesh) -> Window {
    let mut window = window(editor_of(&project(), mesh).0);
    open_tab(&mut window, WORKSPACE);
    window
}

/// Where the whole image is, in a window of this size.
const IMAGE: Rect = Rect::from_min_max(pos2(30.0, 247.0), pos2(548.0, 765.0));

/// Where texture coordinates are in the window.
///
/// # Arguments
///
/// * `uv` - The texture coordinates.
fn on_screen(uv: [f32; 2]) -> Pos2 {
    IMAGE.lerp_inside(vec2(uv[0], uv[1]))
}

/// The mesh of the object.
///
/// # Arguments
///
/// * `window` - The window.
pub fn mesh(window: &Window) -> Arc<EditMesh> {
    let assets = window.state().world().resource::<Assets>().unwrap();
    assets.get::<StoredMesh>(PATH).unwrap().0.clone()
}

/// The texture coordinates of the corners of the faces.
///
/// # Arguments
///
/// * `window` - The window.
fn places(window: &Window) -> Vec<Vec2> {
    let mesh = mesh(window);
    mesh.values(Domain::Corner, names::UV).unwrap().to_vec()
}

/// The places of the corners that are selected, each once.
///
/// # Arguments
///
/// * `window` - The window.
fn selected(window: &Window) -> Vec<[f32; 2]> {
    let mesh = mesh(window);
    let selected = mesh.values::<bool>(Domain::Corner, uv_types::names::SELECTED);
    let places = places(window).into_iter().zip(selected.unwrap_or_default());
    let mut places: Vec<_> = places
        .filter_map(|(place, is_in)| is_in.then_some(place.to_array()))
        .collect();
    places.sort_by(|a, b| a.partial_cmp(b).unwrap());
    places.dedup();
    places
}

/// Drags the mouse.
///
/// # Arguments
///
/// * `window` - The window.
/// * `from` - The texture coordinates where it is pressed.
/// * `to` - Those where it is released.
fn drag(window: &mut Window, from: [f32; 2], to: [f32; 2]) {
    let [from, to] = [from, to].map(on_screen);
    window.hover_at(from);
    window.drag_at(from);
    window.run_steps(1);
    for step in 1..=4 {
        window.hover_at(from.lerp(to, step as f32 / 4.0));
        window.run_steps(1);
    }
    window.drop_at(to);
    window.run_steps(3);
}

/// Checks that places are the expected ones, or very close.
///
/// # Arguments
///
/// * `found` - The places.
/// * `expected` - The expected ones, in the same order.
fn assert_near(found: &[[f32; 2]], expected: &[[f32; 2]]) {
    let is_near = |(a, b): (&[f32; 2], &[f32; 2])| Vec2::from(*a).distance(Vec2::from(*b)) < 1e-3;
    let is_same = found.len() == expected.len() && found.iter().zip(expected).all(is_near);
    assert!(is_same, "{found:?} instead of {expected:?}");
}

/// The whole drag is one change.
#[test]
fn a_point_is_selected_then_dragged() {
    let mut window = open_mesh(squares());
    let before = places(&window);
    click_at(&mut window, on_screen([0.5, 0.5]));
    assert_eq!(selected(&window), [[0.5, 0.5]]);
    drag(&mut window, [0.5, 0.5], [0.75, 0.25]);
    assert_near(&selected(&window), &[[0.75, 0.25]]);
    undo(&mut window);
    assert_eq!(places(&window), before);
    assert_eq!(selected(&window), [[0.5, 0.5]]);
    redo(&mut window);
    assert_near(&selected(&window), &[[0.75, 0.25]]);
    no_message(&window);
}

#[test]
fn a_rectangle_selects_points_and_shift_adds_more() {
    let mut window = open_mesh(squares());
    drag(&mut window, [0.25, 0.25], [0.7, 0.7]);
    assert_eq!(selected(&window), [[0.5, 0.5]]);
    window.event(Event::ModifiersChanged(Modifiers::SHIFT));
    drag(&mut window, [0.7, 0.7], [1.01, 1.01]);
    window.event(Event::ModifiersChanged(Modifiers::NONE));
    assert_eq!(selected(&window), [[0.5, 0.5], [1.0, 1.0]]);
    no_message(&window);
}

#[test]
fn faces_and_islands_are_selected_with_a_click() {
    let mut window = open_mesh(squares());
    window.hover_at(on_screen([0.25, 0.25]));
    press(&mut window, Modifiers::NONE, Key::Num3);
    click_at(&mut window, on_screen([0.25, 0.25]));
    let face = [[0.0, 0.0], [0.0, 0.5], [0.5, 0.0], [0.5, 0.5]];
    assert_eq!(selected(&window), face);
    window.hover_at(on_screen([0.25, 0.25]));
    press(&mut window, Modifiers::NONE, Key::L);
    assert_eq!(selected(&window).len(), 9);
    press(&mut window, Modifiers::ALT, Key::A);
    assert!(selected(&window).is_empty());
    press(&mut window, Modifiers::NONE, Key::Num4);
    click_at(&mut window, on_screen([0.25, 0.25]));
    assert_eq!(selected(&window).len(), 9);
    no_message(&window);
}

#[test]
fn a_gesture_takes_a_number_and_an_axis() {
    let mut window = open_mesh(squares());
    window.hover_at(on_screen([0.6, 0.6]));
    press(&mut window, Modifiers::NONE, Key::A);
    let turned = |window: &mut Window, key, axis: Option<Key>, number: &str| {
        press(window, Modifiers::NONE, key);
        axis.into_iter()
            .for_each(|axis| press(window, Modifiers::NONE, axis));
        type_text(window, number);
        press(window, Modifiers::NONE, Key::Enter);
        selected(window)
    };
    let half = turned(&mut window, Key::S, Some(Key::X), "0.5");
    assert_near(&half[..3], &[[0.25, 0.0], [0.25, 0.5], [0.25, 1.0]]);
    let moved = turned(&mut window, Key::G, Some(Key::Y), "0.25");
    assert_near(&moved[..1], &[[0.25, 0.25]]);
    let turned = turned(&mut window, Key::R, None, "90");
    assert_near(&turned[..1], &[[0.0, 0.5]]);
    for _ in 0..3 {
        undo(&mut window);
    }
    assert_eq!(selected(&window)[0], [0.0, 0.0]);
    no_message(&window);
}

/// The model follows the gesture. Selecting is all there is to undo.
#[test]
fn escape_puts_the_points_back() {
    let mut window = open_mesh(squares());
    let before = places(&window);
    window.hover_at(on_screen([0.6, 0.6]));
    press(&mut window, Modifiers::NONE, Key::A);
    press(&mut window, Modifiers::NONE, Key::G);
    window.hover_at(on_screen([0.8, 0.9]));
    window.run_steps(2);
    assert_ne!(places(&window), before);
    press(&mut window, Modifiers::NONE, Key::Escape);
    assert_eq!(places(&window), before);
    undo(&mut window);
    assert!(selected(&window).is_empty());
    no_message(&window);
}

/// The faces that are selected on the model stay as they were.
#[test]
fn the_menu_has_what_plugins_do_to_the_faces() {
    let mut window = open_mesh(squares());
    window.get_by_role_and_label(Role::Button, "UV").click();
    window.run_steps(3);
    click(&mut window, "Image entière sur chaque face");
    finish_tasks(&mut window);
    let places = places(&window);
    let corners = [[0.0, 0.0], [0.0, 1.0], [1.0, 0.0], [1.0, 1.0]];
    for face in places.chunks(4) {
        assert!(corners.iter().all(|it| face.contains(&Vec2::from(*it))));
    }
    assert_eq!(
        Selection::of(&mesh(&window)).elements(Domain::Face).count(),
        0
    );
    no_message(&window);
}

/// Everything is selected and follows the mouse.
fn open_moving() -> (Window, Vec<Vec2>) {
    let mut window = open_mesh(squares());
    let before = places(&window);
    window.hover_at(on_screen([0.6, 0.6]));
    press(&mut window, Modifiers::NONE, Key::A);
    press(&mut window, Modifiers::NONE, Key::G);
    window.hover_at(on_screen([0.7, 0.7]));
    window.run_steps(2);
    assert_ne!(places(&window), before);
    (window, before)
}

/// The object goes away, then comes back. What is undone is the selection, then it is made again.
#[test]
fn a_gesture_that_is_interrupted_leaves_nothing() {
    let (mut window, before) = open_moving();
    press(&mut window, Modifiers::NONE, Key::Delete);
    assert_eq!(places(&window), before);
    undo(&mut window);
    assert_eq!(places(&window), before);

    let (mut window, before) = open_moving();
    undo(&mut window);
    assert_eq!(places(&window), before);
    assert!(selected(&window).is_empty());
    redo(&mut window);
    assert_eq!(places(&window), before);
    assert_eq!(selected(&window).len(), 9);

    let (mut window, before) = open_moving();
    press(&mut window, Modifiers::COMMAND, Key::PageDown);
    assert_eq!(places(&window), before);
    no_message(&window);
}

/// The view of the scene is beside the panel, and has its own keys. The next click is for the view
/// again.
#[test]
fn a_gesture_keeps_the_mouse_and_the_keys() {
    let (mut window, before) = open_moving();
    let object = window.state_mut().selection().main();
    let outside = pos2(840.0, 420.0);
    window.hover_at(outside);
    window.run_steps(2);
    press(&mut window, Modifiers::NONE, Key::Num2);
    let menu = window.get_by_role_and_label(Role::ComboBox, "Mode de rendu");
    assert_eq!(menu.value().unwrap(), "Éclairé");
    click_at(&mut window, outside);
    assert_ne!(places(&window), before);
    assert_eq!(window.state_mut().selection().main(), object);
    click_at(&mut window, outside);
    assert_ne!(window.state_mut().selection().main(), object);
    no_message(&window);
}

#[test]
fn a_mesh_without_faces_can_be_shown() {
    let positions = vec![glam::Vec3::ZERO];
    let mut empty = EditMesh::new(positions, &[], &[]).unwrap();
    empty
        .set_values::<i32>(Domain::Face, names::MATERIAL, Vec::new())
        .unwrap();
    let mut window = open_mesh(empty);
    window.run_steps(2);
    no_message(&window);
}

#[test]
fn selecting_everything_twice_is_a_single_change() {
    let mut window = open_mesh(squares());
    window.hover_at(on_screen([0.6, 0.6]));
    press(&mut window, Modifiers::NONE, Key::A);
    press(&mut window, Modifiers::NONE, Key::A);
    press(&mut window, Modifiers::NONE, Key::L);
    undo(&mut window);
    assert!(selected(&window).is_empty());
}

/// The operation of the panel can be adjusted beside it, as those of the view.
#[test]
fn the_settings_of_an_operation_of_the_panel_can_be_changed() {
    let mut window = open_mesh(squares());
    click(&mut window, "UV");
    click(&mut window, "Ranger les îlots");
    finish_tasks(&mut window);
    let packed = places(&window);
    write_number(&mut window, "Marge", "0,15");
    finish_tasks(&mut window);
    let spread = places(&window);
    assert_ne!(spread, packed);
    let bounds = |places: &[Vec2]| {
        let [low, high] = [Vec2::min, Vec2::max].map(|it| places.iter().copied().reduce(it));
        (high.unwrap() - low.unwrap()).max_element()
    };
    assert!(bounds(&spread) < bounds(&packed));
    let selected = Selection::of(&mesh(&window));
    assert_eq!(selected.elements(Domain::Face).count(), 0);
    undo(&mut window);
    assert_eq!(places(&window), packed);
    no_message(&window);
}

/// Dragging a number does the operation many times, but there is a single change to undo.
#[test]
fn a_setting_that_is_dragged_is_one_change() {
    let mut window = open_mesh(squares());
    click(&mut window, "UV");
    click(&mut window, "Ranger les îlots");
    finish_tasks(&mut window);
    write_number(&mut window, "Marge", "0,02");
    finish_tasks(&mut window);
    let packed = places(&window);
    drag_number(&mut window, "0.020");
    finish_tasks(&mut window);
    assert_ne!(places(&window), packed);
    undo(&mut window);
    assert_eq!(places(&window), packed);
    no_message(&window);
}

/// What keeps threads busy until it is dropped. Without its task, one could never begin.
type Blocked = Vec<(Sender<()>, Task<bool>)>;

/// Keeps every thread of the background busy until the result is dropped.
///
/// # Arguments
///
/// * `window` - The editor.
fn block_tasks(window: &Window) -> Blocked {
    let tasks = window.state().world().resource::<Tasks>().unwrap().clone();
    let block = |_| {
        let (sender, receiver) = channel::<()>();
        let task = tasks.start(move || receiver.recv().is_err());
        (sender, task)
    };
    (0..16).map(block).collect()
}

/// Starts to put the whole image on each face, which cannot end before the result is dropped.
///
/// # Arguments
///
/// * `window` - The editor.
fn start_operation(window: &mut Window) -> Blocked {
    let blocked = block_tasks(window);
    window.get_by_role_and_label(Role::Button, "UV").click();
    window.run_steps(3);
    click(window, "Image entière sur chaque face");
    blocked
}

#[test]
fn an_operation_that_ends_during_the_game_can_be_undone() {
    let mut window = open_mesh(squares());
    let before = places(&window);
    drop(start_operation(&mut window));
    click(&mut window, "Lancer");
    finish_tasks(&mut window);
    click(&mut window, "Arrêter");
    finish_tasks(&mut window);
    assert_ne!(places(&window), before);
    undo(&mut window);
    assert_eq!(places(&window), before);
    no_message(&window);
}

#[test]
fn an_operation_goes_on_whatever_is_selected() {
    let mut window = open_mesh(squares());
    let before = places(&window);
    let blocked = start_operation(&mut window);
    window.state_mut().selection().clear();
    window.run_steps(2);
    drop(blocked);
    finish_tasks(&mut window);
    assert_ne!(places(&window), before);
    no_message(&window);
}

#[test]
fn a_key_is_not_lost_when_an_operation_ends() {
    let mut window = open_mesh(squares());
    window.hover_at(on_screen([0.6, 0.6]));
    press(&mut window, Modifiers::NONE, Key::A);
    let before = places(&window);
    let blocked = start_operation(&mut window);
    window.hover_at(on_screen([0.6, 0.6]));
    window.run_steps(2);
    drop(blocked);
    let tasks = window.state().world().resource::<Tasks>().unwrap().clone();
    tasks.wait();
    let key = |pressed| Event::Key {
        key: Key::G,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    window.input_mut().events.push(key(true));
    window.run_steps(1);
    window.event(key(false));
    window.hover_at(on_screen([0.7, 0.7]));
    window.run_steps(2);
    assert_near(&selected(&window)[..1], &[[0.1, 0.1]]);
    press(&mut window, Modifiers::NONE, Key::Escape);
    finish_tasks(&mut window);
    assert_ne!(places(&window), before);
    undo(&mut window);
    assert_eq!(places(&window), before);
    no_message(&window);
}

#[test]
fn an_operation_waits_for_the_end_of_a_gesture() {
    let mut window = open_mesh(squares());
    window.hover_at(on_screen([0.6, 0.6]));
    press(&mut window, Modifiers::NONE, Key::A);
    let before = places(&window);
    let blocked = start_operation(&mut window);
    window.hover_at(on_screen([0.6, 0.6]));
    press(&mut window, Modifiers::NONE, Key::G);
    window.hover_at(on_screen([0.7, 0.7]));
    window.run_steps(2);
    drop(blocked);
    finish_tasks(&mut window);
    assert_near(&selected(&window)[..1], &[[0.1, 0.1]]);
    press(&mut window, Modifiers::NONE, Key::Escape);
    finish_tasks(&mut window);
    assert_ne!(places(&window), before);
    undo(&mut window);
    assert_eq!(places(&window), before);
    no_message(&window);
}

/// The tools of the workspace "Modeling" are in this one too.
#[test]
fn faces_are_chosen_in_the_view_then_unfolded_from_there() {
    let mut window = open_mesh(mesh_testing::cube());
    window.hover_at(pos2(840.0, 420.0));
    press(&mut window, Modifiers::NONE, Key::Tab);
    press(&mut window, Modifiers::NONE, Key::A);
    assert_eq!(
        Selection::of(&mesh(&window)).elements(Domain::Face).count(),
        6
    );
    press(&mut window, Modifiers::NONE, Key::U);
    click(&mut window, "Découper et projeter");
    finish_tasks(&mut window);
    let places = places(&window);
    assert!(places.iter().any(|place| place.length() > 0.1));
    let is_inside = |place: &Vec2| place.min_element() >= 0.0 && place.max_element() <= 1.0;
    assert!(places.iter().all(is_inside));
    no_message(&window);
}

/// The view has the tools of the workspace "Modeling" there, and thus what hides the things that they draw.
#[test]
fn what_is_seen_of_the_mesh_is_chosen_there_too() {
    let mut window = open_mesh(squares());
    let is_there = |window: &Window| {
        let button = window.query_by_role_and_label(Role::ComboBox, "Affichage");
        button.is_some()
    };
    assert!(is_there(&window));
    open_tab(&mut window, "Espace de travail Scène");
    assert!(!is_there(&window));
}
