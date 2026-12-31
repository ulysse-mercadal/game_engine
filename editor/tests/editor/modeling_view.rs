//! What is around the view of modeling: its menus, its keys, the help of the tools and what it shows.

use crate::modeling::{
    OVER, add_shape, counts, edit_cube, hold_on_front, main_object, open_modeling, select_front,
    show, wait,
};
use crate::window::*;
use edit_mesh_types::EditableMesh;
use editor_api::KeypadKey;
use editor_api::egui::accesskit::{Role, Toggled};
use editor_api::egui::{Event, Key, Modifiers, PointerButton, vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use engine_api::ecs::Entity;
use modeling_editor_types::ShownHandles;
use scene_types::{LeftOut, Transform};

/// Opens the menu of the right button, away from the lists over the view.
///
/// # Arguments
///
/// * `window` - The window.
fn open_right_menu(window: &mut Window) {
    let place = OVER + vec2(0.0, 90.0);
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
