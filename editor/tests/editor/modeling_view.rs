//! What is around the view of modeling: its menus, its keys, the help of the tools and what it shows.

use crate::modeling;
use crate::modeling::{
    CENTER, OVER, add_shape, bounds, counts, drag, drag_with, edit_cube, hold_on_front,
    main_object, mesh, open_modeling, select_front, show, wait,
};
use crate::window::*;
use edit_mesh_types::EditableMesh;
use editor_api::KeypadKey;
use editor_api::egui::accesskit::{Role, Toggled};
use editor_api::egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2, vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use engine_api::ecs::{ChildOf, Entity};
use glam::Vec3;
use modeling_editor_types::ShownHandles;
use scene_types::{Hidden, Layer, LeftOut, Transform};

/// Opens the menu of the right button, away from the lists over the view.
///
/// # Arguments
///
/// * `window` - The window.
fn open_right_menu(window: &mut Window) {
    open_right_menu_at(window, OVER + vec2(0.0, 90.0));
}

/// Opens the menu of the right button.
///
/// # Arguments
///
/// * `window` - The window.
/// * `place` - Where to click.
fn open_right_menu_at(window: &mut Window, place: Pos2) {
    window.hover_at(place);
    window.run_steps(2);
    for pressed in [true, false] {
        window.event(Event::PointerButton {
            pos: place,
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        window.run_steps(2);
    }
}

/// How many times something is written over the view, which is between both columns.
///
/// # Arguments
///
/// * `window` - The window.
/// * `label` - What is written.
fn over_the_view(window: &Window, label: &str) -> usize {
    let all = window.query_all_by_label(label);
    let is_over = all.filter(|it| it.rect().left() > 270.0 && it.rect().right() < 1300.0);
    is_over.count()
}

/// The column on the left has the tools, so the menus over the view have the rest. The menu of the right button has
/// what is most useful, even the tools.
#[test]
fn the_menus_over_the_view_have_no_tool() {
    let mut window = select_front();
    let tools = ["Incruster", "Couteau", "Biseauter", "Coupe de boucle"];
    for menu in ["Maillage", "Sommet", "Arête", "Face"] {
        click(&mut window, menu);
        for tool in tools {
            assert_eq!(over_the_view(&window, tool), 0, "{tool} in {menu}");
        }
        press(&mut window, Modifiers::NONE, Key::Escape);
    }
    open_right_menu(&mut window);
    for line in [
        "Extruder",
        "Incruster",
        "Diviser depuis le centre",
        "Détacher",
    ] {
        assert_eq!(over_the_view(&window, line), 1, "{line}");
    }
    no_message(&window);
}

/// The help of a tool is the same whether a button or a key starts it, and nothing else is written over the view.
#[test]
fn a_key_shows_the_whole_help_of_its_tool() {
    let mut window = select_front();
    let has_help = |window: &Window| {
        is_shown(window, "Masquer l'exemple")
            && over_the_view(window, "Fait sortir la sélection") == 1
    };
    assert!(!has_help(&window));
    window.hover_at(OVER);
    window.run_steps(2);
    press(&mut window, Modifiers::NONE, Key::E);
    window.hover_at(OVER + vec2(20.0, 20.0));
    window.run_steps(2);
    assert!(has_help(&window));
    press(&mut window, Modifiers::NONE, Key::Escape);
    window.run_steps(2);
    assert!(!has_help(&window));
    no_message(&window);
}

#[test]
fn the_handles_of_the_tools_can_be_hidden() {
    let mut window = hold_on_front("Extruder");
    let are_shown = |window: &mut Window| {
        let session = window.state_mut().session();
        session.get::<ShownHandles>().is_none_or(|it| it.0)
    };
    assert!(are_shown(&mut window));
    show(&mut window, "Poignées des outils");
    assert!(!are_shown(&mut window));
    show(&mut window, "Poignées des outils");
    assert!(are_shown(&mut window));
    no_message(&window);
}

/// The objects that are left out are the same in the scene, and an undo has nothing to take back.
#[test]
fn an_object_is_isolated_then_everything_comes_back() {
    let mut window = open_modeling();
    let cube = add_shape(&mut window, "Cube");
    let others = |window: &mut Window| {
        let session = window.state_mut().session();
        session.get::<LeftOut>().map(|it| it.0.clone())
    };
    assert_eq!(others(&mut window), None);
    window.hover_at(OVER);
    window.run_steps(2);
    press(&mut window, Modifiers::NONE, Key::Slash);
    let left_out = others(&mut window).expect("the cube is alone");
    assert!(!left_out.is_empty() && !left_out.contains(&cube));
    press(&mut window, Modifiers::NONE, Key::Slash);
    assert_eq!(others(&mut window), None);
    no_message(&window);
}

/// A copy has its own mesh.
#[test]
fn an_object_is_copied_and_pasted() {
    let mut window = open_modeling();
    let cube = add_shape(&mut window, "Cube");
    let count = |window: &Window| {
        let world = window.state().world();
        world.query::<(Entity, &Transform)>().iter().count()
    };
    let before = count(&window);
    window.hover_at(OVER);
    window.run_steps(2);
    window.event(Event::Copy);
    window.run_steps(2);
    window.event(Event::Paste(String::new()));
    window.run_steps(3);
    wait(&mut window);
    assert_eq!(count(&window), before + 1);
    let copy = main_object(&mut window);
    assert_ne!(copy, cube);
    let world = window.state().world();
    let path = |object| world.get::<EditableMesh>(object).unwrap().path.clone();
    assert_ne!(path(copy), path(cube));
    undo(&mut window);
    assert_eq!(count(&window), before);
    no_message(&window);
}

/// Each key opens its list under the mouse, and the list says what is chosen.
#[test]
fn keys_open_the_axes_the_pivot_and_the_sides() {
    let mut window = edit_cube();
    let value = |window: &Window, name| {
        let list = window.get_by_role_and_label(Role::ComboBox, name);
        list.value().unwrap()
    };
    for (key, line, list) in [
        (Key::Comma, "Normale", "Axes"),
        (Key::Period, "Chacun le sien", "Pivot"),
    ] {
        window.hover_at(OVER);
        window.run_steps(2);
        press(&mut window, Modifiers::NONE, key);
        click(&mut window, line);
        assert_eq!(value(&window, list), line);
    }
    window.hover_at(OVER);
    window.run_steps(2);
    press(&mut window, Modifiers::NONE, Key::Backtick);
    assert_eq!(over_the_view(&window, "De dessous"), 1);
    press(&mut window, Modifiers::NONE, Key::Escape);
    press(&mut window, Modifiers::SHIFT, Key::Tab);
    assert_ne!(value(&window, "Aimant"), "Non");
    press(&mut window, Modifiers::SHIFT, Key::Tab);
    assert_eq!(value(&window, "Aimant"), "Non");
    no_message(&window);
}

#[test]
fn the_last_operation_is_done_again_with_a_key() {
    let mut window = edit_cube();
    press(&mut window, Modifiers::NONE, Key::A);
    crate::choose(&mut window, "Arête", "Subdiviser");
    wait(&mut window);
    assert_eq!(counts(&mut window), [26, 48, 24]);
    window.hover_at(OVER);
    window.run_steps(2);
    press(&mut window, Modifiers::SHIFT, Key::R);
    wait(&mut window);
    assert_eq!(counts(&mut window)[2], 96);
    no_message(&window);
}

/// The digits of the keypad are for the view, and those above the letters for the elements of the mesh.
#[test]
fn the_keypad_turns_the_view_while_a_mesh_is_edited() {
    let mut window = edit_cube();
    let is_on = |window: &Window, elements| {
        let button = window.get_by_role_and_label(Role::RadioButton, elements);
        button.accesskit_node().toggled() == Some(Toggled::True)
    };
    window.hover_at(OVER);
    window.run_steps(2);
    press_keypad(&mut window, Modifiers::NONE, KeypadKey::Digit(3));
    assert!(is_on(&window, "Sommets") && !is_on(&window, "Faces"));
    click(&mut window, "Vue");
    let flat = window.get_by_role_and_label(Role::CheckBox, "Sans perspective");
    assert_eq!(flat.accesskit_node().toggled(), Some(Toggled::True));
    press(&mut window, Modifiers::NONE, Key::Escape);
    window.hover_at(OVER);
    window.run_steps(2);
    press(&mut window, Modifiers::NONE, Key::Num3);
    assert!(is_on(&window, "Faces"));
    no_message(&window);
}

/// Both columns give their place to the view, and take it back.
#[test]
fn the_columns_get_smaller_with_a_key() {
    let mut window = open_modeling();
    let view = |window: &Window| {
        let tab = window.get_by_role_and_label(Role::Tab, "Scène");
        tab.rect().left()
    };
    let has_hierarchy = |window: &Window| {
        window
            .query_by_role_and_label(Role::Tab, "Hiérarchie")
            .is_some()
    };
    let before = view(&window);
    window.hover_at(OVER);
    window.run_steps(2);
    press(&mut window, Modifiers::NONE, Key::T);
    assert!(view(&window) < before - 150.0);
    assert!(is_shown(&window, "Ajouter"), "the tools are still there");
    press(&mut window, Modifiers::NONE, Key::N);
    assert!(!has_hierarchy(&window));
    for key in [Key::T, Key::N] {
        press(&mut window, Modifiers::NONE, key);
    }
    assert_eq!(view(&window), before);
    assert!(has_hierarchy(&window));
    no_message(&window);
}

/// Presses keys over the view, one after the other.
///
/// # Arguments
///
/// * `window` - The window.
/// * `keys` - The keys.
fn press_over(window: &mut Window, keys: &[Key]) {
    window.hover_at(OVER);
    window.run_steps(2);
    for key in keys {
        press(window, Modifiers::NONE, *key);
    }
}

/// Duplicates what is selected, 3 meters away along X.
///
/// # Arguments
///
/// * `window` - The window.
fn copy_beside(window: &mut Window) {
    window.hover_at(OVER);
    window.run_steps(2);
    press(window, Modifiers::SHIFT, Key::D);
    press_over(window, &[Key::X, Key::Num3, Key::Enter]);
}

/// Two cubes, at the origin and 3 meters beside it, without anything else around. The second one is selected.
fn two_cubes() -> (Window, [Entity; 2]) {
    let mut window = open_modeling();
    let first = add_shape(&mut window, "Cube");
    copy_beside(&mut window);
    let second = main_object(&mut window);
    (window, [first, second])
}

/// The selected objects.
///
/// # Arguments
///
/// * `window` - The window.
fn selected_objects(window: &mut Window) -> Vec<Entity> {
    window.state_mut().selection().entities().to_vec()
}

#[test]
fn each_part_of_a_mesh_grows_from_its_own_middle() {
    let mut window = edit_cube();
    copy_beside(&mut window);
    wait(&mut window);
    press_over(&mut window, &[Key::Period]);
    click(&mut window, "Chacun le sien");
    press_over(&mut window, &[Key::A, Key::S, Key::Num2, Key::Enter]);
    wait(&mut window);
    let [low, high] = bounds(&mesh(&mut window));
    assert!(low.distance(Vec3::splat(-1.0)) < 1e-4, "{low}");
    assert!(high.distance(Vec3::new(4.0, 1.0, 1.0)) < 1e-4, "{high}");
    no_message(&window);
}

#[test]
fn each_object_grows_from_its_own_middle() {
    let (mut window, [first, second]) = two_cubes();
    window.state_mut().selection().toggle(first);
    press_over(&mut window, &[Key::Period]);
    click(&mut window, "Chacun le sien");
    press_over(&mut window, &[Key::S, Key::Num2, Key::Enter]);
    let world = window.state().world();
    for (object, place) in [(first, 0.0), (second, 3.0)] {
        let after = *world.get::<Transform>(object).unwrap();
        assert!(after.translation.distance(Vec3::X * place) < 1e-4);
        assert_eq!(after.scale, Vec3::splat(2.0));
    }
    no_message(&window);
}

/// The same, seen from far enough for both to be in the view, without the rest of the scene.
fn two_cubes_alone() -> (Window, [Entity; 2]) {
    let (mut window, cubes) = two_cubes();
    window.state_mut().selection().select_all(cubes);
    window.run_steps(1);
    press_over(&mut window, &[Key::Slash, Key::Home]);
    (window, cubes)
}

/// The corners of a part of the view that has everything.
const ALL: [Pos2; 2] = [pos2(280.0, 200.0), pos2(1100.0, 860.0)];

/// A place of the view without an object.
const NOTHING: Pos2 = pos2(800.0, 260.0);

/// Drags the left button along a line, and says which cubes are selected then.
///
/// # Arguments
///
/// * `window` - The window.
/// * `cubes` - The cubes.
/// * `keys` - The keys that are held.
/// * `line` - Where the mouse goes.
fn area(window: &mut Window, cubes: [Entity; 2], keys: Modifiers, line: &[Pos2]) -> [bool; 2] {
    drag_with(window, PointerButton::Primary, keys, keys, line);
    let selected = selected_objects(window);
    cubes.map(|cube| selected.contains(&cube))
}

/// A box takes the objects that it touches. Keys add them or remove them.
#[test]
fn objects_are_selected_in_a_box() {
    let (mut window, cubes) = two_cubes_alone();
    let mut select = |keys, line: &[Pos2]| area(&mut window, cubes, keys, line);
    let empty = [pos2(700.0, 200.0), pos2(800.0, 260.0)];
    assert_eq!(select(Modifiers::COMMAND, &ALL), [false; 2]);
    assert_eq!(select(Modifiers::NONE, &ALL), [true; 2]);
    assert_eq!(select(Modifiers::SHIFT, &empty), [true; 2]);
    assert_eq!(select(Modifiers::NONE, &empty), [false; 2]);
    assert_eq!(select(Modifiers::SHIFT, &ALL), [true; 2]);
    no_message(&window);
}

/// The panel only shows the effect of a box for a mesh, so it does not stay for objects.
#[test]
fn the_effect_for_a_mesh_is_not_for_objects() {
    let mut window = edit_cube();
    let cube = main_object(&mut window);
    choose_in(&mut window, "Effet", "Retirer");
    press_over(&mut window, &[Key::Tab]);
    drag(&mut window, ALL[0], ALL[1] - ALL[0]);
    assert!(selected_objects(&mut window).contains(&cube));
    no_message(&window);
}

/// The key waits for a box, which adds to the selection.
#[test]
fn a_key_starts_a_box_around_objects() {
    let (mut window, cubes) = two_cubes_alone();
    window.state_mut().selection().clear();
    press_over(&mut window, &[Key::B]);
    drag(&mut window, ALL[0], ALL[1] - ALL[0]);
    let selected = selected_objects(&mut window);
    assert!(cubes.iter().all(|cube| selected.contains(cube)));
    no_message(&window);
}

#[test]
fn objects_are_selected_in_a_lasso() {
    let (mut window, cubes) = two_cubes_alone();
    modeling::click(&mut window, "Lasso");
    let [low, high] = ALL;
    let around = [low, pos2(high.x, low.y), high, pos2(low.x, high.y), low];
    let mut select = |keys| area(&mut window, cubes, keys, &around);
    assert_eq!(select(Modifiers::COMMAND), [false; 2]);
    assert_eq!(select(Modifiers::NONE), [true; 2]);
    no_message(&window);
}

/// What is dragged is selected first, then follows the mouse.
#[test]
fn an_object_is_dragged_with_the_tool_that_clicks() {
    let mut window = open_modeling();
    let cube = add_shape(&mut window, "Cube");
    press_over(&mut window, &[Key::Slash]);
    window.state_mut().selection().clear();
    modeling::click(&mut window, "Au clic");
    drag(&mut window, CENTER, vec2(80.0, 0.0));
    assert_eq!(selected_objects(&mut window), [cube]);
    let place = *window.state().world().get::<Transform>(cube).unwrap();
    assert!(place.translation.length() > 0.1, "{place:?}");
    no_message(&window);
}

/// The layer comes from a list under the mouse, where the user can write a new one.
#[test]
fn objects_change_their_layer() {
    let (mut window, cubes) = two_cubes_alone();
    let layers = |window: &Window| {
        let world = window.state().world();
        cubes.map(|cube| world.get::<Layer>(cube).map(|layer| layer.0.clone()))
    };
    open_right_menu_at(&mut window, NOTHING);
    click(&mut window, "Changer de calque…");
    click(&mut window, "Nouveau calque…");
    type_text(&mut window, "Décor");
    press(&mut window, Modifiers::NONE, Key::Enter);
    assert_eq!(
        layers(&window),
        [Some("Décor".to_owned()), Some("Décor".to_owned())]
    );
    press_over(&mut window, &[Key::M]);
    click(&mut window, "Défaut");
    assert_eq!(layers(&window), [Some(String::new()), Some(String::new())]);
    undo(&mut window);
    assert_eq!(layers(&window)[0].as_deref(), Some("Décor"));
    press_over(&mut window, &[Key::M]);
    click(&mut window, "Nouveau calque…");
    press(&mut window, Modifiers::NONE, Key::Escape);
    assert_eq!(layers(&window)[0].as_deref(), Some("Décor"));
    no_message(&window);
}

/// The menu of the right button says how many objects it is for, and changes all of them.
#[test]
fn the_right_menu_is_for_all_the_selected_objects() {
    let (mut window, cubes) = two_cubes_alone();
    let are_hidden = |window: &Window| {
        let world = window.state().world();
        cubes.map(|cube| world.get::<Hidden>(cube).is_some())
    };
    open_right_menu_at(&mut window, NOTHING);
    assert_eq!(over_the_view(&window, "2 objets"), 1);
    click(&mut window, "Masquer la sélection");
    assert_eq!(are_hidden(&window), [true; 2]);
    window.hover_at(OVER);
    window.run_steps(2);
    press(&mut window, Modifiers::ALT, Key::H);
    assert_eq!(are_hidden(&window), [false; 2]);
    window.state_mut().selection().select_all(cubes);
    window.run_steps(1);
    let parent = |window: &Window| {
        let world = window.state().world();
        world.get::<ChildOf>(cubes[0]).map(|parent| parent.0)
    };
    let top = parent(&window);
    press(&mut window, Modifiers::COMMAND, Key::P);
    assert_eq!(parent(&window), Some(cubes[1]));
    press(&mut window, Modifiers::ALT, Key::P);
    assert_eq!(parent(&window), top);
    no_message(&window);
}

/// What is not selected is hidden, then what is selected changes places with the rest.
#[test]
fn the_rest_is_hidden_or_selected() {
    let (mut window, [first, second]) = two_cubes();
    window.hover_at(OVER);
    window.run_steps(2);
    press(&mut window, Modifiers::COMMAND, Key::I);
    let others = selected_objects(&mut window);
    assert!(others.contains(&first) && !others.contains(&second));
    press(&mut window, Modifiers::COMMAND, Key::I);
    assert_eq!(selected_objects(&mut window), [second]);
    press(&mut window, Modifiers::SHIFT, Key::H);
    let is_hidden = |window: &Window, object| {
        let world = window.state().world();
        world.get::<Hidden>(object).is_some()
    };
    assert!(is_hidden(&window, first) && !is_hidden(&window, second));
    undo(&mut window);
    assert!(!is_hidden(&window, first));
    no_message(&window);
}
