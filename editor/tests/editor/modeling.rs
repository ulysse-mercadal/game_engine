//! Meshes made in the workspace "Modeling".

use crate::assistant::{Session, run};
use crate::choose;
use crate::scenes::Copy;
use crate::window::*;
use edit_mesh_types::{Domain, EditMesh, EditableMesh, ReplaceMesh, StoredMesh, Topology};
use editor_api::egui::accesskit::{Role, Toggled};
use editor_api::egui::util::IdTypeMap;
use editor_api::egui::{
    Event, Id, Key, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, TouchPhase,
    Vec2, ViewportCommand, pos2, vec2,
};
use editor_api::{EditorPlugin, EditorRegistrar, KeypadKey, WorldView};
use egui_kittest::Node;
use egui_kittest::kittest::{NodeT, Queryable};
use engine_api::ecs::{ChildOf, Entity};
use engine_api::{Assets, Command, Manifest, Task, Tasks};
use glam::{Mat3, Quat, Vec3};
use image::Rgba;
use measure_tool_editor::Rulers;
use mesh_tools_types::{Selection, active};
use modeling_editor_types::{
    AddMesh, Cursor, HeldTool, KeptSettings, LastOperation, MenuAction, MenuActions, ModifierLook,
    ModifierLooks, WorkOn, menus,
};
use modeling_types::{
    MeshInEdit, ModifiedMeshes, ReadyFile, ReadyKey, Recipe, StackedModifier, describe,
    modifiers_of, ready_path,
};
use notes_types::Notes;
use scene_editor_types::{ToolSettings, ViewMarks};
use scene_types::{DrawnMeshes, GlobalTransform, Hidden, Mesh, MeshInstance, Name, Transform};
use serde_json::json;
use std::f32::consts::FRAC_PI_2;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const MODELING: &str = "Modélisation";
/// Over the view, away from what is drawn over the image.
pub const OVER: Pos2 = pos2(700.0, 420.0);
/// The closest corner of a cube that is looked at.
const CORNER: Pos2 = pos2(780.0, 382.0);
/// The middle of this cube.
pub const CENTER: Pos2 = pos2(695.0, 506.0);

/// The lines of the list of the tools that open another list, with the tools behind each one.
const FAMILIES: [(&str, &[&str]); 12] = [
    ("Sélection", &["Au clic", "Boîte", "Cercle", "Lasso"]),
    ("Taille", &["Redimensionner", "Cage de taille"]),
    ("Extrusion", &["Extruder"]),
    ("Biseau", &["Biseauter"]),
    ("Boucle", &["Boucle", "Border"]),
    ("Découpe", &["Couteau", "Couper en deux"]),
    ("Déchirure", &["Déchirer", "Prolonger"]),
    ("Surface", &["Lisser", "Bousculer"]),
    ("Glissement", &["Glisser arêtes", "Glisser points"]),
    ("Volume", &["Selon normales", "Pousser ou tirer"]),
    ("Forme", &["Cisailler", "En sphère"]),
    (
        "Notes",
        &["Note libre", "Note droite", "Note polygone", "Gommer"],
    ),
];

/// Clicks on a button, or on a tool. The one behind another line is taken from its list.
///
/// # Arguments
///
/// * `window` - The window.
/// * `label` - What it says.
pub fn click(window: &mut Window, label: &str) {
    const LONGEST: usize = 60;
    if label == "Mesurer" {
        window
            .get_by_role_and_label(Role::Button, label)
            .scroll_to_me();
        window.run_steps(3);
    }
    let family = FAMILIES.iter().find(|(_, tools)| tools.contains(&label));
    let line = |window: &Window, name| {
        let lines = window.query_all_by_role_and_label(Role::ComboBox, name);
        let line = lines.min_by(|a, b| a.rect().left().total_cmp(&b.rect().left()));
        line.map(|line| {
            line.scroll_to_me();
            line.rect().center()
        })
    };
    let family = family.map(|(name, _)| *name);
    if let Some(name) = family.filter(|_| !is_shown(window, label)) {
        line(window, name);
        window.run_steps(3);
        let line = line(window, name).expect("the list of the tools is open");
        window.hover_at(line);
        let mut steps = 0..LONGEST;
        while !is_shown(window, label) && steps.next().is_some() {
            window.run_steps(1);
        }
        if !is_shown(window, label) {
            return click_at(window, line);
        }
    }
    crate::window::click(window, label);
}

/// Chooses something in a window of the toolbar, then closes it.
///
/// # Arguments
///
/// * `window` - The window.
/// * `button` - The name of the option.
/// * `role` - Whether there can be several choices.
/// * `choice` - What to choose.
fn choose_above(window: &mut Window, button: &str, role: Role, choice: &str) {
    let place = |window: &Window| {
        let button = window.get_by_role_and_label(Role::ComboBox, button);
        button.scroll_to_me();
        button.rect().center()
    };
    place(window);
    window.run_steps(20);
    click_at(window, place(window));
    let below = place(window);
    let far = |line: &Node| line.rect().center().distance(below);
    let lines = window.get_all_by_role_and_label(role, choice);
    let line = lines.min_by(|a, b| far(a).total_cmp(&far(b)));
    line.expect("the list has it").click();
    window.run_steps(3);
    window.key_press(Key::Escape);
    window.run_steps(3);
}

/// A line of a list. The hierarchy, at the right of the window, can have an object with the same name.
///
/// # Arguments
///
/// * `window` - The window.
/// * `name` - What the user reads.
fn beside_the_hierarchy<'a>(window: &'a Window, name: &'a str) -> Node<'a> {
    let mut lines = window.get_all_by_role_and_label(Role::Button, name);
    let line = lines.find(|line| line.rect().right() < 1120.0);
    line.expect("the list has the line")
}

/// Hides the example of the tool that is held, which is over the view.
///
/// # Arguments
///
/// * `window` - The window.
fn hide_example(window: &mut Window) {
    if is_shown(window, HIDE_EXAMPLE) {
        click(window, HIDE_EXAMPLE);
    }
}

/// Opens the editor in the workspace for modeling, with the mouse over the view.
pub fn open_modeling() -> Window {
    let mut window = open();
    open_workspace(&mut window, MODELING);
    window.hover_at(OVER);
    window.run_steps(2);
    window
}

/// A new cube of a meter at the origin, whose mesh is edited. It is drawn first: the view goes
/// around what is drawn.
pub fn edit_cube() -> Window {
    let mut window = open_modeling();
    add_cube_to_edit(&mut window);
    window
}

/// The same in a window that is open.
///
/// # Arguments
///
/// * `window` - The window, with the workspace of modeling.
fn add_cube_to_edit(window: &mut Window) {
    window.hover_at(OVER);
    window.run_steps(2);
    press(window, Modifiers::SHIFT, Key::A);
    click(window, "Cube");
    wait(window);
    window.hover_at(OVER);
    press_keypad(window, Modifiers::NONE, KeypadKey::Point);
    press(window, Modifiers::NONE, Key::Tab);
}

/// The last selected object.
///
/// # Arguments
///
/// * `window` - The window.
pub fn main_object(window: &mut Window) -> Entity {
    window
        .state_mut()
        .selection()
        .main()
        .expect("it is selected")
}

/// The mesh of the selected object.
///
/// # Arguments
///
/// * `window` - The window.
pub fn mesh(window: &mut Window) -> Arc<EditMesh> {
    let object = main_object(window);
    let world = window.state().world();
    let path = world.get::<EditableMesh>(object).unwrap().path.clone();
    let assets = world.resource::<Assets>().unwrap();
    assets.get::<StoredMesh>(&path).unwrap().0.clone()
}

/// How many vertices, edges and faces the mesh has.
///
/// # Arguments
///
/// * `window` - The window.
pub fn counts(window: &mut Window) -> [usize; 3] {
    let mesh = mesh(window);
    [Domain::Vertex, Domain::Edge, Domain::Face].map(|domain| mesh.count(domain))
}

/// How many parts of the mesh are selected.
///
/// # Arguments
///
/// * `window` - The window.
/// * `domain` - The kind of parts.
fn selected(window: &mut Window, domain: Domain) -> usize {
    let mesh = mesh(window);
    Selection::of(&mesh).elements(domain).count()
}

/// The lowest and the highest corners of the box around a mesh.
///
/// # Arguments
///
/// * `mesh` - The mesh.
pub fn bounds(mesh: &EditMesh) -> [Vec3; 2] {
    let points = mesh.positions().iter().copied();
    [
        points.clone().reduce(Vec3::min).unwrap(),
        points.reduce(Vec3::max).unwrap(),
    ]
}

/// Drags the mouse.
///
/// # Arguments
///
/// * `window` - The window.
/// * `from` - Where it is pressed.
/// * `moved` - How far it goes.
pub fn drag(window: &mut Window, from: Pos2, moved: Vec2) {
    window.hover_at(from);
    window.run_steps(1);
    window.drag_at(from);
    window.run_steps(1);
    for step in 1..=5 {
        window.hover_at(from + moved * step as f32 / 5.0);
        window.run_steps(1);
    }
    window.drop_at(from + moved);
    window.run_steps(3);
}

/// The same as [`drag`], with a key that is pressed on the way.
///
/// # Arguments
///
/// * `window` - The window.
/// * `from` - Where the button is pressed.
/// * `moved` - How far the mouse goes.
/// * `key` - The key.
fn drag_holding(window: &mut Window, from: Pos2, moved: Vec2, key: Option<Key>) {
    window.hover_at(from);
    window.run_steps(1);
    window.drag_at(from);
    window.run_steps(1);
    window.hover_at(from + moved * 0.5);
    window.run_steps(1);
    if let Some(key) = key {
        press(window, Modifiers::NONE, key);
    }
    window.hover_at(from + moved);
    window.run_steps(1);
    window.drop_at(from + moved);
    window.run_steps(3);
}

/// Clicks while some keys are held.
///
/// # Arguments
///
/// * `window` - The window.
/// * `position` - Where to click.
/// * `modifiers` - The keys.
fn click_with(window: &mut Window, position: Pos2, modifiers: Modifiers) {
    window.event(editor_api::egui::Event::ModifiersChanged(modifiers));
    window.hover_at(position);
    window.run_steps(1);
    for pressed in [true, false] {
        window.event(editor_api::egui::Event::PointerButton {
            pos: position,
            button: PointerButton::Primary,
            pressed,
            modifiers,
        });
    }
    window.run_steps(1);
    window.event(editor_api::egui::Event::ModifiersChanged(Modifiers::NONE));
    window.run_steps(3);
}

/// Lets what is computed in the background end.
///
/// # Arguments
///
/// * `window` - The window.
pub fn wait(window: &mut Window) {
    for _ in 0..3 {
        window.run_steps(1);
        window.state().world().resource::<Tasks>().unwrap().wait();
    }
    window.run_steps(2);
}

#[test]
fn a_shape_is_added_then_moved_with_the_keys_of_a_mesh_editor() {
    let mut window = edit_cube();
    assert_eq!(counts(&mut window), [8, 12, 6]);
    let before = bounds(&mesh(&mut window));
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::A);
    press(&mut window, Modifiers::NONE, Key::G);
    press(&mut window, Modifiers::NONE, Key::X);
    press(&mut window, Modifiers::NONE, Key::Num3);
    press(&mut window, Modifiers::NONE, Key::Enter);
    let after = bounds(&mesh(&mut window));
    assert_eq!(after, before.map(|corner| corner + Vec3::X * 3.0));
    undo(&mut window);
    assert_eq!(bounds(&mesh(&mut window)), before);
    redo(&mut window);
    assert_eq!(bounds(&mesh(&mut window)), after);
    no_message(&window);
}

/// Nothing is undone in the middle of it.
///
/// The click that gives up does not open a menu.
#[test]
fn escape_and_the_right_button_take_everything_back() {
    let mut window = edit_cube();
    press(&mut window, Modifiers::NONE, Key::A);
    let before = mesh(&mut window);
    press(&mut window, Modifiers::NONE, Key::S);
    window.hover_at(OVER + vec2(80.0, 30.0));
    window.run_steps(2);
    assert_ne!(bounds(&mesh(&mut window)), bounds(&before));
    undo(&mut window);
    press(&mut window, Modifiers::NONE, Key::Escape);
    assert!(Arc::ptr_eq(&mesh(&mut window), &before));

    press(&mut window, Modifiers::NONE, Key::R);
    window.hover_at(OVER + vec2(-80.0, 90.0));
    window.run_steps(2);
    assert_ne!(bounds(&mesh(&mut window)), bounds(&before));
    let place = OVER + vec2(-80.0, 90.0);
    window.event(egui_button(place, PointerButton::Secondary, true));
    window.run_steps(1);
    window.event(egui_button(place, PointerButton::Secondary, false));
    window.run_steps(3);
    assert!(Arc::ptr_eq(&mesh(&mut window), &before));
    assert!(window.query_by_label("Biseauter les sommets").is_none());
}

/// The new motion starts from where the vertices were before the first one, and keeps its axis.
#[test]
fn a_key_turns_a_motion_into_another_one() {
    let mut window = edit_cube();
    press(&mut window, Modifiers::NONE, Key::A);
    let before = mesh(&mut window);
    press(&mut window, Modifiers::NONE, Key::G);
    press(&mut window, Modifiers::NONE, Key::X);
    window.hover_at(OVER + vec2(80.0, 30.0));
    window.run_steps(2);
    for key in [Key::R, Key::S, Key::Num2, Key::Enter] {
        press(&mut window, Modifiers::NONE, key);
    }
    let [low, high] = bounds(&mesh(&mut window));
    assert!(high.distance(Vec3::new(1.0, 0.5, 0.5)) < 1e-4, "{high}");
    assert!(low.distance(-high) < 1e-4, "{low}");
    undo(&mut window);
    assert!(Arc::ptr_eq(&mesh(&mut window), &before));
}

#[test]
fn a_key_turns_the_motion_of_an_object_into_another_one() {
    let mut window = edit_cube();
    press(&mut window, Modifiers::NONE, Key::Tab);
    let object = main_object(&mut window);
    press(&mut window, Modifiers::NONE, Key::G);
    window.hover_at(OVER + vec2(80.0, 30.0));
    window.run_steps(2);
    for key in [Key::S, Key::Num2, Key::Enter] {
        press(&mut window, Modifiers::NONE, key);
    }
    let place = *window.state().world().get::<Transform>(object).unwrap();
    assert_eq!(place.translation, Vec3::ZERO);
    assert!(place.scale.distance(Vec3::splat(2.0)) < 1e-4, "{place:?}");
}

/// What the operation made stays, and a key then moves it otherwise.
#[test]
fn giving_up_an_extrusion_leaves_what_it_made() {
    for (keys, size) in [
        (&[Key::Escape][..], 1.0),
        (&[Key::S, Key::Num2, Key::Enter], 2.0),
    ] {
        let mut window = select_front();
        window.hover_at(OVER);
        press(&mut window, Modifiers::NONE, Key::E);
        window.hover_at(OVER + vec2(60.0, 40.0));
        window.run_steps(2);
        for key in keys {
            press(&mut window, Modifiers::NONE, *key);
        }
        wait(&mut window);
        assert_eq!(counts(&mut window), [12, 20, 10], "{keys:?}");
        let mesh = mesh(&mut window);
        assert_eq!(bounds(&mesh).map(|corner| corner.z), [-0.5, 0.5]);
        let places = Selection::of(&mesh);
        let places = places.elements(Domain::Vertex);
        let widest = places.map(|it| mesh.positions()[it as usize].x * 2.0);
        let widest = widest.fold(0.0, f32::max);
        assert!((widest - size).abs() < 1e-4, "{widest} instead of {size}");
    }
}

/// The view does not turn, and the axis is the one that the mouse follows.
#[test]
fn the_middle_button_holds_a_motion_to_an_axis() {
    let mut window = edit_cube();
    press(&mut window, Modifiers::NONE, Key::A);
    press(&mut window, Modifiers::NONE, Key::G);
    let place = OVER + vec2(5.0, -90.0);
    window.hover_at(place);
    window.event(egui_button(place, PointerButton::Middle, true));
    window.run_steps(2);
    window.event(egui_button(place, PointerButton::Middle, false));
    window.hover_at(place + vec2(40.0, 0.0));
    window.run_steps(2);
    press(&mut window, Modifiers::NONE, Key::Enter);
    let [low, _] = bounds(&mesh(&mut window));
    assert!(low.y > -0.4, "{low}");
    assert_eq!([low.x, low.z], [-0.5; 2]);
}

/// A button of the mouse that is pressed or released.
///
/// # Arguments
///
/// * `pos` - Where the mouse is.
/// * `button` - The button of the mouse.
/// * `pressed` - Whether it is pressed.
fn egui_button(pos: Pos2, button: PointerButton, pressed: bool) -> editor_api::egui::Event {
    editor_api::egui::Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// A click accepts too, and selects nothing else. The settings are still there to be
/// changed.
#[test]
fn faces_are_clicked_then_extruded() {
    let mut window = edit_cube();
    press(&mut window, Modifiers::NONE, Key::Num3);
    let center = window.get_by_role_and_label(Role::Tab, "Scène").rect();
    let center = pos2(center.left() + 395.0, OVER.y);
    click_at(&mut window, center);
    assert_eq!(selected(&mut window, Domain::Face), 1);
    window.hover_at(center);
    press(&mut window, Modifiers::NONE, Key::E);
    press(&mut window, Modifiers::NONE, Key::Num1);
    click_at(&mut window, center);
    assert_eq!(counts(&mut window), [12, 20, 10]);
    assert_eq!(selected(&mut window, Domain::Face), 1);
    let [low, high] = bounds(&mesh(&mut window));
    assert!(((high - low).element_sum() - 4.0).abs() < 1e-4);
    let last = window.state_mut().session().get::<LastOperation>();
    assert_eq!(last.unwrap().label, "Extrude");
    click_at(&mut window, pos2(320.0, 300.0));
    assert_eq!(selected(&mut window, Domain::Face), 0);
    no_message(&window);
}

/// The three faces that are seen touch each other at the closest corner.
#[test]
fn the_selection_goes_on_from_the_last_element() {
    let mut window = edit_cube();
    press(&mut window, Modifiers::NONE, Key::Num3);
    click_at(&mut window, CORNER + vec2(-60.0, 40.0));
    let above = CORNER - vec2(0.0, 30.0);
    click_with(&mut window, above, Modifiers::COMMAND);
    wait(&mut window);
    assert_eq!(selected(&mut window, Domain::Face), 2);
    let last = active(&mesh(&mut window), Domain::Face).unwrap();
    assert_eq!(mesh(&mut window).face_normal(last), Vec3::Y);
    let keys = Modifiers::COMMAND | Modifiers::SHIFT;
    press(&mut window, keys, Key::Minus);
    assert_eq!(selected(&mut window, Domain::Face), 1);
    window.hover_at(OVER);
    press(&mut window, Modifiers::SHIFT, Key::G);
    click(&mut window, "Aire");
    assert_eq!(selected(&mut window, Domain::Face), 6);
    press(&mut window, Modifiers::ALT, Key::A);
    click(&mut window, "Sélection");
    click(&mut window, "Par nature");
    click(&mut window, "Arêtes vives");
    assert_eq!(selected(&mut window, Domain::Edge), 12);
    window.hover_at(OVER);
    press(&mut window, Modifiers::ALT, Key::A);
    click_at(&mut window, CORNER + vec2(0.0, 40.0));
    assert_eq!(
        selected(&mut window, Domain::Edge),
        1,
        "edges are selected now"
    );
    no_message(&window);
}

/// Selects two faces that touch each other, then goes to the next one and back with Alt.
///
/// # Arguments
///
/// * `key` - What the system says of the key that writes a plus.
/// * `modifiers` - What is held with it.
fn go_to_the_next_with(key: Key, modifiers: Modifiers) {
    let mut window = edit_cube();
    press(&mut window, Modifiers::NONE, Key::Num3);
    click_at(&mut window, CORNER + vec2(-60.0, 40.0));
    click_with(&mut window, CORNER - vec2(0.0, 30.0), Modifiers::COMMAND);
    wait(&mut window);
    assert_eq!(selected(&mut window, Domain::Face), 2);
    for pressed in [true, false] {
        window.event_modifiers(
            Event::Key {
                key,
                physical_key: Some(Key::Equals),
                pressed,
                repeat: false,
                modifiers,
            },
            modifiers,
        );
    }
    window.run_steps(3);
    wait(&mut window);
    assert_eq!(selected(&mut window, Domain::Face), 3);
    press(&mut window, Modifiers::ALT, Key::Minus);
    assert_eq!(selected(&mut window, Domain::Face), 2);
    no_message(&window);
}

/// Most keyboards write a plus with Shift.
#[test]
fn the_plus_of_a_keyboard_goes_to_the_next_element() {
    go_to_the_next_with(Key::Plus, Modifiers::ALT | Modifiers::SHIFT);
}

/// On macOS, Option writes another sign, so only the place of the key is known.
#[test]
fn the_plus_that_option_replaces_goes_to_the_next_element() {
    go_to_the_next_with(Key::Equals, Modifiers::ALT | Modifiers::SHIFT);
    go_to_the_next_with(Key::Equals, Modifiers::ALT);
}

#[test]
fn a_box_selects_what_is_seen_or_everything() {
    let mut window = edit_cube();
    press(&mut window, Modifiers::ALT, Key::A);
    assert_eq!(selected(&mut window, Domain::Vertex), 0);
    let (from, moved) = (pos2(300.0, 220.0), vec2(800.0, 662.0));
    drag(&mut window, from, moved);
    let seen = selected(&mut window, Domain::Vertex);
    assert!((4..8).contains(&seen), "{seen}");
    click(&mut window, "Voir à travers");
    drag(&mut window, from, moved);
    assert_eq!(selected(&mut window, Domain::Vertex), 8);
    undo(&mut window);
    assert_eq!(selected(&mut window, Domain::Vertex), seen);
}

#[test]
fn a_lasso_adds_or_removes_without_moving_the_view() {
    let mut window = edit_cube();
    press(&mut window, Modifiers::ALT, Key::A);
    let around = [
        pos2(300.0, 240.0),
        pos2(1080.0, 240.0),
        pos2(1080.0, 860.0),
        pos2(300.0, 860.0),
    ];
    lasso(&mut window, Modifiers::COMMAND, &around);
    let seen = selected(&mut window, Domain::Vertex);
    assert!((4..8).contains(&seen), "{seen}");
    let corner = [
        vec2(-15.0, -15.0),
        vec2(15.0, -15.0),
        vec2(15.0, 15.0),
        vec2(-15.0, 15.0),
    ];
    let corner = corner.map(|moved| CORNER + moved);
    lasso(&mut window, Modifiers::COMMAND | Modifiers::SHIFT, &corner);
    assert_eq!(selected(&mut window, Domain::Vertex), seen - 1);
    undo(&mut window);
    assert_eq!(selected(&mut window, Domain::Vertex), seen);
    no_message(&window);
}

/// Drags the right button along a line.
///
/// # Arguments
///
/// * `window` - The one of the editor.
/// * `modifiers` - The keys that are held.
/// * `line` - Where the mouse goes.
fn lasso(window: &mut Window, modifiers: Modifiers, line: &[Pos2]) {
    let button = |pos, pressed| editor_api::egui::Event::PointerButton {
        pos,
        button: PointerButton::Secondary,
        pressed,
        modifiers,
    };
    window.event(editor_api::egui::Event::ModifiersChanged(modifiers));
    window.hover_at(line[0]);
    window.run_steps(1);
    window.event(button(line[0], true));
    window.run_steps(1);
    for point in line {
        window.hover_at(*point);
        window.run_steps(1);
    }
    window.event(button(line[line.len() - 1], false));
    window.run_steps(1);
    window.event(editor_api::egui::Event::ModifiersChanged(Modifiers::NONE));
    window.run_steps(3);
}

/// The cut is only shown until it is accepted with Enter, then a second Enter accepts where
/// it slides. The middle of a face is far from every edge, so the mouse goes to the side
/// until the cut is shown.
#[test]
fn a_loop_is_cut_under_the_mouse_then_slides() {
    let mut window = edit_cube();
    press(&mut window, Modifiers::COMMAND, Key::R);
    window.hover_at(OVER + vec2(3.0, 0.0));
    window.run_steps(2);
    let shown = counts(&mut window);
    window.hover_at(OVER);
    if shown != [12, 20, 10] {
        for step in 1..12 {
            window.hover_at(OVER + vec2(step as f32 * 15.0, 0.0));
            window.run_steps(2);
            if counts(&mut window) == [12, 20, 10] {
                break;
            }
        }
    }
    assert_eq!(counts(&mut window), [12, 20, 10]);
    press(&mut window, Modifiers::NONE, Key::Enter);
    press(&mut window, Modifiers::NONE, Key::Enter);
    assert_eq!(counts(&mut window), [12, 20, 10]);
    undo(&mut window);
    assert_eq!(counts(&mut window), [8, 12, 6]);
    no_message(&window);
}

/// The shape that was just added is the last operation.
#[test]
fn the_settings_of_the_last_operation_do_it_again() {
    let mut window = edit_cube();
    write_number(&mut window, "Taille", "6");
    finish_tasks(&mut window);
    let [low, high] = bounds(&mesh(&mut window));
    assert_eq!(high - low, Vec3::splat(6.0));
    undo(&mut window);
    let [low, high] = bounds(&mesh(&mut window));
    assert_eq!(high - low, Vec3::ONE);
    no_message(&window);
}

/// Keeps the background busy until the switch that it returns is on. The tasks have to be kept until then.
///
/// # Arguments
///
/// * `window` - The editor.
fn block_tasks(window: &Window) -> (Arc<AtomicBool>, Vec<Task<()>>) {
    let tasks = window.state().world().resource::<Tasks>();
    let tasks = tasks.unwrap().clone();
    let is_free = Arc::new(AtomicBool::new(false));
    let blocked = (0..8).map(|_| {
        let is_free = is_free.clone();
        tasks.start(move || {
            while !is_free.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(1));
            }
        })
    });
    let blocked = blocked.collect();
    (is_free, blocked)
}

/// The result comes once the user already did something else.
#[test]
fn a_late_result_does_not_replace_another_mesh() {
    let mut window = edit_cube();
    let (is_free, _blocked) = block_tasks(&window);
    write_number(&mut window, "Taille", "6");
    assert_eq!(counts(&mut window), [8, 12, 6]);
    press(&mut window, Modifiers::NONE, Key::Tab);
    press(&mut window, Modifiers::SHIFT, Key::A);
    click(&mut window, "Plan");
    let plane = counts(&mut window);
    is_free.store(true, Ordering::Relaxed);
    finish_tasks(&mut window);
    assert_eq!(counts(&mut window), plane);
}

/// Adds a modifier that makes something new, from the menu of the panel.
///
/// # Arguments
///
/// * `window` - The editor.
/// * `name` - The name of the modifier.
fn add_modifier(window: &mut Window, name: &str) {
    open_tab(window, "Modificateurs");
    for entry in ["Ajouter un modificateur", "Génération", name] {
        click(window, entry);
    }
}

/// The mesh that is edited stays the same until a modifier is applied.
#[test]
fn modifiers_are_stacked_then_applied() {
    let mut window = edit_cube();
    let object = main_object(&mut window);
    let drawn = |window: &mut Window| {
        wait(window);
        let modified = window.state().world().resource::<ModifiedMeshes>().unwrap();
        modified.0[&object].mesh.count(Domain::Face)
    };
    assert_eq!(drawn(&mut window), 6);
    for name in ["Subdivision", "Répétition"] {
        add_modifier(&mut window, name);
        assert_eq!(main_object(&mut window), object);
    }
    let subdivided = drawn(&mut window);
    assert_eq!(subdivided, 48);
    assert_eq!(counts(&mut window), [8, 12, 6]);
    let modifiers = |window: &Window| {
        let world = window.state().world();
        let modifiers = world.query::<(Entity, &StackedModifier, &ChildOf)>();
        modifiers.iter().count()
    };
    assert_eq!(modifiers(&window), 2);
    click(&mut window, "Options : Subdivision");
    click(&mut window, "Appliquer");
    assert_eq!(modifiers(&window), 1);
    assert_eq!(counts(&mut window)[2], 24);
    assert_eq!(drawn(&mut window), 48);
    undo(&mut window);
    assert_eq!(modifiers(&window), 2);
    assert_eq!(counts(&mut window)[2], 6);
    no_message(&window);
}

#[test]
fn objects_follow_the_same_keys() {
    let mut window = open_modeling();
    press(&mut window, Modifiers::SHIFT, Key::A);
    click(&mut window, "Cube");
    let object = main_object(&mut window);
    window.hover_at(OVER);
    for key in [Key::G, Key::Y, Key::Num2, Key::Enter] {
        press(&mut window, Modifiers::NONE, key);
    }
    let place = |window: &Window, object| {
        let world = window.state().world();
        world.get::<Transform>(object).unwrap().translation
    };
    assert_eq!(place(&window, object), Vec3::Y * 2.0);
    press(&mut window, Modifiers::SHIFT, Key::D);
    let copy = main_object(&mut window);
    assert_ne!(copy, object);
    for key in [Key::X, Key::Num4, Key::Enter] {
        press(&mut window, Modifiers::NONE, key);
    }
    assert_eq!(place(&window, copy), Vec3::new(4.0, 2.0, 0.0));
    assert_eq!(place(&window, object), Vec3::Y * 2.0);
    press(&mut window, Modifiers::NONE, Key::X);
    assert!(!window.state().world().is_alive(copy));
    no_message(&window);
}

#[test]
fn the_mesh_of_a_model_becomes_editable_and_is_saved() {
    let copy = Copy::new();
    let mut window = copy.open();
    let object = {
        let objects = window.state().world().query::<(Entity, &MeshInstance)>();
        objects.iter().next().expect("the model has objects").0
    };
    window.state_mut().selection().select(object);
    open_workspace(&mut window, MODELING);
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::Tab);
    let edited = mesh(&mut window);
    assert!(edited.count(Domain::Face) > 0);
    assert!(!edited.materials().is_empty());
    let world = window.state().world();
    assert!(world.get::<MeshInstance>(object).is_none());
    let path = world.get::<EditableMesh>(object).unwrap().path.clone();
    press(&mut window, Modifiers::COMMAND, Key::S);
    let file = std::fs::read(copy.0.path().join(&path)).expect("the mesh is saved");
    assert_eq!(EditMesh::from_bytes(&file).unwrap(), *edited);
    no_message(&window);

    let mut window = copy.open();
    wait(&mut window);
    let assets = window.state().world().resource::<Assets>().unwrap();
    let read = assets.get::<StoredMesh>(&path).expect("the mesh is read");
    assert_eq!(*read.0, *edited);
    drop(assets);
    undo(&mut window);
    no_message(&window);
}

#[test]
fn saving_the_scene_computes_the_meshes_for_the_game() {
    let copy = Copy::new();
    let mut window = copy.open();
    open_workspace(&mut window, MODELING);
    window.hover_at(OVER);
    press(&mut window, Modifiers::SHIFT, Key::A);
    click(&mut window, "Cube");
    add_modifier(&mut window, "Subdivision");
    let object = main_object(&mut window);
    let path = window.state().world().get::<EditableMesh>(object);
    let path = path.unwrap().path.clone();
    press(&mut window, Modifiers::COMMAND, Key::S);
    no_message(&window);

    let mut window = copy.open();
    wait(&mut window);
    let world = window.state().world();
    let objects = world.query::<(Entity, &EditableMesh)>();
    let object = objects.iter().find(|(_, mesh)| mesh.path == path);
    let recipe = Recipe::read(world, object.expect("it is saved").0).unwrap();
    let key = ReadyKey::new(&recipe.source).with_steps(&describe(world, &recipe).unwrap());
    let scene = copy.0.path().join("scenes/start.scene");
    let ready = ReadyFile::new(ready_path(&scene)).read(key, &recipe.source);
    assert_eq!(ready.unwrap().mesh.count(Domain::Face), 24);
}

#[test]
fn keys_are_for_the_mesh_that_is_edited() {
    let mut window = edit_cube();
    let object = main_object(&mut window);
    press(&mut window, Modifiers::NONE, Key::Delete);
    assert!(window.query_by_label("Dissoudre les faces").is_some());
    press(&mut window, Modifiers::NONE, Key::Escape);
    press(&mut window, Modifiers::NONE, Key::H);
    let world = window.state().world();
    assert!(world.is_alive(object) && world.get::<Hidden>(object).is_none());
    let mesh = mesh(&mut window);
    assert!(
        Selection::of(&mesh)
            .elements(Domain::Vertex)
            .next()
            .is_none()
    );
    undo(&mut window);
    assert_eq!(selected(&mut window, Domain::Vertex), 8);
}

#[test]
fn the_selection_grows_without_a_larger_interface() {
    let mut window = edit_cube();
    press(&mut window, Modifiers::ALT, Key::A);
    click_at(&mut window, CORNER);
    window.hover_at(OVER);
    assert_eq!(selected(&mut window, Domain::Vertex), 1);
    press(&mut window, Modifiers::COMMAND, Key::Plus);
    assert!(selected(&mut window, Domain::Vertex) > 1);
    assert_eq!(window.ctx.zoom_factor(), 1.0);
}

#[test]
fn objects_are_deleted_from_the_hierarchy_too() {
    let mut window = open_modeling();
    let count = |window: &Window| window.state().world().entity_count();
    let before = count(&window);
    open_tab(&mut window, "Hiérarchie");
    click(&mut window, "Crates");
    press(&mut window, Modifiers::NONE, Key::Delete);
    assert!(count(&window) < before);
}

/// The name is only written where the objects are listed.
#[test]
fn a_rename_without_the_hierarchy_does_not_start_later() {
    let mut window = open_modeling();
    open_tab(&mut window, "Hiérarchie");
    click(&mut window, "Crates");
    let crates = find(window.state().world(), "Crates");
    let name = |window: &Window| {
        let world = window.state().world();
        world.get::<Name>(crates).unwrap().0.clone()
    };
    let rename = |window: &mut Window, name| {
        type_text(window, name);
        press(window, Modifiers::NONE, Key::Enter);
    };
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::F2);
    rename(&mut window, "Moon");
    assert_eq!(name(&window), "Moon");

    choose(&mut window, "Panneaux", "Hiérarchie");
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::F2);
    choose(&mut window, "Panneaux", "Hiérarchie");
    rename(&mut window, "Star");
    assert_eq!(name(&window), "Moon");
}

/// The lists stay on a single line, and none goes under the axes. The wheel brings the last ones, and does not
/// move the view.
#[test]
fn the_lists_scroll_in_a_narrow_view() {
    let mut window = edit_cube();
    let place = |window: &Window, name| window.get_by_role_and_label(Role::Button, name).rect();
    let [first, last] = ["Sélection", "UV"].map(|name| place(&window, name));
    assert_eq!(first.top(), last.top());
    window.set_size(vec2(960.0, 900.0));
    window.run_steps(3);
    let axes = place(&window, "Tourner la vue");
    let views = place(&window, "Vue");
    let sight = window.get_by_role_and_label(Role::ComboBox, "Rendu").rect();
    assert!(sight.right() <= axes.left(), "{sight} {axes}");
    let before = place(&window, "UV");
    assert_eq!(views.top(), before.top());
    assert!(before.right() > sight.left(), "{before} {sight}");
    window.hover_at(views.center());
    window.event(Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: vec2(0.0, -400.0),
        phase: TouchPhase::Move,
        source: MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    });
    window.run_steps(20);
    let after = place(&window, "UV");
    assert!(after.right() <= sight.left(), "{after} {sight}");
    no_message(&window);
}

/// A face that would go too far for a number stays where it was, and nothing follows
/// the mouse anymore.
#[test]
fn what_cannot_be_done_is_not_accepted() {
    let mut window = edit_cube();
    press(&mut window, Modifiers::NONE, Key::Num3);
    press(&mut window, Modifiers::NONE, Key::A);
    let before = mesh(&mut window);
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::G);
    type_text(&mut window, "1");
    type_text(&mut window, &"0".repeat(45));
    press(&mut window, Modifiers::NONE, Key::Enter);
    press(&mut window, Modifiers::NONE, Key::Escape);
    assert!(Arc::ptr_eq(&mesh(&mut window), &before));
    press(&mut window, Modifiers::NONE, Key::H);
    let hidden = mesh(&mut window);
    let left = Selection::of(&hidden).elements(Domain::Face).count();
    assert_eq!(left, 0);
}

/// The title of a modifier or of a group in the panel, which comes after the hierarchy.
///
/// # Arguments
///
/// * `window` - The editor.
/// * `label` - What is written on it.
fn title<'a>(window: &'a Window, label: &'a str) -> Node<'a> {
    let titles = window.get_all_by_role_and_label(Role::Button, label);
    titles.last().expect("it is in the panel")
}

/// The modifier of a scene that has a single one.
///
/// # Arguments
///
/// * `window` - The editor.
fn only_modifier(window: &Window) -> Entity {
    let world = window.state().world();
    let all = world.query::<(Entity, &StackedModifier)>();
    let first = all.iter().next();
    first.expect("there is a modifier").0
}

/// What a title says while it is closed.
///
/// # Arguments
///
/// * `window` - The editor.
/// * `label` - What is written on it.
fn told(window: &Window, label: &str) -> Option<String> {
    title(window, label).value()
}

#[test]
fn a_closed_modifier_tells_what_it_does() {
    let mut window = edit_cube();
    for name in ["Subdivision", "Biseau"] {
        add_modifier(&mut window, name);
    }
    assert_eq!(told(&window, "Biseau"), None);
    assert_eq!(
        told(&window, "Précision").unwrap(),
        "Éviter les chevauchements"
    );
    assert!(told(&window, "Où l'appliquer").is_some());
    title(&window, "Subdivision").click();
    window.run_steps(2);
    assert_eq!(told(&window, "Subdivision").unwrap(), "Niveaux 1");
    no_message(&window);
}

#[test]
fn the_axes_of_a_mirror_are_in_one_field() {
    let mut window = edit_cube();
    add_modifier(&mut window, "Miroir");
    let axes = |window: &Window| {
        let world = window.state().world();
        let value = world
            .value(only_modifier(window), "modifier.mirror")
            .unwrap()
            .unwrap();
        ["x", "y", "z"].map(|axis| value[axis].as_bool().unwrap())
    };
    assert_eq!(axes(&window), [true, false, false]);
    for axis in ["Selon Z", "Selon X"] {
        window.get_by_role_and_label(Role::CheckBox, axis).click();
        window.run_steps(3);
    }
    assert_eq!(axes(&window), [false, false, true]);
    undo(&mut window);
    assert_eq!(axes(&window), [true, false, true]);
    title(&window, "Miroir").click();
    window.run_steps(3);
    assert_eq!(told(&window, "Miroir").unwrap(), "X · Z");
    no_message(&window);
}

/// Turns the option of an angle on, and reads the angle that it starts with, in degrees.
///
/// # Arguments
///
/// * `group` - The line of the menu that has the modifier.
/// * `name` - The name of the modifier.
/// * `title_of_group` - What opens the settings that have the option. `None` if they are open.
/// * `option` - What the option says.
/// * `component` - The settings of the modifier.
/// * `setting` - The name of the angle in them.
fn angle_turned_on(
    [group, name]: [&str; 2],
    title_of_group: Option<&str>,
    option: &str,
    [component, setting]: [&str; 2],
) -> f64 {
    let mut window = edit_cube();
    open_tab(&mut window, "Modificateurs");
    for entry in ["Ajouter un modificateur", group, name] {
        click(&mut window, entry);
    }
    if let Some(label) = title_of_group {
        title(&window, label).click();
        window.run_steps(3);
    }
    let angle = |window: &Window| {
        let world = window.state().world();
        let value = world.value(only_modifier(window), component);
        value.unwrap().unwrap()[setting].as_f64()
    };
    let toggle = |window: &mut Window| {
        let toggle = window.get_by_role_and_label(Role::CheckBox, option);
        toggle.click();
        window.run_steps(3);
    };
    if angle(&window).is_some() {
        toggle(&mut window);
    }
    assert_eq!(angle(&window), None);
    toggle(&mut window);
    angle(&window).expect("it is on").to_degrees()
}

#[test]
fn the_angle_that_splits_edges_starts_with_its_usual_value() {
    let modifier = ["Génération", "Séparation d'arêtes"];
    let setting = ["modifier.edge_split", "angle"];
    let angle = angle_turned_on(modifier, None, "Au-delà d'un angle", setting);
    assert!((angle - 30.0).abs() < 1e-3, "{angle}");
}

#[test]
fn the_angle_that_merges_faces_starts_with_a_useful_value() {
    let modifier = ["Génération", "Remaillage"];
    let setting = ["modifier.remesh", "flattens"];
    let option = "Fusionner les faces à plat";
    let angle = angle_turned_on(modifier, Some("Précision"), option, setting);
    assert!((angle - 1.0).abs() < 1e-3, "{angle}");
}

#[test]
fn the_angle_of_a_projector_starts_with_a_useful_value() {
    let modifier = ["Données", "Projeter les UV"];
    let setting = ["modifier.uv_project", "angle"];
    let angle = angle_turned_on(modifier, Some("Image"), "Angle de vue", setting);
    assert!((angle - 45.0).abs() < 1e-3, "{angle}");
}

/// A switch that is not the same everywhere is first turned on.
#[test]
fn an_axis_changes_alone_for_several_mirrors() {
    let mut window = edit_cube();
    let object = main_object(&mut window);
    let world = window.state_mut().world_mut();
    let mirrors = [[true, false, false], [true, true, false]].map(|[x, y, z]| {
        let stacked = StackedModifier::default();
        let mirror = world.spawn((ChildOf(object), stacked)).unwrap();
        let value = serde_json::json!({ "x": x, "y": y, "z": z });
        world
            .insert_value(mirror, "modifier.mirror", value)
            .unwrap();
        mirror
    });
    window.state_mut().selection().select_all(mirrors);
    window.run_steps(3);
    open_tab(&mut window, "Propriétés");
    let axes = |window: &Window| {
        let world = window.state().world();
        mirrors.map(|mirror| {
            let value = world.value(mirror, "modifier.mirror").unwrap().unwrap();
            ["x", "y", "z"].map(|axis| value[axis].as_bool().unwrap())
        })
    };
    let toggle = |window: &mut Window, axis: &str| {
        let toggle = window.get_by_role_and_label(Role::CheckBox, axis);
        toggle.click();
        window.run_steps(3);
    };
    toggle(&mut window, "Selon Z");
    assert_eq!(axes(&window), [[true, false, true], [true, true, true]]);
    toggle(&mut window, "Selon Y");
    assert_eq!(axes(&window), [[true; 3]; 2]);
    click(&mut window, "Rétablir Selon");
    assert_eq!(axes(&window), [[true, false, false]; 2]);
    no_message(&window);
}

#[test]
fn a_closed_modifier_tells_its_error() {
    let mut window = edit_cube();
    let object = main_object(&mut window);
    add_modifier(&mut window, "Booléen");
    let modifier = only_modifier(&window);
    let value = serde_json::json!({ "object": object });
    let world = window.state_mut().world_mut();
    let changed = world.insert_value(modifier, "modifier.boolean", value);
    changed.unwrap();
    wait(&mut window);
    title(&window, "Booléen").click();
    window.run_steps(3);
    let error = "l'autre objet n'a pas de maillage utilisable";
    assert_eq!(told(&window, "Booléen").unwrap(), error);
}

#[test]
fn vertices_are_hooked_with_keys_and_a_button_takes_it_back() {
    let mut window = edit_cube();
    let object = main_object(&mut window);
    press(&mut window, Modifiers::NONE, Key::A);
    press(&mut window, Modifiers::CTRL | Modifiers::COMMAND, Key::H);
    click(&mut window, "Accrocher à un nouvel objet");
    wait(&mut window);
    assert_eq!(main_object(&mut window), object);
    assert_eq!(counts(&mut window), [8, 12, 6]);
    let world = window.state().world();
    let hook = find(world, "Crochet");
    assert_eq!(world.sources::<ChildOf>(object).len(), 1);
    assert!(world.is_alive(hook));
    open_tab(&mut window, "Modificateurs");
    click(&mut window, "Délier");
    window.run_steps(2);
    assert!(is_shown(&window, "Lier"));
    undo(&mut window);
    undo(&mut window);
    assert!(window.state().world().sources::<ChildOf>(object).is_empty());
}

/// Where the 3D cursor is.
///
/// # Arguments
///
/// * `window` - The window.
fn cursor(window: &mut Window) -> Vec3 {
    let session = window.state_mut().session();
    session.get_or_default::<Cursor>().place
}

/// Clicks a line of the menu that aligns.
///
/// # Arguments
///
/// * `window` - The window.
/// * `line` - What it says.
fn align(window: &mut Window, line: &str) {
    window.hover_at(OVER);
    press(window, Modifiers::SHIFT, Key::S);
    click(window, line);
    wait(window);
}

/// Places the cursor with the menu that aligns.
///
/// # Arguments
///
/// * `window` - The window.
/// * `line` - What the line of the menu says.
fn place_cursor(window: &mut Window, line: &str) {
    window.hover_at(OVER);
    press(window, Modifiers::SHIFT, Key::S);
    click(window, line);
    wait(window);
}

#[test]
fn the_cursor_is_placed_with_the_mouse_and_gathers_the_selection() {
    let mut window = edit_cube();
    let before = mesh(&mut window);
    drag_with(
        &mut window,
        PointerButton::Secondary,
        Modifiers::SHIFT,
        Modifiers::SHIFT,
        &[CORNER],
    );
    let on_cube = cursor(&mut window);
    let half = bounds(&before)[1];
    let is_on_face = |axis: usize| (on_cube[axis].abs() - half[axis]).abs() < 1e-3;
    assert!((0..3).any(is_on_face), "{on_cube}");
    assert!((on_cube.abs() - half).max_element() < 1e-3, "{on_cube}");
    assert!(Arc::ptr_eq(&mesh(&mut window), &before));
    assert!(window.query_by_label("Biseauter les sommets").is_none());

    place_cursor(&mut window, "Curseur au centre du monde");
    assert_eq!(cursor(&mut window), Vec3::ZERO);
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::A);
    align(&mut window, "Sélection sur le curseur");
    let gathered = mesh(&mut window);
    assert!(
        gathered
            .positions()
            .iter()
            .all(|place| *place == Vec3::ZERO)
    );
    undo(&mut window);
    assert_eq!(bounds(&mesh(&mut window)), bounds(&before));
}

#[test]
fn objects_go_to_the_cursor_and_the_cursor_to_objects() {
    let mut window = edit_cube();
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::Tab);
    let object = main_object(&mut window);
    window
        .state_mut()
        .session()
        .insert(Cursor::at(Vec3::new(1.1, 2.0, 3.0)));
    let place = |window: &mut Window| {
        let world = window.state().world();
        world.get::<Transform>(object).unwrap().translation
    };
    align(&mut window, "Sélection sur le curseur");
    assert!(place(&mut window).distance(Vec3::new(1.1, 2.0, 3.0)) < 1e-5);
    align(&mut window, "Sélection sur la grille");
    assert!(place(&mut window).distance(Vec3::new(1.0, 2.0, 3.0)) < 1e-5);
    place_cursor(&mut window, "Curseur sur la sélection");
    assert!(cursor(&mut window).distance(Vec3::new(1.0, 2.0, 3.0)) < 1e-5);
    undo(&mut window);
    undo(&mut window);
    assert_eq!(place(&mut window), Vec3::ZERO);
}

/// Drags the mouse along a line, with keys that change once it is pressed.
///
/// # Arguments
///
/// * `window` - The window.
/// * `by` - The button of the mouse.
/// * `pressed` - The keys that are held when the button is pressed.
/// * `then` - Those that are held after.
/// * `line` - Where the mouse goes.
pub fn drag_with(
    window: &mut Window,
    by: PointerButton,
    pressed: Modifiers,
    then: Modifiers,
    line: &[Pos2],
) {
    let button = |pos, pressed, modifiers| Event::PointerButton {
        pos,
        button: by,
        pressed,
        modifiers,
    };
    window.hover_at(line[0]);
    window.event(Event::ModifiersChanged(pressed));
    window.run_steps(1);
    window.event(button(line[0], true, pressed));
    window.run_steps(1);
    window.event(Event::ModifiersChanged(then));
    window.run_steps(1);
    for point in line {
        window.hover_at(*point);
        window.run_steps(1);
    }
    window.event(button(line[line.len() - 1], false, then));
    window.run_steps(1);
    window.event(Event::ModifiersChanged(Modifiers::NONE));
    window.run_steps(2);
}

#[test]
fn the_keys_of_the_first_press_say_what_a_drag_is_for() {
    let mut window = edit_cube();
    let to = OVER + vec2(60.0, 20.0);
    let place = |window: &mut Window, at: Pos2| {
        drag_with(
            window,
            PointerButton::Secondary,
            Modifiers::SHIFT,
            Modifiers::SHIFT,
            &[at],
        );
        cursor(window)
    };
    let known = place(&mut window, to);
    window.state_mut().session().insert(Cursor::at(Vec3::ZERO));
    drag_with(
        &mut window,
        PointerButton::Secondary,
        Modifiers::SHIFT,
        Modifiers::NONE,
        &[OVER, to],
    );
    assert_eq!(cursor(&mut window), known);
    assert_eq!(place(&mut window, to), known);
    drag_with(
        &mut window,
        PointerButton::Secondary,
        Modifiers::NONE,
        Modifiers::SHIFT,
        &[OVER, to],
    );
    assert_eq!(cursor(&mut window), known);
    assert_ne!(place(&mut window, to), known);
}

#[test]
fn parents_and_children_go_to_the_cursor_together() {
    let mut window = edit_cube();
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::Tab);
    let parent = main_object(&mut window);
    let world = window.state_mut().world_mut();
    let place = |x: f32| Transform {
        translation: Vec3::new(x, 1.0, 0.0),
        scale: Vec3::splat(2.0),
        ..Transform::default()
    };
    world.insert(parent, place(1.0)).unwrap();
    let [child, alone] = [4.0, 7.0].map(|x| world.spawn(place(x)).unwrap());
    world.insert(child, ChildOf(parent)).unwrap();
    window.run_steps(2);
    let places = |window: &mut Window| {
        window.run_steps(2);
        let world = window.state().world();
        let place = |it| world.get::<GlobalTransform>(it).unwrap().position();
        [parent, child, alone].map(place)
    };
    let before = places(&mut window);
    let point = Vec3::new(-1.0, 2.0, 0.5);
    window.state_mut().session().insert(Cursor::at(point));
    let select = |window: &mut Window, objects: &[Entity]| {
        let selection = window.state_mut().selection();
        selection.clear();
        objects.iter().for_each(|object| selection.toggle(*object));
        window.run_steps(1);
    };
    select(&mut window, &[child, parent, alone]);
    align(&mut window, "Sélection sur le curseur");
    for place in places(&mut window) {
        assert!(place.distance(point) < 1e-4, "{place}");
    }
    undo(&mut window);
    assert_eq!(places(&mut window), before);
    select(&mut window, &[alone, parent, child]);
    align(&mut window, "Sélection sur l'actif");
    for place in places(&mut window) {
        assert!(place.distance(before[1]) < 1e-4, "{place}");
    }
    undo(&mut window);
    align(&mut window, "Sélection sur le curseur, en bloc");
    let together = places(&mut window);
    let sum: Vec3 = together.iter().sum();
    assert!((sum / 3.0).distance(point) < 1e-4);
    for (new, old) in together.iter().zip(before) {
        assert!((*new - old).distance(together[0] - before[0]) < 1e-4);
    }
}

#[test]
fn the_tool_of_the_cursor_takes_the_left_button() {
    let mut window = edit_cube();
    click(&mut window, "Curseur 3D");
    let before = mesh(&mut window);
    click_at(&mut window, CORNER);
    assert_ne!(cursor(&mut window), Vec3::ZERO);
    assert!(Arc::ptr_eq(&mesh(&mut window), &before));
    let line = window
        .get_all_by_role_and_label(Role::Button, "Curseur 3D")
        .next();
    line.expect("the panel has the tool").click();
    window.run_steps(3);
    let known = cursor(&mut window);
    click_at(&mut window, CORNER);
    assert_eq!(cursor(&mut window), known);
}

/// Chooses a line of the menu that aligns, and reads the settings that the operation got.
///
/// # Arguments
///
/// * `window` - The window.
/// * `line` - What the line says.
fn aligned_with(window: &mut Window, line: &str) -> serde_json::Value {
    align(window, line);
    let last = window.state_mut().session().get::<LastOperation>();
    last.expect("it was done").settings.clone()
}

#[test]
fn an_operation_gets_what_is_seen_from_inside_of_the_mesh() {
    let mut window = edit_cube();
    let object = main_object(&mut window);
    let turn = Quat::from_rotation_y(FRAC_PI_2);
    let place = Transform {
        translation: Vec3::new(1.2, 0.0, 0.0),
        rotation: turn,
        scale: Vec3::splat(2.0),
    };
    let world = window.state_mut().world_mut();
    world.insert(object, place).unwrap();
    window.run_steps(2);
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::A);

    let grid = aligned_with(&mut window, "Sélection sur la grille");
    let step = window
        .state_mut()
        .session()
        .get_or_default::<ToolSettings>();
    let step = step.snap.distance;
    assert_eq!(grid["step"], step);
    for point in mesh(&mut window).positions() {
        let point = place.affine().transform_point3(*point) / step;
        assert!(point.distance(point.round()) < 1e-3, "{point}");
    }
    undo(&mut window);

    window.hover_at(OVER);
    click(&mut window, "Arête");
    click(&mut window, "Boucles");
    window.run_steps(20);
    click(&mut window, "Aplatir");
    wait(&mut window);
    let last = window.state_mut().session().get::<LastOperation>();
    let seen = last.expect("it was done").settings.clone();
    let view: Mat3 = serde_json::from_value(seen["view"].clone()).unwrap();
    let view = Mat3::from_quat(turn) * view * 2.0;
    assert!((view.determinant() - 1.0).abs() < 1e-3, "{view}");
    assert!(view.y_axis.y > 0.3 && view.z_axis.y > 0.0, "{view}");
    assert!(view.x_axis.y.abs() < 1e-3, "{view}");
    undo(&mut window);

    let point = Vec3::new(0.5, 2.0, -1.0);
    window.state_mut().session().insert(Cursor::at(point));
    aligned_with(&mut window, "Sélection sur le curseur");
    for place_in_mesh in mesh(&mut window).positions() {
        let reached = place.affine().transform_point3(*place_in_mesh);
        assert!(reached.distance(point) < 1e-4, "{reached}");
    }
}

/// Whether light sees all the corners of the mesh look up.
///
/// # Arguments
///
/// * `window` - The window.
fn is_lit_from_above(window: &mut Window) -> bool {
    let mesh = mesh(window);
    let normals = mesh.corner_normals(&Topology::new(&mesh));
    normals.iter().all(|normal| normal.distance(Vec3::Y) < 1e-3)
}

#[test]
fn a_normal_is_copied_to_other_faces() {
    let mut window = edit_cube();
    let object = main_object(&mut window);
    let choose = |window: &mut Window, line: &str| {
        window.hover_at(OVER);
        press(window, Modifiers::ALT, Key::N);
        click(window, "Normales personnalisées");
        click(window, line);
        window.run_steps(2);
    };
    let world = window.state().world();
    let path = world.get::<EditableMesh>(object).unwrap().path.clone();
    let mut top = mesh(&mut window).as_ref().clone();
    let faces = 0..top.count(Domain::Face) as u32;
    let up = faces.clone().find(|face| top.face_normal(*face).y > 0.9);
    Selection::of_faces(&top, |face| Some(face) == up).write(&mut top);
    let world = window.state_mut().world_mut();
    Box::new(ReplaceMesh::new(&path, top)).apply(world).unwrap();
    window.run_steps(2);
    choose(&mut window, "Copier la normale");
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::A);
    assert!(!is_lit_from_above(&mut window));
    choose(&mut window, "Coller la normale");
    assert!(is_lit_from_above(&mut window));
    undo(&mut window);
    assert!(!is_lit_from_above(&mut window));
}

/// Edges go along those that they meet once the key that moves them is pressed again.
#[test]
fn edges_slide_when_the_key_is_pressed_twice() {
    let mut window = edit_cube();
    let before = counts(&mut window);
    let old = mesh(&mut window);
    let object = main_object(&mut window);
    let world = window.state().world();
    let path = world.get::<EditableMesh>(object).unwrap().path.clone();
    let mut one = old.as_ref().clone();
    Selection::of_edges(&one, |edge| edge == 0).write(&mut one);
    let world = window.state_mut().world_mut();
    Box::new(ReplaceMesh::new(&path, one)).apply(world).unwrap();
    window.run_steps(2);
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::Num2);
    press(&mut window, Modifiers::NONE, Key::G);
    window.hover_at(OVER + vec2(30.0, 10.0));
    press(&mut window, Modifiers::NONE, Key::G);
    window.hover_at(OVER + vec2(60.0, 40.0));
    window.hover_at(OVER + vec2(90.0, 70.0));
    press(&mut window, Modifiers::NONE, Key::Enter);
    let last = window.state_mut().session().get::<LastOperation>();
    assert_eq!(last.unwrap().look.id(), "mesh.slide_edges");
    assert_eq!(counts(&mut window), before);
    let [a, b] = old.edges()[0];
    let new = mesh(&mut window);
    for end in [a, b] {
        let moved = new.position(end) - old.position(end);
        let axes = moved.abs().to_array().into_iter();
        assert_eq!(axes.filter(|along| *along > 1e-4).count(), 1, "{moved}");
    }
}

/// Adds a shape at the origin, and returns it.
///
/// # Arguments
///
/// * `window` - The window.
/// * `name` - What the user clicks to add it.
pub fn add_shape(window: &mut Window, name: &str) -> Entity {
    window.hover_at(OVER);
    press(window, Modifiers::SHIFT, Key::A);
    click(window, name);
    wait(window);
    main_object(window)
}

/// Cuts the mesh of the last object along the others, and returns the area of what is inside. Then the
/// cut is undone.
///
/// # Arguments
///
/// * `window` - The window.
/// * `objects` - The objects.
fn area_in_outlines(window: &mut Window, objects: &[Entity]) -> f32 {
    window
        .state_mut()
        .selection()
        .select_all(objects.iter().copied());
    window.run_steps(1);
    let before = mesh(window);
    click(window, "Maillage");
    click(window, "Couper avec le contour d'un objet");
    let after = mesh(window);
    let inside: Vec<_> = Selection::of(&after).elements(Domain::Face).collect();
    assert_eq!(
        after.count(Domain::Face),
        before.count(Domain::Face) + inside.len()
    );
    undo(window);
    assert!(Arc::ptr_eq(&mesh(window), &before));
    let areas = inside.iter().map(|it| after.face_area_normal(*it));
    areas.map(|area| area.length() / 2.0).sum()
}

/// The user cuts a cube along what they see of a ball inside of it, then of two balls that overlap. One
/// of them is mirrored.
#[test]
fn a_mesh_is_cut_along_the_outline_of_other_objects() {
    let mut window = open_modeling();
    let ball = add_shape(&mut window, "Sphère");
    let mirrored = add_shape(&mut window, "Icosphère");
    let world = window.state_mut().world_mut();
    world.get_mut::<Transform>(ball).unwrap().scale = Vec3::splat(0.4);
    *world.get_mut::<Transform>(mirrored).unwrap() = Transform {
        translation: Vec3::Y * 0.05,
        scale: Vec3::new(-0.4, 0.4, 0.4),
        ..Transform::default()
    };
    let cube = add_shape(&mut window, "Cube");
    window.hover_at(OVER);
    press_keypad(&mut window, Modifiers::NONE, KeypadKey::Point);
    press(&mut window, Modifiers::NONE, Key::Tab);
    press(&mut window, Modifiers::NONE, Key::Num3);
    let one = area_in_outlines(&mut window, &[ball, cube]);
    assert!(one > 0.0 && one < 1.0, "{one}");
    let both = area_in_outlines(&mut window, &[ball, mirrored, cube]);
    assert!(both > one && both < one * 1.5, "{both} is not over {one}");
}

/// Clicks somewhere in the view with the tool that the user holds.
///
/// # Arguments
///
/// * `window` - The window.
/// * `place` - Where to click.
fn click_view(window: &mut Window, place: Pos2) {
    window.hover_at(place);
    window.run_steps(1);
    window.drag_at(place);
    window.run_steps(1);
    window.drop_at(place);
    window.run_steps(1);
}

#[test]
fn a_knife_cuts_from_click_to_click() {
    let mut window = edit_cube();
    let before = mesh(&mut window);
    press(&mut window, Modifiers::NONE, Key::K);
    hide_example(&mut window);
    let start = CORNER + vec2(-430.0, 60.0);
    for along in [0.0, 430.0, 660.0] {
        click_view(&mut window, start + vec2(along, 0.0));
    }
    assert!(Arc::ptr_eq(&mesh(&mut window), &before));
    press(&mut window, Modifiers::NONE, Key::Enter);
    let after = mesh(&mut window);
    assert_eq!(after.count(Domain::Face), before.count(Domain::Face) + 2);
    assert_eq!(selected(&mut window, Domain::Edge), 2);
    undo(&mut window);
    assert!(Arc::ptr_eq(&mesh(&mut window), &before));
    window.hover_at(start);
    window.run_steps(1);
    press(&mut window, Modifiers::NONE, Key::K);
    click_view(&mut window, start);
    click_view(&mut window, start + vec2(660.0, 0.0));
    press(&mut window, Modifiers::NONE, Key::Escape);
    assert!(Arc::ptr_eq(&mesh(&mut window), &before));
}

/// Three points on the front of the cube, and two clicks on the last one. The line goes back to the
/// first one: it cuts a triangle.
#[test]
fn a_knife_line_is_closed_by_clicking_twice() {
    let mut window = edit_cube();
    let before = mesh(&mut window);
    window.hover_at(CENTER);
    window.run_steps(1);
    press(&mut window, Modifiers::NONE, Key::K);
    let corners = [vec2(-50.0, -30.0), vec2(50.0, -30.0), vec2(0.0, 40.0)];
    for corner in corners.into_iter().chain([corners[2]]) {
        click_view(&mut window, CENTER + corner);
    }
    press(&mut window, Modifiers::NONE, Key::Enter);
    let after = mesh(&mut window);
    let first = before.count(Domain::Vertex) as u32;
    assert_eq!(after.count(Domain::Vertex) as u32, first + 3);
    let is_cut_out = |face: &u32| after.face(*face).vertices().all(|vertex| vertex >= first);
    let faces = 0..after.count(Domain::Face) as u32;
    assert_eq!(faces.filter(is_cut_out).count(), 1);
}

#[test]
fn a_line_cuts_a_mesh_in_two() {
    let mut window = edit_cube();
    let before = counts(&mut window);
    press(&mut window, Modifiers::NONE, Key::A);
    click(&mut window, "Couper en deux");
    drag(&mut window, CORNER + vec2(-250.0, 60.0), vec2(500.0, 0.0));
    let after = counts(&mut window);
    assert_eq!(after, [before[0] + 3, before[1] + 5, before[2] + 2]);
    undo(&mut window);
    click_box(&mut window, "Couper à travers le maillage");
    drag(&mut window, CORNER + vec2(-250.0, 60.0), vec2(500.0, 0.0));
    let after = counts(&mut window);
    assert_eq!(after, [before[0] + 4, before[1] + 8, before[2] + 4]);
}

/// The outline of the selected object would hide the elements that are on the border.
#[test]
fn a_mesh_has_no_outline_while_it_is_edited() {
    let _alone = crate::use_gpu_alone();
    for gpu in render_testing::all() {
        let mut window = crate::open_with_gpu(gpu);
        open_workspace(&mut window, MODELING);
        add_cube_to_edit(&mut window);
        press(&mut window, Modifiers::ALT, Key::A);
        let mut outline = || {
            window.hover_at(pos2(330.0, 250.0));
            window.run_steps(3);
            let image = crate::picture(&mut window, gpu);
            press(&mut window, Modifiers::NONE, Key::Tab);
            let is_outline = |(x, y, pixel): &(u32, u32, &Rgba<u8>)| {
                let [red, green, blue, _] = pixel.0;
                let is_around = (300..820).contains(x) && (200..700).contains(y);
                is_around && green > 180 && red.abs_diff(43) < 40 && blue.abs_diff(106) < 40
            };
            image.enumerate_pixels().filter(is_outline).count()
        };
        let [edited, whole] = [outline(), outline()];
        assert!(whole > 300, "the object has {whole} pixels around it");
        assert!(edited < 20, "the mesh has {edited} pixels around it");
    }
}

/// Asks to draw a shape in the view.
///
/// # Arguments
///
/// * `window` - The window.
/// * `name` - What the user clicks for the shape.
fn choose_with_the_mouse(window: &mut Window, name: &str) {
    const LIST: f32 = 1200.0;
    click(window, "Tracer une forme");
    hide_example(window);
    let shapes = window.get_all_by_role_and_label(Role::ComboBox, "Forme");
    let shapes = shapes.last().expect("the tool has settings");
    shapes.click();
    window.run_steps(3);
    let shapes = window.get_all_by_role_and_label(Role::Button, name);
    let place = shapes.map(|shape| shape.rect()).find(|it| it.left() > LIST);
    let place = place.expect("the list has the shape").center();
    click_at(window, place);
    window.run_steps(3);
}

/// Draws a cube in the view: its base with the mouse held, then its height.
///
/// # Arguments
///
/// * `window` - The window.
/// * `from` - Where the base starts.
/// * `base` - From there to the other end of the base.
/// * `height` - How the mouse then moves.
fn draw_cube(window: &mut Window, from: Pos2, base: Vec2, height: Vec2) {
    choose_with_the_mouse(window, "Cube");
    draw_shape(window, from, base, height);
}

/// Draws the shape that is already chosen, as [`draw_cube`] does.
///
/// # Arguments
///
/// * `window` - The window.
/// * `from` - Where the base starts.
/// * `base` - From there to the other end of the base.
/// * `height` - How the mouse then moves.
fn draw_shape(window: &mut Window, from: Pos2, base: Vec2, height: Vec2) {
    drag(window, from, base);
    window.hover_at(from + base + height);
    window.run_steps(1);
    click_view(window, from + base + height);
    wait(window);
}

#[test]
fn a_cube_is_drawn_on_the_ground_and_on_a_face() {
    let mut window = open_modeling();
    let from = OVER + vec2(-150.0, 180.0);
    draw_cube(&mut window, from, vec2(120.0, 40.0), vec2(0.0, -60.0));
    let last = window.state_mut().session().get::<LastOperation>();
    assert_eq!(last.unwrap().look.id(), "mesh.add_cube");
    let object = main_object(&mut window);
    let place = *window.state().world().get::<Transform>(object).unwrap();
    assert!(place.scale.min_element() > 0.01, "{place:?}");
    let bottom = place.translation.y - place.scale.y / 2.0;
    assert!(bottom.abs() < 1e-4, "{place:?}");

    let mut window = edit_cube();
    let before = mesh(&mut window);
    let from = CORNER + vec2(-200.0, 100.0);
    draw_cube(&mut window, from, vec2(60.0, 40.0), vec2(0.0, 60.0));
    let after = mesh(&mut window);
    assert_eq!(after.count(Domain::Face), before.count(Domain::Face) + 6);
    let new = &after.positions()[before.count(Domain::Vertex)..];
    let depths = new.iter().map(|place| place.z);
    let lowest = depths.fold(f32::MAX, f32::min);
    assert!((lowest - 0.5).abs() < 1e-3, "{new:?}");
}

/// The user removes the top of a cube, then closes it again from one of its edges.
#[test]
fn faces_are_built_click_by_click() {
    let mut window = edit_cube();
    let start = CORNER - vec2(0.0, 60.0);
    click(&mut window, "Faces libres");
    window.hover_at(start);
    window.run_steps(1);
    window.event(Event::ModifiersChanged(Modifiers::SHIFT));
    click_view(&mut window, start);
    window.event(Event::ModifiersChanged(Modifiers::NONE));
    assert_eq!(counts(&mut window), [8, 12, 5]);
    click_view(&mut window, start);
    let triangle = counts(&mut window);
    assert_eq!(triangle, [9, 14, 6]);
    drag(&mut window, start, vec2(0.0, -30.0));
    assert_eq!(counts(&mut window), triangle);
    undo(&mut window);
    let mut faces_after = |is_joined: bool| {
        click_view(&mut window, start - vec2(30.0, 10.0));
        let faces = counts(&mut window)[2];
        undo(&mut window);
        assert_eq!(counts(&mut window), triangle);
        if is_joined {
            click_box(&mut window, "Réunir les triangles deux par deux");
        }
        faces
    };
    assert_eq!([true, false].map(&mut faces_after), [6, 7]);
    undo(&mut window);
    assert_eq!(counts(&mut window), [8, 12, 5]);
}

/// The user measures a side of the cube, then bends the ruler, and removes it.
#[test]
fn a_ruler_goes_from_corner_to_corner() {
    let mut window = edit_cube();
    let before = mesh(&mut window);
    click(&mut window, "Mesurer");
    hide_example(&mut window);
    let end = CORNER + vec2(-200.0, 100.0);
    drag(&mut window, CORNER, end - CORNER);
    let rulers = |window: &mut Window| {
        let rulers = window.state_mut().session().get::<Rulers>();
        rulers.map(|rulers| rulers.all.clone()).unwrap_or_default()
    };
    let laid = rulers(&mut window);
    assert_eq!(laid.len(), 1);
    assert!(laid[0].ends[0].distance(Vec3::splat(0.5)) < 1e-4);
    assert!((laid[0].ends[1].z - 0.5).abs() < 1e-4);
    drag(&mut window, end, vec2(30.0, 0.0));
    let moved = rulers(&mut window);
    assert_eq!(moved.len(), 1);
    assert_eq!(moved[0].ends[0], laid[0].ends[0]);
    assert_ne!(moved[0].ends[1], laid[0].ends[1]);
    window.hover_at(end + vec2(30.0, 0.0));
    window.run_steps(1);
    window.drag_at(end + vec2(30.0, 0.0));
    window.run_steps(1);
    window.hover_at(end);
    window.run_steps(1);
    assert_ne!(rulers(&mut window), moved);
    press(&mut window, Modifiers::NONE, Key::Escape);
    window.drop_at(end);
    window.run_steps(1);
    assert_eq!(rulers(&mut window), moved);
    window.hover_at(pos2(100.0, 500.0));
    window.run_steps(1);
    press(&mut window, Modifiers::NONE, Key::X);
    assert_eq!(rulers(&mut window), moved);
    window.hover_at(end);
    window.run_steps(1);
    press(&mut window, Modifiers::NONE, Key::Delete);
    assert!(rulers(&mut window).is_empty());
    assert!(Arc::ptr_eq(&mesh(&mut window), &before));
}

/// Selects the whole mesh, and takes a tool.
///
/// # Arguments
///
/// * `window` - The window.
/// * `name` - The tool to take.
fn take_tool(window: &mut Window, name: &str) {
    window.hover_at(OVER);
    press(window, Modifiers::NONE, Key::A);
    click(window, name);
    window.run_steps(1);
}

#[test]
fn a_cage_resizes_from_its_corner() {
    let mut window = edit_cube();
    take_tool(&mut window, "Cage de taille");
    let before = mesh(&mut window);
    drag(&mut window, CORNER, vec2(0.0, 0.0));
    assert!(Arc::ptr_eq(&mesh(&mut window), &before));
    drag(&mut window, CORNER, vec2(0.0, 60.0));
    let after = mesh(&mut window);
    let ends = |mesh: &EditMesh, end: Vec3| {
        let near = |place: &&Vec3| place.distance(end) < 1e-4;
        mesh.positions().iter().filter(near).count()
    };
    assert_eq!(ends(&after, Vec3::splat(-0.5)), 1);
    assert_eq!(ends(&after, Vec3::splat(0.5)), 0);
    undo(&mut window);
    assert!(Arc::ptr_eq(&mesh(&mut window), &before));
}

#[test]
fn a_cage_resizes_an_object_from_its_other_side() {
    let mut window = edit_cube();
    press(&mut window, Modifiers::NONE, Key::Tab);
    let cube = main_object(&mut window);
    click(&mut window, "Cage de taille");
    window.run_steps(1);
    drag(&mut window, CORNER, vec2(0.0, 60.0));
    let place = *window.state().world().get::<Transform>(cube).unwrap();
    assert_ne!(place.scale, Vec3::ONE);
    let still = place.affine().transform_point3(Vec3::splat(-0.5));
    assert!(still.distance(Vec3::splat(-0.5)) < 1e-3, "{place:?}");
}

/// Only the top of the cube is selected. The cage is around it, then around the whole cube once the user
/// changes the object instead of its mesh.
#[test]
fn a_cage_follows_what_the_user_changes() {
    let mut window = edit_cube();
    click(&mut window, "Cage de taille");
    window.hover_at(OVER);
    window.run_steps(2);
    press(&mut window, Modifiers::NONE, Key::Tab);
    window.run_steps(2);
    let cube = main_object(&mut window);
    drag(&mut window, CORNER, vec2(0.0, 60.0));
    let place = *window.state().world().get::<Transform>(cube).unwrap();
    let still = place.affine().transform_point3(Vec3::splat(-0.5));
    assert_ne!(place.scale, Vec3::ONE);
    assert!(still.distance(Vec3::splat(-0.5)) < 1e-3, "{place:?}");
}

/// The arrow of the vertical axis starts where the cube is, and goes up on the screen.
#[test]
fn an_arrow_moves_a_mesh_along_its_axis() {
    let mut window = edit_cube();
    take_tool(&mut window, "Tout en un");
    let before = mesh(&mut window);
    drag(&mut window, CENTER - vec2(0.0, 95.0), vec2(20.0, -60.0));
    let after = mesh(&mut window);
    let moved = after.position(0) - before.position(0);
    assert!(moved.y > 0.05, "{moved}");
    assert_eq!([moved.x, moved.z], [0.0; 2]);
}

/// The notes of the scene.
///
/// # Arguments
///
/// * `window` - The window.
fn notes(window: &mut Window) -> Vec<Notes> {
    let world = window.state_mut().world();
    let notes = world.query::<&Notes>();
    notes.iter().cloned().collect()
}

#[test]
fn notes_are_drawn_and_erased_on_a_mesh() {
    let mut window = edit_cube();
    let before = mesh(&mut window);
    click(&mut window, "Note libre");
    let start = CENTER + vec2(-60.0, 0.0);
    drag(&mut window, start, vec2(120.0, 0.0));
    let drawn = notes(&mut window);
    assert_eq!((drawn.len(), drawn[0].strokes.len()), (1, 1));
    assert!(drawn[0].strokes[0].points.len() > 3);
    let is_on_cube = |point: &Vec3| (point.abs().max_element() - 0.5).abs() < 1e-3;
    assert!(drawn[0].strokes[0].points.iter().all(is_on_cube));
    click(&mut window, "Note droite");
    drag(&mut window, start + vec2(0.0, 40.0), vec2(120.0, 0.0));
    assert_eq!(notes(&mut window)[0].strokes.len(), 2);
    click(&mut window, "Gommer");
    drag(&mut window, CENTER + vec2(0.0, -30.0), vec2(0.0, 40.0));
    let erased = notes(&mut window);
    assert_eq!(erased[0].strokes.len(), 3);
    undo(&mut window);
    let kept = notes(&mut window)[0].strokes.clone();
    window.hover_at(CENTER + vec2(0.0, -30.0));
    window.drag_at(CENTER + vec2(0.0, -30.0));
    window.run_steps(1);
    window.hover_at(CENTER + vec2(0.0, 10.0));
    window.run_steps(2);
    assert_eq!(notes(&mut window)[0].strokes.len(), 3);
    press(&mut window, Modifiers::NONE, Key::Escape);
    window.drop_at(CENTER);
    window.run_steps(1);
    assert_eq!(notes(&mut window)[0].strokes, kept);
    undo(&mut window);
    undo(&mut window);
    assert!(notes(&mut window).is_empty());
    assert!(Arc::ptr_eq(&mesh(&mut window), &before));
}

#[test]
fn a_polygon_note_closes_on_its_first_corner() {
    let mut window = edit_cube();
    click(&mut window, "Note polygone");
    let corners = [vec2(0.0, 0.0), vec2(50.0, 0.0), vec2(50.0, 50.0)];
    for corner in corners.into_iter().chain([corners[0]]) {
        drag(&mut window, CENTER + corner, vec2(0.0, 0.0));
    }
    let drawn = notes(&mut window);
    let points = &drawn[0].strokes[0].points;
    assert!(points[0].distance(points[points.len() - 1]) < 1e-4);
}

#[test]
fn edges_follow_a_note() {
    let mut window = edit_cube();
    let follow = |window: &mut Window| align(window, "Suivre une note");
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::A);
    let before = mesh(&mut window);
    follow(&mut window);
    assert!(Arc::ptr_eq(&mesh(&mut window), &before));
    click(&mut window, "Note droite");
    drag(&mut window, CENTER, vec2(80.0, 0.0));
    follow(&mut window);
    let line = notes(&mut window)[0].strokes[0].points.clone();
    let after = mesh(&mut window);
    let is_on_line = |place: &Vec3| line.iter().any(|point| point.distance(*place) < 0.1);
    assert!(after.positions().iter().any(is_on_line));
}

#[test]
fn the_selection_is_extruded_to_the_mouse() {
    let mut window = edit_cube();
    let before = counts(&mut window);
    window.hover_at(OVER);
    press(&mut window, Modifiers::ALT, Key::A);
    let place = CENTER + vec2(200.0, 0.0);
    window.hover_at(place);
    window.event(Event::ModifiersChanged(Modifiers::COMMAND));
    for is_pressed in [true, false] {
        window.event(Event::PointerButton {
            pos: place,
            button: PointerButton::Secondary,
            pressed: is_pressed,
            modifiers: Modifiers::COMMAND,
        });
        window.run_steps(2);
    }
    assert_eq!(counts(&mut window)[0], before[0] + 1);
    assert_eq!(selected(&mut window, Domain::Vertex), 1);
}

#[test]
fn a_button_over_the_view_does_not_start_the_tool_that_is_held() {
    let mut window = edit_cube();
    for (label, id) in [
        ("Note libre", "notes.free"),
        ("Note droite", "notes.straight"),
        ("Gommer", "notes.eraser"),
    ] {
        click(&mut window, label);
        let held = window.state_mut().session().get::<HeldTool>().copied();
        assert_eq!(held.and_then(|held| held.id), Some(id));
    }
    assert!(notes(&mut window).is_empty());
}

/// Selects one face of a new cube with a click. Returns the window with the place of this face in the view.
fn click_a_face() -> (Window, Pos2) {
    let mut window = edit_cube();
    press(&mut window, Modifiers::NONE, Key::Num3);
    let center = window.get_by_role_and_label(Role::Tab, "Scène").rect();
    let center = pos2(center.left() + 395.0, OVER.y);
    click_at(&mut window, center);
    assert_eq!(selected(&mut window, Domain::Face), 1);
    (window, center)
}

/// An operation that is held starts with a drag, as many times as the user wants. A click still selects.
#[test]
fn an_operation_is_held_as_a_tool() {
    let (mut window, face) = click_a_face();
    click(&mut window, "Extruder");
    drag(&mut window, face, vec2(0.0, -40.0));
    assert_eq!(counts(&mut window), [12, 20, 10]);
    drag(&mut window, face, vec2(0.0, -40.0));
    assert_eq!(counts(&mut window), [16, 28, 14]);
    undo(&mut window);
    assert_eq!(counts(&mut window), [12, 20, 10]);
    click_at(&mut window, pos2(320.0, 300.0));
    assert_eq!(selected(&mut window, Domain::Face), 0);
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::Escape);
    drag(&mut window, face, vec2(0.0, -40.0));
    assert_eq!(counts(&mut window), [12, 20, 10]);
    no_message(&window);
}

#[test]
fn a_loop_is_cut_with_a_click_of_its_tool() {
    let mut window = edit_cube();
    click(&mut window, "Boucle");
    click_at(&mut window, CORNER + vec2(0.0, 60.0));
    assert_eq!(counts(&mut window), [12, 20, 10]);
    let middle = |window: &mut Window| {
        let mesh = mesh(window);
        let selection = Selection::of(&mesh);
        mesh.position(selection.elements(Domain::Vertex).next().unwrap())
    };
    assert_eq!(middle(&mut window).y, 0.0);
    undo(&mut window);
    drag(&mut window, CORNER + vec2(0.0, 60.0), vec2(0.0, -40.0));
    assert_eq!(counts(&mut window), [12, 20, 10]);
    assert_ne!(middle(&mut window).y, 0.0);
    undo(&mut window);
    let edge = CORNER + vec2(0.0, 60.0);
    window.hover_at(edge);
    press(&mut window, Modifiers::COMMAND, Key::E);
    click_at(&mut window, edge);
    assert_eq!(counts(&mut window), [8, 12, 6]);
    click_at(&mut window, edge);
    assert_eq!(counts(&mut window), [12, 20, 10]);
    no_message(&window);
}

/// The loop is on the screen before anything is pressed, and the mesh is still the same.
#[test]
fn a_loop_is_seen_before_it_is_cut() {
    let edge = CORNER + vec2(0.0, 60.0);
    let _alone = crate::use_gpu_alone();
    for gpu in render_testing::all() {
        let mut window = crate::open_with_gpu(gpu);
        open_workspace(&mut window, MODELING);
        add_cube_to_edit(&mut window);
        click(&mut window, "Boucle");
        click(&mut window, HIDE_EXAMPLE);
        let mut seen = |place| {
            window.hover_at(place);
            window.run_steps(3);
            crate::picture(&mut window, gpu)
        };
        let [without, with] = [seen(pos2(330.0, 250.0)), seen(edge)];
        let pixels = without.pixels().zip(with.pixels());
        let changed = pixels.filter(|(a, b)| a.0[0].abs_diff(b.0[0]) > 40);
        let changed = changed.count();
        assert!(changed > 200, "only {changed} pixels changed");
        assert_eq!(counts(&mut window), [8, 12, 6]);
    }
}

#[test]
fn the_tools_that_select_follow_the_left_button() {
    let mut window = edit_cube();
    press(&mut window, Modifiers::ALT, Key::A);
    click(&mut window, "Cercle");
    drag(&mut window, CORNER, vec2(4.0, 0.0));
    assert_eq!(selected(&mut window, Domain::Vertex), 1);
    let ctrl = Modifiers::COMMAND;
    let away = CORNER + vec2(0.0, 1000.0);
    let line = [away, away, CORNER];
    drag_with(
        &mut window,
        PointerButton::Primary,
        ctrl,
        ctrl,
        &[CORNER; 2],
    );
    assert_eq!(selected(&mut window, Domain::Vertex), 0);
    let line = line.map(|at| at - vec2(4.0, 0.0));
    let from = [CORNER - vec2(100.0, 0.0)].into_iter().chain(line);
    let from: Vec<_> = from.collect();
    let none = Modifiers::NONE;
    drag_with(&mut window, PointerButton::Primary, none, none, &from);
    assert_eq!(selected(&mut window, Domain::Vertex), 1);
    press(&mut window, Modifiers::ALT, Key::A);
    window.hover_at(CORNER);
    window.run_steps(1);
    window.drag_at(CORNER);
    window.run_steps(1);
    window.drop_at(CORNER);
    window.run_steps(3);
    assert_eq!(selected(&mut window, Domain::Vertex), 1);
    press(&mut window, Modifiers::ALT, Key::A);
    click(&mut window, "Lasso");
    let around = [
        vec2(-40.0, -40.0),
        vec2(40.0, -40.0),
        vec2(40.0, 40.0),
        vec2(-40.0, 40.0),
    ];
    let around = around.map(|side| CORNER + side);
    drag_with(&mut window, PointerButton::Primary, none, none, &around);
    assert_eq!(selected(&mut window, Domain::Vertex), 1);
    no_message(&window);
}

/// What the user drags is selected first, instead of the rest, then follows the mouse.
#[test]
fn what_is_clicked_is_moved() {
    let mut window = edit_cube();
    let before = mesh(&mut window);
    press(&mut window, Modifiers::ALT, Key::A);
    click(&mut window, "Au clic");
    drag(&mut window, CORNER, vec2(0.0, 40.0));
    let after = mesh(&mut window);
    let moved = |vertex: &u32| before.position(*vertex) != after.position(*vertex);
    assert_eq!((0..8).filter(moved).count(), 1);
    assert_eq!(selected(&mut window, Domain::Vertex), 1);
    no_message(&window);
}

/// The point in the middle of the handles is held to no axis.
#[test]
fn the_middle_of_the_handles_resizes_everything() {
    let mut window = edit_cube();
    take_tool(&mut window, "Redimensionner");
    drag(&mut window, CENTER, vec2(74.0, 0.0));
    let [low, high] = bounds(&mesh(&mut window));
    let size = high - low;
    assert!(size.x > 1.2, "{size}");
    assert!(size.max_element() - size.min_element() < 1e-3, "{size}");
    no_message(&window);
}

/// A plane has no height: it is there as soon as its base is.
#[test]
fn a_plane_is_drawn_in_one_drag() {
    let mut window = open_modeling();
    window.hover_at(OVER);
    choose_with_the_mouse(&mut window, "Plan");
    click_at(&mut window, OVER);
    drag(&mut window, OVER + vec2(-150.0, 180.0), vec2(120.0, 40.0));
    wait(&mut window);
    let object = main_object(&mut window);
    let place = *window.state().world().get::<Transform>(object).unwrap();
    assert_eq!(place.scale.y, 1.0);
    assert!(place.translation.y.abs() < 1e-4, "{place:?}");
    let held = window.state_mut().session().get::<HeldTool>().copied();
    assert_eq!(held.and_then(|held| held.id), Some("draw_tools.shape"));
    no_message(&window);
}

#[test]
fn a_shape_is_added_from_the_panel_to_the_edited_mesh() {
    let mut window = edit_cube();
    click(&mut window, "Ajouter");
    assert!(window.query_by_label("Cage").is_none());
    click(&mut window, "Plan");
    wait(&mut window);
    assert_eq!(counts(&mut window), [12, 16, 7]);
    assert!(window.query_by_label("Icosphère").is_none());
    no_message(&window);
}

/// What the user chooses before they use a tool is there each time that they do.
#[test]
fn a_tool_keeps_its_settings() {
    let mut window = edit_cube();
    click(&mut window, "Boucle");
    write_number(&mut window, "Coupes", "3");
    let edge = CORNER + vec2(0.0, 60.0);
    for _ in 0..2 {
        click_at(&mut window, edge);
        assert_eq!(counts(&mut window), [20, 36, 18]);
        undo(&mut window);
    }
    window.hover_at(edge);
    press(&mut window, Modifiers::COMMAND, Key::R);
    click_at(&mut window, edge);
    click_at(&mut window, edge);
    assert_eq!(counts(&mut window), [12, 20, 10], "the key has its own");
    no_message(&window);
}

/// The tools that plugins bring have the settings of their operation too.
#[test]
fn a_cut_in_two_can_be_filled() {
    let mut window = edit_cube();
    press(&mut window, Modifiers::NONE, Key::A);
    click(&mut window, "Couper en deux");
    click_box(&mut window, "Remplir la coupe");
    click_box(&mut window, "Enlever ce qui est devant");
    drag(&mut window, CORNER + vec2(-250.0, 60.0), vec2(500.0, 0.0));
    assert_eq!(counts(&mut window), [8, 12, 6]);
    no_message(&window);
}

/// A drawn shape gets its settings before, without those that the mouse gives.
#[test]
fn a_shape_is_drawn_with_its_settings() {
    let mut window = open_modeling();
    choose_with_the_mouse(&mut window, "Cylindre");
    assert!(window.query_by_label("Hauteur").is_none());
    write_number(&mut window, "Sommets", "6");
    let from = OVER + vec2(-150.0, 180.0);
    draw_shape(&mut window, from, vec2(120.0, 40.0), vec2(0.0, -60.0));
    assert_eq!(counts(&mut window)[0], 12);
    no_message(&window);
}

/// What a box does to the selection can be chosen, and the keys still win. Other tools do not follow it.
#[test]
fn a_box_has_the_effect_that_is_chosen() {
    let mut window = edit_cube();
    press(&mut window, Modifiers::NONE, Key::A);
    let start = CORNER - vec2(40.0, 40.0);
    let around = |window: &mut Window, effect: &str| {
        choose_in(window, "Effet", effect);
        drag(window, start, vec2(80.0, 80.0));
        selected(window, Domain::Vertex)
    };
    assert_eq!(around(&mut window, "Retirer"), 7);
    assert_eq!(around(&mut window, "Inverser"), 8);
    assert_eq!(around(&mut window, "Croiser"), 1);
    window.hover_at(OVER);
    press(&mut window, Modifiers::ALT, Key::A);
    assert_eq!(around(&mut window, "Croiser"), 0);
    assert_eq!(around(&mut window, "Ajouter"), 1);
    assert_eq!(around(&mut window, "Croiser"), 1);
    let box_with = |window: &mut Window, keys: Modifiers| {
        let line = [start, start + vec2(80.0, 80.0)];
        drag_with(window, PointerButton::Primary, keys, keys, &line);
        selected(window, Domain::Vertex)
    };
    assert_eq!(box_with(&mut window, Modifiers::COMMAND), 0);
    assert_eq!(box_with(&mut window, Modifiers::SHIFT), 1);
    press(&mut window, Modifiers::ALT, Key::A);
    click(&mut window, "Déplacer");
    assert_eq!(box_with(&mut window, Modifiers::NONE), 1);
    no_message(&window);
}

/// A circle replaces the selection as soon as it is pressed, then adds to it. It has its own effect.
#[test]
fn a_circle_has_the_effect_that_is_chosen() {
    let mut window = edit_cube();
    press(&mut window, Modifiers::NONE, Key::A);
    click(&mut window, "Cercle");
    drag(&mut window, CORNER, vec2(4.0, 0.0));
    assert_eq!(selected(&mut window, Domain::Vertex), 1);
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::A);
    choose_in(&mut window, "Effet", "Retirer");
    drag(&mut window, CORNER, vec2(4.0, 0.0));
    assert_eq!(selected(&mut window, Domain::Vertex), 7);
    write_number(&mut window, "Rayon", "1000");
    drag(&mut window, CENTER, vec2(4.0, 0.0));
    assert!(
        selected(&mut window, Domain::Vertex) <= 1,
        "only what is hidden stays"
    );
    no_message(&window);
}

/// What tools share, such as how far a move reaches, is also for the keys.
#[test]
fn a_shared_setting_is_for_the_keys_too() {
    let mut window = edit_cube();
    let before = mesh(&mut window);
    click_at(&mut window, CORNER);
    click(&mut window, "Déplacer");
    click(&mut window, "Autour de la sélection");
    write_number(&mut window, "Rayon", "3");
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::G);
    window.hover_at(OVER + vec2(60.0, 0.0));
    window.run_steps(1);
    press(&mut window, Modifiers::NONE, Key::Enter);
    let after = mesh(&mut window);
    let moved = |vertex: &u32| before.position(*vertex) != after.position(*vertex);
    assert!((0..8).filter(moved).count() > 1);
    no_message(&window);
}

/// The button can go down and up in a single slow frame.
#[test]
fn a_handle_that_is_released_at_once_changes_nothing() {
    let handles = [("Cage de taille", CORNER), ("Redimensionner", CENTER)];
    for (tool, place) in handles {
        let mut window = edit_cube();
        take_tool(&mut window, tool);
        let before = mesh(&mut window);
        window.hover_at(place);
        window.run_steps(1);
        for pressed in [true, false] {
            window.input_mut().events.push(Event::PointerButton {
                pos: place,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
        window.run_steps(4);
        assert!(Arc::ptr_eq(&mesh(&mut window), &before), "{tool}");
        no_message(&window);
    }
}

/// The corner on the left of the closest one, on the top of a cube that is looked at.
const NEXT_CORNER: Pos2 = pos2(369.0, 314.0);

/// Makes what moves stick to something, and to nothing else.
///
/// # Arguments
///
/// * `window` - The window.
/// * `target` - What it sticks to.
fn stick_to(window: &mut Window, target: &str) {
    choose_above(window, "Aimant", Role::CheckBox, target);
}

/// Moves the corner of a cube with the mouse, almost onto the next one.
///
/// # Arguments
///
/// * `window` - The window.
fn move_corner(window: &mut Window) -> [Arc<EditMesh>; 2] {
    click_at(window, CORNER);
    let before = mesh(window);
    window.hover_at(CORNER);
    window.run_steps(1);
    press(window, Modifiers::NONE, Key::G);
    window.hover_at(NEXT_CORNER + vec2(6.0, 4.0));
    window.run_steps(2);
    press(window, Modifiers::NONE, Key::Enter);
    [before, mesh(window)]
}

#[test]
fn a_corner_stops_on_another_one() {
    let mut window = edit_cube();
    let is_doubled = |mesh: &EditMesh| {
        let place = Vec3::new(-0.5, 0.5, 0.5);
        let there = mesh.positions().iter();
        there.filter(|it| it.distance(place) < 1e-5).count() == 2
    };
    let [_, free] = move_corner(&mut window);
    assert!(!is_doubled(&free), "the magnet is off");
    undo(&mut window);
    stick_to(&mut window, "Sommet");
    let [_, held] = move_corner(&mut window);
    assert!(is_doubled(&held), "{:?}", held.positions());
    no_message(&window);
}

/// A copy of the cube stops with a corner on one of the first cube.
#[test]
fn an_object_stops_on_another_one() {
    let mut window = edit_cube();
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::Tab);
    stick_to(&mut window, "Sommet");
    window.hover_at(OVER);
    press(&mut window, Modifiers::SHIFT, Key::D);
    for key in [Key::X, Key::Num3, Key::Enter, Key::G] {
        press(&mut window, Modifiers::NONE, key);
    }
    window.hover_at(NEXT_CORNER + vec2(6.0, 4.0));
    window.run_steps(2);
    press(&mut window, Modifiers::NONE, Key::Enter);
    let copy = main_object(&mut window);
    let place = window.state().world().get::<Transform>(copy).unwrap();
    let corner = Vec3::new(-0.5, 0.5, 0.5) - place.translation;
    assert!(place.translation.distance(Vec3::X * 3.0) > 1.0);
    assert!((corner.abs() - 0.5).abs().max_element() < 1e-5, "{corner}");
    no_message(&window);
}

/// The magnet can be turned on once the object is far from where it was.
#[test]
fn a_magnet_that_comes_late_stops_at_the_same_place() {
    let place = |is_late: bool| {
        let mut window = edit_cube();
        window.hover_at(OVER);
        press(&mut window, Modifiers::NONE, Key::Tab);
        stick_to(&mut window, "Sommet");
        let settings = window.state_mut().session();
        settings.get_or_default::<ToolSettings>().is_snapping = false;
        window.hover_at(OVER);
        press(&mut window, Modifiers::SHIFT, Key::D);
        for key in [Key::X, Key::Num3, Key::Enter, Key::G] {
            press(&mut window, Modifiers::NONE, key);
        }
        let set = |window: &mut Window| {
            let settings = window.state_mut().session();
            settings.get_or_default::<ToolSettings>().is_snapping = true;
        };
        if !is_late {
            set(&mut window);
        }
        window.hover_at(OVER + vec2(120.0, 90.0));
        window.run_steps(2);
        set(&mut window);
        window.hover_at(NEXT_CORNER + vec2(6.0, 4.0));
        window.run_steps(2);
        press(&mut window, Modifiers::NONE, Key::Enter);
        let copy = main_object(&mut window);
        let world = window.state().world();
        world.get::<Transform>(copy).unwrap().translation
    };
    let (late, early) = (place(true), place(false));
    assert!(late.distance(early) < 1e-5, "{late} is not {early}");
    assert!(late.distance(Vec3::X * 3.0) > 1.0);
}

/// A copy of a corner goes on another corner of what stays there.
#[test]
fn a_copy_stops_on_its_original() {
    let mut window = edit_cube();
    stick_to(&mut window, "Sommet");
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::A);
    press(&mut window, Modifiers::SHIFT, Key::D);
    window.hover_at(NEXT_CORNER + vec2(6.0, 4.0));
    window.run_steps(2);
    press(&mut window, Modifiers::NONE, Key::Enter);
    let mesh = mesh(&mut window);
    let place = Vec3::new(-0.5, 0.5, 0.5);
    let there = mesh.positions().iter();
    let there = there.filter(|it| it.distance(place) < 1e-5).count();
    assert_eq!((mesh.count(Domain::Vertex), there), (16, 2));
}

/// A size does not follow the magnet, whatever is under the mouse.
#[test]
fn only_what_goes_somewhere_stops_on_a_mesh() {
    let mut window = edit_cube();
    let sized = |window: &mut Window| {
        click_at(window, CORNER);
        window.hover_at(CORNER);
        press(window, Modifiers::COMMAND, Key::B);
        window.hover_at(NEXT_CORNER + vec2(6.0, 4.0));
        window.run_steps(2);
        press(window, Modifiers::NONE, Key::Enter);
        let after = mesh(window);
        undo(window);
        after
    };
    let free = sized(&mut window);
    stick_to(&mut window, "Grille");
    let settings = window.state_mut().session();
    settings.get_or_default::<ToolSettings>().snap.distance = 1e-6;
    let held = sized(&mut window);
    let places = free.positions().iter().zip(held.positions());
    assert!(places.clone().all(|(a, b)| a.distance(*b) < 1e-3));
}

/// Another button of the toolbar takes the place of the window that is open.
#[test]
fn a_window_does_not_stay_under_another_menu() {
    let mut window = edit_cube();
    let list = |window: &mut Window, name: &str| {
        window.get_by_role_and_label(Role::ComboBox, name).click();
        window.run_steps(3);
    };
    list(&mut window, "Influence");
    assert!(window.query_by_label("Constante").is_none());
    window
        .get_by_role_and_label(Role::CheckBox, "Entraîner ce qui est autour")
        .click();
    window.run_steps(3);
    press(&mut window, Modifiers::NONE, Key::Escape);
    list(&mut window, "Influence");
    assert!(window.query_by_label("Atténuation").is_some());
    list(&mut window, "Pivot");
    assert!(window.query_by_label("Atténuation").is_none());
    assert!(window.query_by_label("Centre de la boîte").is_some());
}

#[test]
fn both_sides_of_a_mesh_move_at_once() {
    let mut window = edit_cube();
    choose_above(&mut window, "Symétrie", Role::CheckBox, "Axe X");
    let [before, after] = move_corner(&mut window);
    let moved = |from: Vec3| {
        let index = before.positions().iter().position(|it| *it == from);
        after.positions()[index.unwrap()] - from
    };
    let [right, left] = [0.5, -0.5].map(|x| moved(Vec3::new(x, 0.5, 0.5)));
    assert!(right.length() > 0.1);
    assert!(left.distance(right * Vec3::new(-1.0, 1.0, 1.0)) < 1e-5);
    no_message(&window);
}

#[test]
fn what_grows_goes_away_from_the_pivot() {
    let mut window = edit_cube();
    let start = bounds(&mesh(&mut window));
    window
        .state_mut()
        .session()
        .insert(Cursor::at(Vec3::splat(-0.5)));
    let grown = |window: &mut Window| {
        window.hover_at(OVER);
        press(window, Modifiers::NONE, Key::A);
        for key in [Key::S, Key::Num2, Key::Enter] {
            press(window, Modifiers::NONE, key);
        }
        let grown = bounds(&mesh(window));
        undo(window);
        grown
    };
    let around_middle = grown(&mut window);
    assert_eq!(around_middle, start.map(|corner| corner * 2.0));
    choose_above(&mut window, "Pivot", Role::Button, "Curseur 3D");
    let around_cursor = grown(&mut window);
    assert_eq!(around_cursor, [Vec3::splat(-0.5), Vec3::splat(1.5)]);
    no_message(&window);
}

/// The objects also go away from each other.
#[test]
fn objects_grow_from_the_same_point() {
    let mut window = edit_cube();
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::Tab);
    let first = main_object(&mut window);
    press(&mut window, Modifiers::SHIFT, Key::D);
    for key in [Key::X, Key::Num2, Key::Enter] {
        press(&mut window, Modifiers::NONE, key);
    }
    let second = main_object(&mut window);
    window.state_mut().selection().toggle(first);
    window.run_steps(1);
    window.hover_at(OVER);
    for key in [Key::S, Key::Num2, Key::Enter] {
        press(&mut window, Modifiers::NONE, key);
    }
    let place = |object| {
        let world = window.state().world();
        *world.get::<Transform>(object).unwrap()
    };
    assert_eq!(place(first).translation, Vec3::X * -1.0);
    assert_eq!(place(second).translation, Vec3::X * 3.0);
    assert_eq!(place(second).scale, Vec3::splat(2.0));
    no_message(&window);
}

/// A list in the window of the options does not close it.
#[test]
fn the_curve_of_the_spread_is_chosen_in_its_window() {
    let mut window = edit_cube();
    let list = |window: &mut Window| {
        let button = window.get_by_role_and_label(Role::ComboBox, "Influence");
        button.click();
        window.run_steps(3);
    };
    choose_above(
        &mut window,
        "Influence",
        Role::CheckBox,
        "Entraîner ce qui est autour",
    );
    list(&mut window);
    click(&mut window, "Atténuation");
    window.run_steps(20);
    click(&mut window, "Linéaire");
    press(&mut window, Modifiers::NONE, Key::Escape);
    press(&mut window, Modifiers::NONE, Key::Escape);
    list(&mut window);
    write_number(&mut window, "Rayon", "3");
    let kept = window.state_mut().session().get::<KeptSettings>().unwrap();
    let spread = &kept.0["spread"];
    assert_eq!(spread["fade"], "Linear");
    assert_eq!(spread["radius"], 3.0);
    no_message(&window);
}

/// Opens the list of what is seen. The mouse is out of the list, since it opens the lines that it is over.
///
/// # Arguments
///
/// * `window` - The window.
fn open_what_is_seen(window: &mut Window) {
    let list = window.get_by_role_and_label(Role::ComboBox, "Affichage");
    let place = list.rect().center();
    click_at(window, place);
}

/// Opens the options of what is seen, and clicks on a box to check.
///
/// # Arguments
///
/// * `window` - The window.
/// * `name` - What is next to the box.
pub fn show(window: &mut Window, name: &str) {
    open_what_is_seen(window);
    let group = match name {
        "Des faces" => Some("Normales"),
        "Coutures" => Some("Arêtes marquées"),
        _ => None,
    };
    if let Some(group) = group {
        click(window, group);
    }
    window.get_by_role_and_label(Role::CheckBox, name).click();
    window.run_steps(2);
    window.key_press(Key::Escape);
    window.run_steps(2);
}

#[test]
fn the_elements_are_counted_below_the_panels() {
    let mut window = edit_cube();
    window.hover_at(OVER);
    press(&mut window, Modifiers::ALT, Key::A);
    let none = "Sommets 0 / 8   Arêtes 0 / 12   Faces 0 / 6   Triangles 12";
    let counts = window.get_by_label(none).rect();
    assert!(counts.top() > 888.0, "{counts}");
    assert!(counts.right() > 1410.0, "{counts}");
    click_at(&mut window, CORNER);
    let one = "Sommets 1 / 8   Arêtes 0 / 12   Faces 0 / 6   Triangles 12";
    assert!(window.query_by_label(one).is_some());
    show(&mut window, "Compteurs");
    assert!(window.query_by_label(one).is_none());
    show(&mut window, "Compteurs");
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::Tab);
    wait(&mut window);
    let object = "Objets 1   Sommets 8   Triangles 12";
    assert!(window.query_by_label(object).is_some());
}

/// It is only a way to look: nothing changes in the mesh.
#[test]
fn the_list_of_what_is_seen_keeps_the_choices() {
    let mut window = edit_cube();
    let before = mesh(&mut window);
    show(&mut window, "Des faces");
    show(&mut window, "Coutures");
    open_what_is_seen(&mut window);
    let is_checked = |window: &Window, name| {
        let check = window.get_by_role_and_label(Role::CheckBox, name);
        check.accesskit_node().toggled() == Some(Toggled::True)
    };
    click(&mut window, "Normales");
    let shown = ["Des faces", "Des sommets"].map(|name| is_checked(&window, name));
    assert_eq!(shown, [true, false]);
    click(&mut window, "Arêtes marquées");
    let shown = ["Coutures", "Plis"].map(|name| is_checked(&window, name));
    assert_eq!(shown, [false, true]);
    assert!(Arc::ptr_eq(&mesh(&mut window), &before));
    no_message(&window);
}

/// Chooses what to look for in the mesh, in the list of what is seen.
///
/// # Arguments
///
/// * `window` - The window.
/// * `name` - What to look for.
fn look_for(window: &mut Window, name: &str) {
    open_what_is_seen(window);
    click(window, "Défaut à montrer");
    click_last(window, name);
    window.key_press(Key::Escape);
    wait(window);
}

/// Clicks on what has a name and was drawn last, such as a line of the menu that is open.
///
/// # Arguments
///
/// * `window` - The window.
/// * `name` - The name.
fn click_last(window: &mut Window, name: &str) {
    let named = window.query_all_by_label(name);
    named.last().expect("it is in the window").click();
    window.run_steps(2);
}

#[test]
fn what_is_wrong_in_a_mesh_is_found_again_when_it_changes() {
    let mut window = edit_cube();
    look_for(&mut window, "Surplombs");
    assert!(window.query_by_label("Faces : 1").is_some());
    look_for(&mut window, "Intersections");
    assert!(window.query_by_label("Rien n'a été trouvé.").is_some());
    look_for(&mut window, "Plis serrés");
    assert!(window.query_by_label("Rien n'a été trouvé.").is_some());
    look_for(&mut window, "Surplombs");
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::A);
    press(&mut window, Modifiers::NONE, Key::X);
    click(&mut window, "Supprimer les faces");
    wait(&mut window);
    assert!(window.query_by_label("Rien n'a été trouvé.").is_some());
    look_for(&mut window, "Aucun");
    assert!(window.query_by_label("Rien n'a été trouvé.").is_none());
}

/// The longest list fits on a screen.
#[test]
fn the_list_of_the_mesh_fits_on_a_screen() {
    let mut window = edit_cube();
    click(&mut window, "Maillage");
    let line = |name| window.get_by_role_and_label(Role::Button, name).rect();
    assert!(line("Supprimer").bottom() < 850.0);
    no_message(&window);
}

/// Goes back to the objects.
///
/// # Arguments
///
/// * `window` - The window, where a mesh is edited.
fn leave_the_mesh(window: &mut Window) {
    window.hover_at(OVER);
    press(window, Modifiers::NONE, Key::Tab);
}

/// The list shows how light goes over the object now, and changes it.
#[test]
fn the_shading_is_chosen_in_the_list_of_the_object() {
    let mut window = edit_cube();
    leave_the_mesh(&mut window);
    let choices = ["Ombrage plat", "Lisser selon l'angle", "Ombrage lisse"];
    let chosen = |window: &Window| {
        choices.map(|name| {
            let line = beside_the_hierarchy(window, name);
            line.accesskit_node().toggled() == Some(Toggled::True)
        })
    };
    click(&mut window, "Objet");
    assert_eq!(chosen(&window), [true, false, false]);
    click(&mut window, "Lisser selon l'angle");
    wait(&mut window);
    click(&mut window, "Objet");
    assert_eq!(chosen(&window), [false, true, false]);
    click(&mut window, "Ombrage plat");
    wait(&mut window);
    click(&mut window, "Objet");
    assert_eq!(chosen(&window), [true, false, false]);
    no_message(&window);
}

/// The sharp edges are those of the shape that is drawn, unless the user wants them to stay in the mesh.
#[test]
fn the_angle_of_the_shading_is_chosen_in_the_view() {
    const SHARP: &str = "sharp";
    let sharp = |mesh: &EditMesh| {
        let marks = mesh.values::<bool>(Domain::Edge, SHARP);
        marks.map_or(0, |marks| marks.iter().filter(|it| **it).count())
    };
    let drawn = |window: &mut Window| {
        let object = main_object(window);
        let modified = window.state().world().resource::<ModifiedMeshes>().unwrap();
        modified
            .0
            .get(&object)
            .map(|modified| sharp(&modified.mesh))
    };
    let mut window = edit_cube();
    leave_the_mesh(&mut window);
    click(&mut window, "Objet");
    click(&mut window, "Lisser selon l'angle");
    wait(&mut window);
    assert_eq!(sharp(&mesh(&mut window)), 0);
    assert_eq!(drawn(&mut window), Some(12));
    write_number(&mut window, "Angle", "100");
    wait(&mut window);
    assert_eq!(drawn(&mut window), Some(0));
    write_number(&mut window, "Angle", "40");
    click_box(&mut window, "Refaire quand la forme change");
    wait(&mut window);
    assert_eq!(sharp(&mesh(&mut window)), 12);
    let object = main_object(&mut window);
    assert_eq!(modifiers_of(window.state().world(), object), []);
    undo(&mut window);
    wait(&mut window);
    assert_eq!(sharp(&mesh(&mut window)), 0);
    assert_eq!(drawn(&mut window), Some(12));
    no_message(&window);
}

/// An angle that leaves no sharp edge makes the mesh as if it was smooth everywhere.
#[test]
fn the_angle_stays_in_the_view_without_any_sharp_edge() {
    let mut window = edit_cube();
    leave_the_mesh(&mut window);
    click(&mut window, "Objet");
    click(&mut window, "Lisser selon l'angle");
    wait(&mut window);
    click_box(&mut window, "Refaire quand la forme change");
    wait(&mut window);
    write_number(&mut window, "Angle", "120");
    wait(&mut window);
    let has_angle = |window: &Window| {
        let angle = window.query_by_role_and_label(Role::SpinButton, "Angle");
        angle.is_some()
    };
    assert!(has_angle(&window), "the angle can still be changed");
    click(&mut window, "Objet");
    click(&mut window, "Ombrage lisse");
    wait(&mut window);
    assert!(!has_angle(&window), "there is no angle anymore");
    no_message(&window);
}

/// The menu of the right button does the same as the list.
#[test]
fn choosing_the_same_shading_again_keeps_its_angle() {
    const MODIFIER: &str = "modifier.smooth_by_angle";
    let mut window = edit_cube();
    leave_the_mesh(&mut window);
    click(&mut window, "Objet");
    click(&mut window, "Lisser selon l'angle");
    wait(&mut window);
    write_number(&mut window, "Angle", "1");
    wait(&mut window);
    window.hover_at(OVER);
    for key in [Key::G, Key::Y, Key::Num9, Key::Enter] {
        press(&mut window, Modifiers::NONE, key);
    }
    press_keypad(&mut window, Modifiers::NONE, KeypadKey::Point);
    let object = main_object(&mut window);
    let settings = |window: &Window| {
        let world = window.state().world();
        let modifiers = modifiers_of(world, object).into_iter();
        let kinds = modifiers.map(|it| format!("{:?}", world.save_component(it, MODIFIER)));
        kinds.collect::<Vec<_>>()
    };
    let before = settings(&window);
    assert_eq!(before.len(), 1);
    let choose = |window: &mut Window, choice| {
        window.hover_at(CENTER);
        window.run_steps(1);
        for pressed in [true, false] {
            window.event(egui_button(CENTER, PointerButton::Secondary, pressed));
            window.run_steps(2);
        }
        beside_the_hierarchy(window, choice).click();
        wait(window);
        assert_eq!(main_object(window), object);
    };
    choose(&mut window, "Lisser selon l'angle");
    assert_eq!(settings(&window), before);
    choose(&mut window, "Ombrage lisse");
    assert!(settings(&window).is_empty());
    choose(&mut window, "Lisser selon l'angle");
    assert_eq!(settings(&window).len(), 1);
    no_message(&window);
}

/// The settings of what was just done are over the view, whatever the tab beside it.
#[test]
fn cuts_are_chosen_after_a_subdivision() {
    let mut window = edit_cube();
    press(&mut window, Modifiers::NONE, Key::A);
    open_tab(&mut window, "Modificateurs");
    choose(&mut window, "Arête", "Subdiviser");
    wait(&mut window);
    assert_eq!(counts(&mut window), [26, 48, 24]);
    write_number(&mut window, "Coupes", "3");
    finish_tasks(&mut window);
    assert_eq!(counts(&mut window), [98, 192, 96]);
    undo(&mut window);
    assert_eq!(counts(&mut window), [26, 48, 24]);
    no_message(&window);
}

/// The box takes the room that its settings need, even after one that had fewer of them.
#[test]
fn the_box_of_an_operation_grows() {
    let mut window = edit_cube();
    press(&mut window, Modifiers::NONE, Key::A);
    choose(&mut window, "Arête", "Subdiviser");
    wait(&mut window);
    let place = title(&window, "Subdiviser").rect();
    click(&mut window, "Subdiviser");
    assert!(window.query_by_label("Coupes").is_none());
    click(&mut window, "Subdiviser");
    assert_eq!(title(&window, "Subdiviser").rect(), place);
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::Num3);
    click(&mut window, "Face");
    click_last(&mut window, "Incruster");
    window.run_steps(6);
    press(&mut window, Modifiers::NONE, Key::Enter);
    wait(&mut window);
    window.run_steps(3);
    let last = window.get_by_label("Chaque face séparément").rect();
    assert!(last.bottom() < 850.0, "{last}");
    no_message(&window);
}

/// What was asked for before an undo is not done after a redo.
#[test]
fn an_undo_forgets_the_new_settings() {
    let mut window = edit_cube();
    press(&mut window, Modifiers::NONE, Key::A);
    choose(&mut window, "Arête", "Subdiviser");
    finish_tasks(&mut window);
    let (is_free, _blocked) = block_tasks(&window);
    write_number(&mut window, "Coupes", "3");
    undo(&mut window);
    assert_eq!(counts(&mut window), [8, 12, 6]);
    is_free.store(true, Ordering::Relaxed);
    press(&mut window, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    finish_tasks(&mut window);
    window.run_steps(4);
    assert_eq!(counts(&mut window), [26, 48, 24]);
}

/// The key would delete the whole object from there.
#[test]
fn a_key_over_the_box_does_not_reach_the_object() {
    let mut window = edit_cube();
    let object = main_object(&mut window);
    let place = window.get_by_role_and_label(Role::SpinButton, "Taille");
    let place = place.rect().center();
    window.hover_at(place);
    press(&mut window, Modifiers::NONE, Key::Delete);
    assert!(window.state().world().is_alive(object));
}

/// A point of the front of the cube that [`edit_cube`] adds, away from the handles of this face.
const FRONT: Pos2 = pos2(480.0, 450.0);

/// The button that closes the example of a tool.
const HIDE_EXAMPLE: &str = "Masquer l'exemple";

/// What the picture of an example is called.
const EXAMPLE: &str = "Exemple de l'outil";

/// Selects the front of a cube.
pub fn select_front() -> Window {
    let mut window = edit_cube();
    press(&mut window, Modifiers::ALT, Key::A);
    press(&mut window, Modifiers::NONE, Key::Num3);
    click_at(&mut window, FRONT);
    assert_eq!(selected(&mut window, Domain::Face), 1);
    window
}

/// Selects the front of a cube, and holds a tool without its example, which may be over the handles.
///
/// # Arguments
///
/// * `name` - The tool.
pub fn hold_on_front(name: &str) -> Window {
    let mut window = select_front();
    click(&mut window, name);
    hide_example(&mut window);
    window.run_steps(1);
    window
}

/// The panel of the tool lets the user choose what it does with the selection, and gives the settings of this.
#[test]
fn a_tool_has_several_ways_to_work() {
    let ways = [
        ("Extruder", [12, 20, 10], 1),
        ("Extruder chaque face", [12, 20, 10], 1),
        ("Extruder selon les normales", [12, 20, 10], 1),
        ("Extruder sans arêtes en trop", [8, 12, 6], 1),
        ("Extruder seulement les arêtes", [12, 20, 10], 0),
        ("Extruder seulement les sommets", [12, 16, 6], 0),
        ("Répéter l'extrusion", [20, 36, 18], 1),
    ];
    for (way, expected, faces) in ways {
        let mut window = hold_on_front("Extruder");
        if way != "Extruder" {
            choose_in(&mut window, "Méthode", way);
        }
        drag(&mut window, OVER, vec2(-60.0, 60.0));
        wait(&mut window);
        assert_eq!(counts(&mut window), expected, "{way}");
        assert_eq!(selected(&mut window, Domain::Face), faces, "{way}");
        no_message(&window);
    }
}

#[test]
fn an_extrusion_can_keep_its_faces() {
    let mut window = hold_on_front("Extruder");
    click_box(&mut window, "Garder les faces d'origine");
    drag(&mut window, OVER, vec2(-60.0, 60.0));
    wait(&mut window);
    assert_eq!(counts(&mut window), [12, 20, 11]);
}

/// The method that is chosen for faces is not there for vertices: the tool does the usual one meanwhile.
#[test]
fn a_way_of_faces_waits_until_they_are_selected() {
    let mut window = hold_on_front("Extruder");
    choose_in(&mut window, "Méthode", "Extruder sans arêtes en trop");
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::Num1);
    window.run_steps(2);
    let shown = |window: &Window| {
        let field = window.get_by_role_and_label(Role::ComboBox, "Méthode");
        field.value().unwrap_or_default()
    };
    assert_eq!(shown(&window), "Extruder");
    press(&mut window, Modifiers::NONE, Key::Num3);
    window.run_steps(2);
    assert_eq!(shown(&window), "Extruder sans arêtes en trop");
}

/// The keys open the list for any element, and the usual tool stays as it was.
#[test]
fn the_ways_to_extrude_have_their_keys() {
    let mut window = edit_cube();
    press(&mut window, Modifiers::ALT, Key::A);
    click_at(&mut window, CORNER);
    window.hover_at(OVER);
    press(&mut window, Modifiers::ALT, Key::E);
    assert!(!is_shown(&window, "Extruder chaque face"));
    click(&mut window, "Extruder seulement les sommets");
    window.hover_at(OVER + vec2(40.0, 0.0));
    press(&mut window, Modifiers::NONE, Key::Enter);
    wait(&mut window);
    assert_eq!(counts(&mut window), [9, 13, 6]);
}

#[test]
fn a_bevel_is_for_edges_or_for_vertices() {
    let mut window = edit_cube();
    press(&mut window, Modifiers::ALT, Key::A);
    click_at(&mut window, CORNER);
    click(&mut window, "Biseauter");
    choose_in(&mut window, "Méthode", "Biseauter les sommets");
    drag(&mut window, OVER, vec2(-40.0, 40.0));
    wait(&mut window);
    assert_eq!(counts(&mut window), [10, 15, 7]);
}

/// With O, the band goes on the sides of the cube instead of the front.
#[test]
fn a_key_changes_what_follows_the_mouse() {
    for (keys, in_front) in [(&[][..], 8), (&[Key::O], 4), (&[Key::O, Key::O], 8)] {
        let mut window = hold_on_front("Extruder");
        window.hover_at(OVER);
        press(&mut window, Modifiers::NONE, Key::I);
        window.hover_at(OVER - vec2(60.0, -40.0));
        window.run_steps(2);
        for key in keys {
            press(&mut window, Modifiers::NONE, *key);
        }
        press(&mut window, Modifiers::NONE, Key::Enter);
        wait(&mut window);
        assert_eq!(counts(&mut window), [12, 20, 10]);
        let mesh = mesh(&mut window);
        let is_in_front = |place: &&Vec3| (place.z - 0.5).abs() < 1e-5;
        let front = mesh.positions().iter().filter(is_in_front).count();
        assert_eq!(front, in_front, "{keys:?}");
    }
}

/// Where the stem of an extrusion is, for the face at the front.
const STEM: Pos2 = pos2(486.0, 626.0);

/// The button at the end of the stem pulls the face where it looks. The keys hold it to another axis.
#[test]
fn the_stem_of_an_extrusion_follows_the_face() {
    let ways = [
        (vec2(-60.0, 35.0), None, Vec3::Z),
        (vec2(60.0, 60.0), Some(Key::X), Vec3::X),
        (vec2(40.0, -60.0), Some(Key::Y), Vec3::Y),
    ];
    for (moved, key, axis) in ways {
        let mut window = hold_on_front("Extruder");
        drag_holding(&mut window, STEM, moved, key);
        wait(&mut window);
        assert_eq!(counts(&mut window), [12, 20, 10]);
        let session = window.state_mut().session();
        let offset = &session.get::<LastOperation>().unwrap().settings["offset"];
        let number = |axis: usize| offset[axis].as_f64().unwrap() as f32;
        let offset = Vec3::from_array([0, 1, 2].map(number));
        assert!(offset.dot(axis) > 0.05, "{offset} along {axis}");
        assert!(offset.reject_from(axis).length() < 1e-4, "{offset}");
        no_message(&window);
    }
}

/// An inset goes towards the middle of the face.
#[test]
fn a_drag_insets_a_face() {
    let mut window = hold_on_front("Incruster");
    drag(&mut window, pos2(631.0, 585.0), vec2(-90.0, 0.0));
    wait(&mut window);
    assert_eq!(counts(&mut window), [12, 20, 10]);
    let session = window.state_mut().session();
    let thickness = &session.get::<LastOperation>().unwrap().settings["thickness"];
    assert!(thickness.as_f64().unwrap() > 0.1, "{thickness}");
    no_message(&window);
}

#[test]
fn a_click_on_a_handle_selects_as_beside_it() {
    let mut window = hold_on_front("Extruder");
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::A);
    assert_eq!(selected(&mut window, Domain::Face), 6);
    click_at(&mut window, pos2(CENTER.x, CENTER.y - 88.0));
    assert_eq!(counts(&mut window), [8, 12, 6]);
    assert_eq!(selected(&mut window, Domain::Face), 1);
    no_message(&window);
}

/// What the user chose stays when they open the editor again.
#[test]
fn the_example_of_a_tool_is_closed_and_comes_back() {
    let is_there = |window: &Window| is_shown(window, HIDE_EXAMPLE);
    let is_kept = |window: &Window| {
        let kept = |data: &mut IdTypeMap| data.get_persisted(Id::unique("modeling.lessons"));
        window.ctx.data_mut(kept)
    };
    let mut window = hold_on_front("Extruder");
    assert!(!is_there(&window));
    assert_eq!(is_kept(&window), Some(false));
    show(&mut window, "Exemple de l'outil");
    window.run_steps(1);
    assert!(is_there(&window));
    assert_eq!(is_kept(&window), Some(true));
    assert_eq!(counts(&mut window), [8, 12, 6]);
    click(&mut window, "Boîte");
    window.run_steps(1);
    assert!(!is_there(&window));
    no_message(&window);
}

/// Each tool can be used at any time of its example.
#[test]
fn every_tool_plays_its_example() {
    /// Enough for the whole example.
    const STEPS: usize = 18;
    let tools = [
        "Extruder",
        "Incruster",
        "Biseauter",
        "Boucle",
        "Border",
        "Déchirer",
        "Prolonger",
        "Lisser",
        "Bousculer",
        "Glisser arêtes",
        "Glisser points",
        "Selon normales",
        "Pousser ou tirer",
        "Cisailler",
        "En sphère",
        "Déplacer",
        "Tourner",
        "Redimensionner",
        "Tout en un",
        "Cage de taille",
        "Révolution",
        "Tracer une forme",
        "Au clic",
        "Cercle",
        "Lasso",
        "Curseur 3D",
        "Note libre",
        "Gommer",
        "Couteau",
        "Couper en deux",
        "Faces libres",
        "Mesurer",
    ];
    let mut window = hold_on_front("Border");
    show(&mut window, "Exemple de l'outil");
    for tool in tools {
        click(&mut window, tool);
        window.hover_at(OVER);
        window.run_steps(STEPS);
        for step in 0..STEPS {
            window.run_steps(1);
            let example = window.query_by_role_and_label(Role::Image, "Exemple de l'outil");
            assert!(example.is_some(), "{tool} at {step}");
        }
    }
    click(&mut window, "Couteau");
    window.run_steps(1);
    assert!(window.query_all_by_label("K").next().is_some());
    no_message(&window);
}

/// The example says what the tool does and its keys. A key that is pressed over it does nothing to the object.
#[test]
fn an_example_tells_how_to_use_a_tool() {
    let mut window = hold_on_front("Extruder");
    show(&mut window, EXAMPLE);
    for text in ["X Y Z: Bloque sur un axe", "E", "Fait sortir la sélection"] {
        assert!(window.query_all_by_label(text).next().is_some(), "{text}");
    }
    let object = main_object(&mut window);
    let example = window.get_by_role_and_label(Role::Image, EXAMPLE);
    let place = example.rect().center();
    window.hover_at(place);
    window.run_steps(2);
    press(&mut window, Modifiers::NONE, Key::Delete);
    assert!(window.state().world().is_alive(object));
}

/// The list of a line has its tools, and shows the example of the one under the mouse before the user takes it.
#[test]
fn a_line_opens_the_tools_that_are_behind_it() {
    let mut window = hold_on_front("Border");
    let line = window.get_by_role_and_label(Role::ComboBox, "Découpe");
    let line = line.rect().center();
    window.hover_at(line);
    window.run_steps(60);
    for tool in ["Couteau", "Couper en deux"] {
        assert!(is_shown(&window, tool), "{tool}");
    }
    let tool = window.get_by_role_and_label(Role::Button, "Couper en deux");
    let tool = tool.rect().center();
    window.hover_at(tool);
    window.run_steps(3);
    let example = window.query_by_role_and_label(Role::Image, EXAMPLE);
    assert!(example.is_some());
    click_at(&mut window, tool);
    window.run_steps(3);
    assert!(!is_shown(&window, "Couteau"));
    let held = |window: &mut Window| {
        let held = window.state_mut().session().get::<HeldTool>().copied();
        held.and_then(|held| held.id)
    };
    assert_eq!(held(&mut window), Some("cut_tools.bisect"));
    click(&mut window, "Border");
    window
        .get_by_role_and_label(Role::ComboBox, "Découpe")
        .click();
    window.hover_at(OVER);
    window.run_steps(60);
    assert_eq!(held(&mut window), Some("cut_tools.bisect"));
}

/// The picture is drawn by the engine: the top of the cube, which is selected, goes up.
#[test]
fn the_example_of_a_tool_moves() {
    /// Enough for the whole example.
    const FRAMES: usize = 20;
    let _alone = crate::use_gpu_alone();
    for gpu in render_testing::all() {
        let mut window = crate::open_with_gpu(gpu);
        open_workspace(&mut window, MODELING);
        add_cube_to_edit(&mut window);
        click(&mut window, "Extruder");
        let highest = |window: &mut Window| {
            let area = window.get_by_role_and_label(Role::Image, "Exemple de l'outil");
            let area = area.rect();
            let image = crate::picture(window, gpu);
            let is_selected = |x: f32, y: f32| {
                let [red, green, blue, _] = image.get_pixel(x as u32, y as u32).0;
                green > 180 && green > red.saturating_add(40) && green > blue.saturating_add(40)
            };
            let rows = (area.top() as u32..area.bottom() as u32).map(|y| y as f32);
            let columns = area.left() as u32..area.right() as u32;
            let mut rows = rows.filter(|y| columns.clone().any(|x| is_selected(x as f32, *y)));
            rows.next().expect("the selection is drawn")
        };
        let rows = (0..FRAMES).map(|_| {
            window.run_steps(4);
            highest(&mut window)
        });
        let rows: Vec<_> = rows.collect();
        let (first, last) = (
            rows.iter().copied().reduce(f32::min),
            rows.iter().copied().reduce(f32::max),
        );
        let moved = last.unwrap() - first.unwrap();
        assert!(moved > 15.0, "it only moved by {moved}");
        no_message(&window);
    }
}

/// The example of each modifier uses the real one, which accepts it, and shows a change.
#[test]
fn every_modifier_has_an_example() {
    const STEPS: u8 = 10;
    let window = open_modeling();
    let world = WorldView::new(window.state().world());
    let looks = window.state().provided().get::<ModifierLooks>();
    let looks: Vec<_> = looks
        .filter_map(|look| look.call(ModifierLook::clone))
        .collect();
    assert!(looks.len() > 40);
    let mut wrong = Vec::new();
    for look in looks {
        let Some(lesson) = look.lesson else {
            wrong.push(format!("{}: nothing", look.component));
            continue;
        };
        let results = (0..=STEPS).map(|step| {
            let sample = (lesson.sample)(f32::from(step) / f32::from(STEPS));
            let is_moving = sample.gap > 0.0;
            let mesh = sample.applied(world, look.component)?;
            let is_there = mesh.count(Domain::Face) > 0 || step == 0;
            is_there
                .then_some((mesh, is_moving))
                .ok_or("no face".to_owned())
        });
        match results.collect::<Result<Vec<_>, String>>() {
            Err(error) => wrong.push(format!("{}: {error}", look.component)),
            Ok(meshes) => {
                let (first, _) = &meshes[0];
                let is_other =
                    |(mesh, is_moving): &(EditMesh, bool)| *is_moving || !mesh.looks_like(first);
                if !meshes.iter().any(is_other) {
                    wrong.push(format!("{}: always the same", look.component));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Enter does the first operation that is found.
#[test]
fn an_operation_is_found_by_its_name() {
    let mut window = edit_cube();
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::A);
    press(&mut window, Modifiers::NONE, Key::F3);
    window.run_steps(3);
    type_text(&mut window, "subdiv");
    window.run_steps(2);
    press(&mut window, Modifiers::NONE, Key::Escape);
    window.run_steps(3);
    assert!(!is_shown(&window, "Subdiviser"));
    click(&mut window, "Chercher");
    window.run_steps(3);
    type_text(&mut window, "subdiv");
    window.run_steps(2);
    press(&mut window, Modifiers::NONE, Key::Enter);
    wait(&mut window);
    assert_eq!(counts(&mut window), [26, 48, 24]);
    no_message(&window);
}

/// The line at the bottom tells other keys for objects, for a mesh, and during a motion.
#[test]
fn the_keys_are_told_below_the_panels() {
    let mut window = edit_cube();
    let is_told = |window: &Window, text| window.query_all_by_label(text).next().is_some();
    assert!(is_told(&window, "Tab: Finir"));
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::A);
    press(&mut window, Modifiers::NONE, Key::G);
    window.run_steps(2);
    assert!(is_told(&window, "X Y Z: Bloque sur un axe"));
    assert!(!is_told(&window, "Tab: Finir"));
    press(&mut window, Modifiers::NONE, Key::Escape);
    window.run_steps(2);
    press(&mut window, Modifiers::NONE, Key::Tab);
    wait(&mut window);
    assert!(is_told(&window, "Tab: Modifier le maillage"));
    open_workspace(&mut window, "Scène");
    assert!(!is_told(&window, "Tab: Modifier le maillage"));
}

/// The mouse goes out of the view on the right, and comes back on the left. What it moves goes on.
#[test]
fn a_motion_goes_on_from_the_other_side_of_the_view() {
    let mut window = edit_cube();
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::A);
    press(&mut window, Modifiers::NONE, Key::S);
    let width = |window: &mut Window| {
        let mesh = mesh(window);
        let places = mesh.positions().iter().map(|place| place.x);
        places.fold(f32::MIN, f32::max)
    };
    window.hover_at(OVER + vec2(300.0, 0.0));
    window.run_steps(2);
    let before = width(&mut window);
    window.hover_at(OVER + vec2(440.0, 0.0));
    window.step();
    let outside = width(&mut window);
    let place = window.output().viewport_output.values().find_map(|output| {
        output.commands.iter().find_map(|command| match command {
            ViewportCommand::CursorPosition(place) => Some(*place),
            _ => None,
        })
    });
    let place = place.expect("the mouse is sent to the other side");
    assert!(place.x < 300.0, "{place}");
    window.hover_at(place);
    window.run_steps(2);
    assert!((width(&mut window) - outside).abs() < 1e-3);
    window.hover_at(place + vec2(100.0, 0.0));
    window.run_steps(2);
    let after = width(&mut window);
    assert!(
        before < outside && outside < after,
        "{before} {outside} {after}"
    );
}

/// Moves the mouse out of the view, on the right, then where the system sends it: on the other side.
///
/// # Arguments
///
/// * `window` - The window, during a motion.
fn cross_the_view(window: &mut Window) {
    window.hover_at(OVER + vec2(440.0, 0.0));
    window.step();
    let mut outputs = window.output().viewport_output.values();
    let place = outputs.find_map(|output| {
        output.commands.iter().find_map(|command| match command {
            ViewportCommand::CursorPosition(place) => Some(*place),
            _ => None,
        })
    });
    window.hover_at(place.expect("the mouse is sent to the other side"));
    window.run_steps(2);
}

/// The magnet finds what is under the real mouse, wherever the motion is.
#[test]
fn a_corner_stops_under_the_mouse_from_the_other_side_of_the_view() {
    let mut window = edit_cube();
    stick_to(&mut window, "Sommet");
    click_at(&mut window, CORNER);
    window.hover_at(CORNER);
    window.run_steps(1);
    press(&mut window, Modifiers::NONE, Key::G);
    cross_the_view(&mut window);
    window.hover_at(NEXT_CORNER + vec2(6.0, 4.0));
    window.run_steps(2);
    press(&mut window, Modifiers::NONE, Key::Enter);
    let mesh = mesh(&mut window);
    let place = Vec3::new(-0.5, 0.5, 0.5);
    let there = mesh.positions().iter();
    let there = there.filter(|it| it.distance(place) < 1e-5).count();
    assert_eq!(there, 2, "{:?}", mesh.positions());
    no_message(&window);
}

#[test]
fn an_object_stops_under_the_mouse_from_the_other_side_of_the_view() {
    let mut window = edit_cube();
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::Tab);
    stick_to(&mut window, "Sommet");
    window.hover_at(OVER);
    press(&mut window, Modifiers::SHIFT, Key::D);
    for key in [Key::X, Key::Num3, Key::Enter, Key::G] {
        press(&mut window, Modifiers::NONE, key);
    }
    cross_the_view(&mut window);
    window.hover_at(NEXT_CORNER + vec2(6.0, 4.0));
    window.run_steps(2);
    press(&mut window, Modifiers::NONE, Key::Enter);
    let copy = main_object(&mut window);
    let place = window.state().world().get::<Transform>(copy).unwrap();
    let corner = Vec3::new(-0.5, 0.5, 0.5) - place.translation;
    assert!((corner.abs() - 0.5).abs().max_element() < 1e-5, "{corner}");
    no_message(&window);
}

/// A window with a cube to edit whose scene is saved, an AI, and the file of the mesh.
fn cube_with_an_ai() -> (Session, PathBuf) {
    let copy = Copy::new();
    let folder = copy.0.path().to_owned();
    let mut window = copy.open();
    open_workspace(&mut window, MODELING);
    add_cube_to_edit(&mut window);
    let mut session = Session::of(copy, window);
    session.get("save_scene", json!({}));
    let object = main_object(&mut session.window);
    let world = session.window.state().world();
    let path = world.get::<EditableMesh>(object).unwrap().path.clone();
    (session, folder.join(path))
}

/// Starts to move what is selected, without ending it.
///
/// # Arguments
///
/// * `window` - The window.
fn start_to_move(window: &mut Window) {
    window.hover_at(OVER);
    press(window, Modifiers::NONE, Key::G);
    window.hover_at(OVER + vec2(120.0, 60.0));
    window.run_steps(3);
}

/// Gives up with the right button of the mouse.
///
/// # Arguments
///
/// * `window` - The window.
fn give_up(window: &mut Window) {
    for pressed in [true, false] {
        window.event(Event::PointerButton {
            pos: OVER,
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    window.run_steps(3);
}

/// The user did not accept what they see yet: neither the file nor another action gets it.
#[test]
fn what_an_ai_does_during_a_motion_is_without_it() {
    let (mut session, file) = cube_with_an_ai();
    let before = mesh(&mut session.window);
    press(&mut session.window, Modifiers::NONE, Key::A);
    start_to_move(&mut session.window);
    let moved = mesh(&mut session.window);
    assert_ne!(moved.positions(), before.positions(), "it is shown");
    session.get("save_scene", json!({}));
    let saved = EditMesh::from_bytes(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(saved.positions(), before.positions(), "the file");
    give_up(&mut session.window);

    start_to_move(&mut session.window);
    let object = format!("{:?}", main_object(&mut session.window));
    let settings = json!({ "object": object, "parts": "Faces", "facing": [0, 1, 0] });
    run(
        &mut session,
        json!([{ "action": "mesh.select", "settings": settings }]),
    );
    give_up(&mut session.window);
    let after = mesh(&mut session.window);
    assert_eq!(after.positions(), before.positions(), "the mesh");
}

/// The same for objects.
#[test]
fn a_scene_is_saved_without_the_motion_of_its_objects() {
    let copy = Copy::new();
    let folder = copy.0.path().to_owned();
    let mut window = copy.open();
    open_workspace(&mut window, MODELING);
    add_cube_to_edit(&mut window);
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::Tab);
    let mut session = Session::of(copy, window);
    let path = json!({ "path": "scenes/moved.scene" });
    let save = |session: &mut Session| {
        session.get("save_scene", path.clone());
        std::fs::read_to_string(folder.join("scenes/moved.scene")).unwrap()
    };
    let before = save(&mut session);
    let object = main_object(&mut session.window);
    let place = |window: &Window| *window.state().world().get::<Transform>(object).unwrap();
    let start = place(&session.window);
    start_to_move(&mut session.window);
    assert_ne!(place(&session.window), start, "it is shown");
    assert!(save(&mut session) == before, "the motion is in the file");
    give_up(&mut session.window);
    assert_eq!(place(&session.window), start);
}

#[test]
fn a_click_that_closes_a_menu_keeps_the_selection() {
    const EMPTY: Pos2 = pos2(320.0, 300.0);
    let mut window = edit_cube();
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::A);
    window
        .get_by_role_and_label(Role::ComboBox, "Aimant")
        .click();
    window.run_steps(3);
    let is_open = |window: &Window| {
        let line = window.query_by_role_and_label(Role::CheckBox, "Sommet");
        line.is_some()
    };
    assert!(is_open(&window));
    click_at(&mut window, EMPTY);
    window.run_steps(3);
    assert!(!is_open(&window));
    assert_eq!(selected(&mut window, Domain::Vertex), 8);
    click_at(&mut window, EMPTY);
    assert_eq!(selected(&mut window, Domain::Vertex), 0);
}

/// The new edges are selected, not the faces: the user goes on with edges.
#[test]
fn an_operation_that_follows_the_mouse_changes_what_is_selected() {
    let mut window = select_front();
    let is_on = |window: &Window, elements| {
        let button = window.get_by_role_and_label(Role::RadioButton, elements);
        button.accesskit_node().toggled() == Some(Toggled::True)
    };
    assert!(is_on(&window, "Faces"));
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::F3);
    window.run_steps(3);
    type_text(&mut window, "border une");
    window.run_steps(2);
    press(&mut window, Modifiers::NONE, Key::Enter);
    window.hover_at(OVER + vec2(40.0, 0.0));
    window.run_steps(2);
    assert!(is_on(&window, "Faces"));
    click_at(&mut window, OVER + vec2(40.0, 0.0));
    wait(&mut window);
    assert!(counts(&mut window)[0] > 8);
    assert!(is_on(&window, "Arêtes"));
    no_message(&window);
}

/// A handle starts the method that is chosen with its settings, as a drag beside it.
#[test]
fn a_handle_has_the_settings_of_the_method() {
    let mut window = hold_on_front("Extruder");
    choose_in(&mut window, "Méthode", "Répéter l'extrusion");
    write_number(&mut window, "Étapes", "5");
    drag(&mut window, STEM, vec2(-60.0, 35.0));
    wait(&mut window);
    assert_eq!(counts(&mut window)[2], 26);

    let mut window = hold_on_front("Lisser");
    choose_in(&mut window, "Méthode", "Lisser sans rétrécir");
    write_number(&mut window, "Répétitions", "10");
    drag(&mut window, pos2(631.0, 585.0), vec2(-90.0, 0.0));
    wait(&mut window);
    let session = window.state_mut().session();
    let last = session.get::<LastOperation>().expect("it is smoothed");
    assert_eq!(last.look.id(), "mesh.smooth_in_place");
    assert_eq!(last.settings["repeat"], json!(10));
    no_message(&window);
}

/// Two menus can have a line with the same name, and a shape can have the name of a tool.
#[test]
fn everything_with_the_same_name_is_found() {
    let found = |window: &mut Window, wanted: &str, name: &str| {
        window.hover_at(OVER);
        press(window, Modifiers::NONE, Key::F3);
        window.run_steps(3);
        type_text(window, wanted);
        window.run_steps(2);
        let entries = window.get_all_by_role(Role::Button);
        let names = entries.filter_map(|entry| entry.accesskit_node().label());
        let names: Vec<_> = names.filter(|label| label.starts_with(name)).collect();
        press(window, Modifiers::NONE, Key::Escape);
        window.run_steps(3);
        names
    };
    let mut window = edit_cube();
    assert_eq!(found(&mut window, "cercle", "Cercle"), ["Cercle", "Cercle"]);
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::Tab);
    let mut places = found(&mut window, "emplacement", "Emplacement");
    places.sort();
    assert_eq!(places, ["Emplacement", "Emplacement à zéro"]);
}

/// How many corners of triangles are drawn for the selected object.
///
/// # Arguments
///
/// * `window` - The window.
fn drawn_corners(window: &mut Window) -> usize {
    let object = main_object(window);
    let world = window.state().world();
    let assets = world.resource::<Assets>().unwrap();
    let drawn = world.get::<DrawnMeshes>(object).unwrap();
    let meshes = drawn.0.iter().map(|it| &it.mesh);
    let corners = meshes.map(|mesh| assets.get::<Mesh>(mesh).unwrap().indices().len());
    corners.sum()
}

/// An undo changes the scene before the tool says again which mesh is edited.
#[test]
fn hidden_faces_do_not_come_back_with_an_undo() {
    const WITHOUT_FRONT: usize = 30;
    let mut window = select_front();
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::H);
    wait(&mut window);
    press(&mut window, Modifiers::NONE, Key::A);
    wait(&mut window);
    assert_eq!(selected(&mut window, Domain::Face), 5);
    assert_eq!(drawn_corners(&mut window), WITHOUT_FRONT);
    let events = &mut window.input_mut().events;
    events.push(Event::ModifiersChanged(Modifiers::COMMAND));
    events.push(Event::Key {
        key: Key::Z,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    });
    let frames = (0..5).map(|_| {
        window.run_steps(1);
        window.state().world().resource::<Tasks>().unwrap().wait();
        drawn_corners(&mut window)
    });
    let frames: Vec<_> = frames.collect();
    assert_eq!(selected(&mut window, Domain::Face), 0, "it is undone");
    assert_eq!(frames, [WITHOUT_FRONT; 5]);
    no_message(&window);
}

/// The game has all the faces from its first frame.
#[test]
fn a_game_starts_with_the_hidden_faces() {
    const LONGEST: usize = 10;
    let mut window = select_front();
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::H);
    wait(&mut window);
    assert_eq!(drawn_corners(&mut window), 30);
    let is_in_edit = |window: &Window| {
        let edited = window.state().world().resource::<MeshInEdit>();
        edited.unwrap().0.is_some()
    };
    window.get_by_role_and_label(Role::Button, "Lancer").click();
    let mut steps = 0..LONGEST;
    while is_in_edit(&window) && steps.next().is_some() {
        window.run_steps(1);
    }
    assert!(!is_in_edit(&window));
    assert_eq!(drawn_corners(&mut window), 36);
    no_message(&window);
}

/// What a plugin adds to the menu of the shapes is a shape and a line of the menus at once.
#[test]
fn what_a_plugin_adds_to_the_shapes_is_found_once() {
    let mut window = open_modeling();
    let editor = window.state_mut();
    editor.install(Vec::new(), vec![Box::new(Trees)]).unwrap();
    window.run_steps(2);
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::F3);
    type_text(&mut window, "tree");
    window.run_steps(2);
    let entries = window.get_all_by_role(Role::Button);
    let names = entries.filter_map(|entry| entry.accesskit_node().label());
    let names: Vec<_> = names.filter(|label| label.starts_with("Tree")).collect();
    assert_eq!(names, ["Tree"]);
    no_message(&window);
}

/// Adds a line to the menu of the shapes, for objects only.
struct Trees;

impl EditorPlugin for Trees {
    fn manifest(&self) -> Manifest {
        Manifest::new("test.trees", "1.0.0").depends_on("modeling_view")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        let line = MenuAction::new("Tree", &menus::ADD, AddMesh::default());
        registrar.provide::<MenuActions>(Box::new(line.only_on(WorkOn::Objects)));
    }
}

/// What is hidden to edit a mesh is only hidden there.
#[test]
fn a_mesh_is_not_in_edit_out_of_the_workspace() {
    let is_in_edit = |window: &Window| {
        let edited = window.state().world().resource::<MeshInEdit>();
        edited.unwrap().0.is_some()
    };
    let mut window = edit_cube();
    window.run_steps(2);
    assert!(is_in_edit(&window));
    open_workspace(&mut window, "Scène");
    window.run_steps(2);
    assert!(!is_in_edit(&window), "in another workspace");
    open_workspace(&mut window, MODELING);
    window.run_steps(2);
    assert!(is_in_edit(&window));
    click(&mut window, "Lancer");
    window.run_steps(2);
    assert!(!is_in_edit(&window), "during a game");
    no_message(&window);
}

/// Neither the views of the network nor the one of the player have a tool.
#[test]
fn hidden_faces_come_back_where_the_scene_has_no_view_to_edit_it() {
    const WITHOUT_FRONT: usize = 30;
    const ALL: usize = 36;
    let mut window = select_front();
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::H);
    wait(&mut window);
    assert_eq!(drawn_corners(&mut window), WITHOUT_FRONT);
    open_workspace(&mut window, "Réseau");
    wait(&mut window);
    assert_eq!(drawn_corners(&mut window), ALL, "in the network");
    open_workspace(&mut window, MODELING);
    wait(&mut window);
    assert_eq!(drawn_corners(&mut window), WITHOUT_FRONT);
    click(&mut window, "Panneaux");
    click(&mut window, "Jeu");
    wait(&mut window);
    assert_eq!(drawn_corners(&mut window), ALL, "behind the game");
    let view = window.get_by_role_and_label(Role::Tab, "Scène");
    view.click();
    wait(&mut window);
    assert_eq!(drawn_corners(&mut window), WITHOUT_FRONT);
    no_message(&window);
}

/// What was under the mouse the last time does not matter.
#[test]
fn a_line_shows_the_example_of_its_own_tool_again() {
    const LONG: usize = 60;
    let mut window = edit_cube();
    let line = window.get_by_role_and_label(Role::ComboBox, "Découpe");
    let line = line.rect().center();
    let is_shown = |window: &Window, example| {
        let mut titles = window.query_all_by_role_and_label(Role::Label, example);
        titles.next().is_some()
    };
    window.hover_at(line);
    window.run_steps(LONG);
    assert!(is_shown(&window, "Couteau"));
    let second = window.get_by_role_and_label(Role::Button, "Couper en deux");
    let second = second.rect().center();
    window.hover_at(second);
    window.run_steps(3);
    assert!(is_shown(&window, "Couper en deux"));
    window.hover_at(OVER);
    window.run_steps(LONG);
    assert!(!is_shown(&window, "Couper en deux"));
    window.hover_at(line);
    window.run_steps(LONG);
    assert!(is_shown(&window, "Couteau"));
    assert!(!is_shown(&window, "Couper en deux"));
}

/// Only the object that is edited has its edges drawn by the edition.
#[test]
fn the_other_objects_of_a_mesh_of_edges_stay_visible() {
    let mut window = edit_cube();
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::Tab);
    let first = main_object(&mut window);
    press(&mut window, Modifiers::ALT, Key::D);
    window.run_steps(2);
    press(&mut window, Modifiers::NONE, Key::Enter);
    let copy = main_object(&mut window);
    assert_ne!(first, copy);
    let world = window.state_mut().world_mut();
    let path = world.get::<EditableMesh>(copy).unwrap().path.clone();
    let edge = EditMesh::new(vec![Vec3::ZERO, Vec3::X], &[], &[[0, 1]]).unwrap();
    let edge = Box::new(ReplaceMesh::new(path, edge));
    edge.apply(world).expect("the mesh is replaced");
    wait(&mut window);
    let drawn = |window: &Window| {
        let editor = window.state();
        let world = WorldView::new(editor.world());
        let marks = editor.provided().get::<ViewMarks>();
        let marks = marks.filter_map(|it| it.call(|it| it.marks(world, &[copy])));
        let drawn = marks.flatten().map(|mark| mark.entity);
        let mut drawn: Vec<_> = drawn.filter(|it| [first, copy].contains(it)).collect();
        drawn.sort();
        drawn
    };
    let mut both = vec![first, copy];
    both.sort();
    assert_eq!(drawn(&window), both);
    window.hover_at(OVER);
    press(&mut window, Modifiers::NONE, Key::Tab);
    wait(&mut window);
    assert_eq!(drawn(&window), [first]);
}
