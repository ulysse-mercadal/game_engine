//! The workspace of the animation, used with a mouse and a keyboard.

use crate::window::*;
use animation_types::{Curves, Playback, Playhead, Target, Timeline};
use editor_api::egui::accesskit::Role;
use editor_api::egui::{Key, Modifiers, PointerButton, Pos2, Rect, Vec2, vec2};
use egui_kittest::kittest::Queryable;
use engine_api::ecs::Entity;
use glam::Vec3;
use scene_types::Transform;

const WORKSPACE: &str = "Espace de travail Animation";

/// The animation of a selected object.
fn open_animation() -> (Window, Entity) {
    let mut window = open();
    open_tab(&mut window, WORKSPACE);
    let lamp = find(window.state().world(), "Lamp");
    click(&mut window, "Lamp");
    (window, lamp)
}

fn ruler(window: &Window) -> Rect {
    let rulers = window.get_all_by_role_and_label(Role::Slider, "Image actuelle");
    let found = rulers.map(|ruler| ruler.rect()).next();
    found.expect("the ruler is there")
}

/// The number of points for a frame, from the default view of 250 frames.
fn x_of(ruler: Rect, frame: f32) -> f32 {
    let scale = ruler.width() / (249.0 * 1.12);
    ruler.center().x + (frame - 125.5) * scale
}

/// Clicks, and leaves the mouse there.
fn choose(window: &mut Window, place: Pos2) {
    click_at(window, place);
    window.hover_at(place);
    window.run_steps(1);
}

fn go_to(window: &mut Window, frame: f32) {
    let ruler = ruler(window);
    click_at(window, Pos2::new(x_of(ruler, frame), ruler.center().y));
}

/// The place of a key on a line of the list.
fn key_at(window: &Window, line: &str, frame: f32) -> Pos2 {
    let row = window.get_by_role_and_label(Role::Button, line);
    Pos2::new(x_of(ruler(window), frame), row.rect().center().y)
}

fn frames(window: &Window, entity: Entity, property: &str, channel: u32) -> Vec<f32> {
    let target = Target {
        component: "scene.transform".to_owned(),
        property: property.to_owned(),
        channel,
    };
    let curves = window.state().world().get::<Curves>(entity);
    let curves = curves.as_deref().and_then(|curves| curves.get(&target));
    let keys = curves.map_or(&[][..], |curve| &curve.keys);
    keys.iter().map(|key| key.frame).collect()
}

fn translation(window: &Window, entity: Entity) -> Vec3 {
    let transform = window.state().world().get::<Transform>(entity);
    transform.expect("it has a place").translation
}

/// Moves with the main button held.
fn drag(window: &mut Window, from: Pos2, by: Vec2) {
    window.hover_at(from);
    window.run_steps(1);
    window.drag_at(from);
    window.run_steps(1);
    for step in 1..=4 {
        window.hover_at(from + by * step as f32 / 4.0);
        window.run_steps(1);
    }
    window.drop_at(from + by);
    window.run_steps(3);
}

/// Keys at the frames 1 and 100, three units apart.
fn animated() -> (Window, Entity) {
    let (mut window, lamp) = open_animation();
    let start = translation(&window, lamp);
    go_to(&mut window, 1.0);
    press(&mut window, Modifiers::NONE, Key::I);
    go_to(&mut window, 100.0);
    write_number(&mut window, "Position X", &(start.x + 3.0).to_string());
    let above = ruler(&window).center();
    window.hover_at(above);
    press(&mut window, Modifiers::NONE, Key::I);
    (window, lamp)
}

#[test]
fn keys_are_added_and_time_moves_the_object() {
    let (mut window, lamp) = animated();
    assert_eq!(frames(&window, lamp, "translation", 0), [1.0, 100.0]);
    assert_eq!(frames(&window, lamp, "rotation", 2), [1.0, 100.0]);
    let end = translation(&window, lamp).x;
    go_to(&mut window, 1.0);
    assert!((translation(&window, lamp).x - (end - 3.0)).abs() < 1e-3);
    go_to(&mut window, 50.0);
    let middle = translation(&window, lamp).x;
    assert!(middle > end - 2.9 && middle < end - 0.1, "{middle}");
    // It plays in the game.
    assert!(window.state().world().get::<Playback>(lamp).is_some());
    no_message(&window);
}

#[test]
fn keys_are_dragged_and_it_can_be_undone() {
    let (mut window, lamp) = animated();
    let key = key_at(&window, "Position", 100.0);
    let moved = x_of(ruler(&window), 120.0) - key.x;
    // The others are still selected, and would follow.
    choose(&mut window, key);
    drag(&mut window, key, vec2(moved, 0.0));
    assert_eq!(frames(&window, lamp, "translation", 0), [1.0, 120.0]);
    assert_eq!(frames(&window, lamp, "rotation", 0), [1.0, 100.0]);
    undo(&mut window);
    assert_eq!(frames(&window, lamp, "translation", 0), [1.0, 100.0]);
    redo(&mut window);
    assert_eq!(frames(&window, lamp, "translation", 0), [1.0, 120.0]);
    no_message(&window);
}

#[test]
fn keys_follow_the_mouse_until_they_are_accepted() {
    let (mut window, lamp) = animated();
    let place = key_at(&window, "Position", 100.0);
    choose(&mut window, place);
    press(&mut window, Modifiers::NONE, Key::G);
    window.hover_at(place + vec2(60.0, 0.0));
    window.run_steps(2);
    let shown = frames(&window, lamp, "translation", 0);
    assert!(shown[1] > 100.0, "{shown:?}");
    press(&mut window, Modifiers::NONE, Key::Escape);
    assert_eq!(frames(&window, lamp, "translation", 0), [1.0, 100.0]);

    // The number is written, as in Blender.
    press(&mut window, Modifiers::NONE, Key::G);
    type_text(&mut window, "-20");
    press(&mut window, Modifiers::NONE, Key::Enter);
    assert_eq!(frames(&window, lamp, "translation", 0), [1.0, 80.0]);
    undo(&mut window);
    assert_eq!(frames(&window, lamp, "translation", 0), [1.0, 100.0]);
    no_message(&window);
}

#[test]
fn keys_are_copied_duplicated_and_deleted() {
    let (mut window, lamp) = animated();
    let place = key_at(&window, "Position", 1.0);
    choose(&mut window, place);
    press(&mut window, Modifiers::SHIFT, Key::D);
    type_text(&mut window, "30");
    press(&mut window, Modifiers::NONE, Key::Enter);
    assert_eq!(frames(&window, lamp, "translation", 1), [1.0, 31.0, 100.0]);
    // The copies are the selected ones.
    press(&mut window, Modifiers::NONE, Key::X);
    assert_eq!(frames(&window, lamp, "translation", 1), [1.0, 100.0]);
    // Something else than an object, which is still there.
    assert!(window.state().world().is_alive(lamp));

    choose(&mut window, place);
    window.event(editor_api::egui::Event::Copy);
    window.run_steps(2);
    go_to(&mut window, 200.0);
    window.hover_at(place);
    window.event(editor_api::egui::Event::Paste("keys".to_owned()));
    window.run_steps(3);
    assert_eq!(frames(&window, lamp, "translation", 1), [1.0, 100.0, 200.0]);
    no_message(&window);
}

#[test]
fn every_key_is_scaled_around_the_current_frame() {
    let (mut window, lamp) = animated();
    go_to(&mut window, 100.0);
    let place = key_at(&window, "Position", 60.0);
    window.hover_at(place);
    press(&mut window, Modifiers::NONE, Key::A);
    press(&mut window, Modifiers::NONE, Key::S);
    type_text(&mut window, "2");
    press(&mut window, Modifiers::NONE, Key::Enter);
    assert_eq!(frames(&window, lamp, "scale", 2), [-98.0, 100.0]);
    no_message(&window);
}

#[test]
fn a_menu_changes_the_interpolation() {
    let (mut window, lamp) = animated();
    let place = key_at(&window, "Position", 1.0);
    choose(&mut window, place);
    press(&mut window, Modifiers::NONE, Key::T);
    click(&mut window, "Rebond");
    let curves = window.state().world().get::<Curves>(lamp);
    let curves = curves.expect("it is animated");
    assert_eq!(curves.0[0].keys[0].interpolation, "bounce");
    assert_eq!(curves.0[0].keys[1].interpolation, "bezier");
    drop(curves);
    no_message(&window);
}

#[test]
fn space_plays_and_the_length_is_saved_in_the_scene() {
    let (mut window, _) = animated();
    let frame = |window: &Window| {
        let playhead = window.state().world().resource::<Playhead>();
        playhead.unwrap().0.unwrap()
    };
    assert_eq!(frame(&window), 100.0);
    press(&mut window, Modifiers::NONE, Key::Space);
    window.run_steps(10);
    assert!(frame(&window) > 100.5, "{}", frame(&window));
    press(&mut window, Modifiers::NONE, Key::Space);
    let stopped = frame(&window);
    window.run_steps(5);
    assert_eq!(frame(&window), stopped);

    write_number(&mut window, "Fin", "60");
    let timeline = |window: &Window| {
        let timelines = window.state().world().query::<&Timeline>();
        timelines.iter().next().copied()
    };
    assert_eq!(timeline(&window).unwrap().end, 60);
    undo(&mut window);
    assert_eq!(timeline(&window), None);
    no_message(&window);
}

#[test]
fn a_curve_is_changed_in_the_graph() {
    let (mut window, lamp) = animated();
    open_tab(&mut window, "Courbes");
    // The first one is for the position.
    let line = window.get_all_by_role_and_label(Role::Button, "X").next();
    line.expect("the curve is listed").click();
    window.run_steps(3);
    open_tab(&mut window, "Courbe");
    click(&mut window, "Ajouter un modificateur");
    click(&mut window, "Cycles");
    let has_cycles = |window: &Window| {
        let curves = window.state().world().get::<Curves>(lamp);
        curves.unwrap().0[0].modifiers.len()
    };
    assert_eq!(has_cycles(&window), 1);
    undo(&mut window);
    assert_eq!(has_cycles(&window), 0);

    // Every key is in view, so they can all be moved up.
    let above = ruler(&window).center_bottom() + vec2(0.0, 60.0);
    window.hover_at(above);
    press(&mut window, Modifiers::NONE, Key::A);
    press(&mut window, Modifiers::NONE, Key::G);
    press(&mut window, Modifiers::NONE, Key::Y);
    type_text(&mut window, "2");
    let value = |window: &Window| {
        let curves = window.state().world().get::<Curves>(lamp);
        curves.unwrap().0[0].keys[1].value
    };
    let before = value(&window) - 2.0;
    press(&mut window, Modifiers::NONE, Key::Enter);
    assert!((value(&window) - before - 2.0).abs() < 1e-3);
    undo(&mut window);
    assert!((value(&window) - before).abs() < 1e-3);
    no_message(&window);
}

#[test]
fn a_box_selects_keys_and_a_lock_protects_them() {
    let (mut window, lamp) = animated();
    let top = key_at(&window, "Position", 90.0) - vec2(0.0, 5.0);
    drag(&mut window, top, vec2(60.0, 10.0));
    window.hover_at(top);
    press(&mut window, Modifiers::NONE, Key::Delete);
    assert_eq!(frames(&window, lamp, "translation", 0), [1.0]);
    assert_eq!(frames(&window, lamp, "rotation", 0), [1.0, 100.0]);

    click(&mut window, "Verrouiller Rotation");
    let place = key_at(&window, "Rotation", 100.0);
    choose(&mut window, place);
    press(&mut window, Modifiers::NONE, Key::Delete);
    assert_eq!(frames(&window, lamp, "rotation", 0), [1.0, 100.0]);
    assert!(window.state().world().is_alive(lamp));
    no_message(&window);
}

/// The middle button moves the view, and nothing else.
#[test]
fn the_view_moves_without_changing_anything() {
    let (mut window, lamp) = animated();
    let from = key_at(&window, "Position", 60.0);
    window.hover_at(from);
    window.run_steps(1);
    window.event(editor_api::egui::Event::PointerButton {
        pos: from,
        button: PointerButton::Middle,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    window.run_steps(1);
    window.hover_at(from + vec2(40.0, 0.0));
    window.run_steps(1);
    window.event(editor_api::egui::Event::PointerButton {
        pos: from + vec2(40.0, 0.0),
        button: PointerButton::Middle,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    window.run_steps(2);
    let place = key_at(&window, "Position", 100.0) + vec2(40.0, 0.0);
    choose(&mut window, place);
    press(&mut window, Modifiers::NONE, Key::X);
    assert_eq!(frames(&window, lamp, "translation", 0), [1.0]);
    no_message(&window);
}

#[test]
fn the_keyboard_is_for_the_keys_that_move() {
    let (mut window, lamp) = animated();
    let place = key_at(&window, "Position", 100.0);
    let both = [1.0, 100.0];
    choose(&mut window, place);
    press(&mut window, Modifiers::NONE, Key::G);
    type_text(&mut window, "20");
    // It corrects the number, and deletes nothing.
    press(&mut window, Modifiers::NONE, Key::Backspace);
    // Undoing or saving would mix what was accepted and what was not.
    undo(&mut window);
    press(&mut window, Modifiers::NONE, Key::S);
    press(&mut window, Modifiers::NONE, Key::X);
    assert_eq!(frames(&window, lamp, "translation", 0), [1.0, 102.0]);
    press(&mut window, Modifiers::NONE, Key::Escape);
    assert_eq!(frames(&window, lamp, "translation", 0), both);

    // The click that accepts does not select something else.
    press(&mut window, Modifiers::NONE, Key::G);
    let goal = place + vec2(60.0, 20.0);
    choose(&mut window, goal);
    let moved = frames(&window, lamp, "translation", 0);
    assert!(moved[1] > 100.0);
    press(&mut window, Modifiers::NONE, Key::X);
    assert_eq!(frames(&window, lamp, "translation", 0), [1.0]);
    undo(&mut window);
    undo(&mut window);
    assert_eq!(frames(&window, lamp, "translation", 0), both);
    no_message(&window);
}

#[test]
fn the_length_can_change_without_losing_the_selection() {
    let (mut window, lamp) = animated();
    write_number(&mut window, "Fin", "60");
    assert_eq!(window.state_mut().selection().entities(), [lamp]);
    undo(&mut window);
    assert_eq!(window.state_mut().selection().entities(), [lamp]);
}

#[test]
fn hidden_curves_do_not_change_in_the_graph() {
    let (mut window, lamp) = animated();
    open_tab(&mut window, "Courbes");
    click(&mut window, "Masquer Rotation");
    let above = ruler(&window).center_bottom() + vec2(0.0, 60.0);
    window.hover_at(above);
    press(&mut window, Modifiers::NONE, Key::X);
    assert_eq!(frames(&window, lamp, "translation", 0), [1.0]);
    assert_eq!(frames(&window, lamp, "rotation", 0), [1.0, 100.0]);
    no_message(&window);
}

#[test]
fn undoing_a_move_keeps_the_same_key() {
    let (mut window, lamp) = animated();
    go_to(&mut window, 200.0);
    let above = ruler(&window).center();
    window.hover_at(above);
    press(&mut window, Modifiers::NONE, Key::I);
    let first = key_at(&window, "Position", 1.0);
    choose(&mut window, first);
    // Past the key at 100.
    let step = x_of(ruler(&window), 151.0) - x_of(ruler(&window), 1.0);
    drag(&mut window, first, vec2(step, 0.0));
    assert_eq!(
        frames(&window, lamp, "translation", 0),
        [100.0, 151.0, 200.0]
    );
    undo(&mut window);
    window.hover_at(first);
    window.run_steps(1);
    press(&mut window, Modifiers::NONE, Key::Delete);
    assert_eq!(frames(&window, lamp, "translation", 0), [100.0, 200.0]);
}
