//! The handles that move, turn and resize what is free of a sculpture, and their pivot.

use crate::assistant::{Session, run};
use crate::scenes::Copy;
use crate::sculpt_areas::{self, click_tool, move_to};
use crate::sculpting::{CENTER, add_ball, open_ball, ready, show_ball, volume};
use crate::weights::mesh;
use crate::window::*;
use edit_mesh_types::{Domain, EditMesh, names};
use editor_api::egui::accesskit::Role;
use editor_api::egui::{Event, Key, Modifiers, PointerButton, Vec2, vec2};
use egui_kittest::kittest::Queryable;
use glam::{Quat, Vec3};
use scene_types::Transform;
use serde_json::json;
use std::f32::consts::FRAC_PI_2;

/// The middle of the ball on the screen, from the place that the other tests press.
const MIDDLE: Vec2 = vec2(-5.0, 55.0);

/// Drags the mouse from a place to another one, both from the middle of the ball.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `modifiers` - The keys that are held.
/// * `from` - Where the button goes down.
/// * `to` - Where it goes up.
fn drag(window: &mut Window, modifiers: Modifiers, from: Vec2, to: Vec2) {
    hold(window, modifiers);
    sculpt_areas::drag(window, modifiers, MIDDLE + from, MIDDLE + to);
    hold(window, Modifiers::NONE);
}

/// Holds keys from now on, and no other one.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `keys` - The keys.
fn hold(window: &mut Window, keys: Modifiers) {
    let event = Event::ModifiersChanged(keys);
    window.input_mut().events.push(event);
}

/// What the field of the pivot says.
///
/// # Arguments
///
/// * `window` - The window of the editor.
fn pivot(window: &Window) -> Option<String> {
    window
        .get_by_role_and_label(Role::ComboBox, "Pivot")
        .value()
}

/// How far each vertex went.
///
/// # Arguments
///
/// * `before` - The mesh before.
/// * `after` - The mesh after.
fn motions(before: &EditMesh, after: &EditMesh) -> Vec<Vec3> {
    let places = before.positions().iter().zip(after.positions());
    places.map(|(before, after)| *after - *before).collect()
}

/// Presses a place of the view with the right button and Shift.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `place` - The place, from the middle of the view.
fn place_pivot(window: &mut Window, place: Vec2) {
    window.hover_at(CENTER + place);
    window.run_steps(1);
    hold(window, Modifiers::SHIFT);
    for pressed in [true, false] {
        window.input_mut().events.push(Event::PointerButton {
            pos: CENTER + place,
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::SHIFT,
        });
        window.run_steps(1);
    }
    hold(window, Modifiers::NONE);
    window.run_steps(2);
}

#[test]
fn an_arrow_moves_the_sculpture_along_its_axis() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    click_tool(&mut window, "Déplacer");
    drag(
        &mut window,
        Modifiers::NONE,
        vec2(0.0, -60.0),
        vec2(0.0, -100.0),
    );
    let after = mesh(&window, object);
    let all = motions(&before, &after);
    assert!(all[0].y > 0.01);
    let same = all
        .iter()
        .all(|motion| motion.distance(Vec3::Y * all[0].y) < 1e-4);
    assert!(same);
    undo(&mut window);
    ready(&mut window);
    assert_eq!(*mesh(&window, object), *before);
    no_message(&window);
}

#[test]
fn what_is_protected_stays_and_escape_gives_the_rest_back() {
    let (mut window, object) = open_ball();
    click(&mut window, "Protéger");
    drag(
        &mut window,
        Modifiers::NONE,
        vec2(-300.0, -250.0),
        vec2(300.0, 0.0),
    );
    let before = mesh(&window, object);
    click_tool(&mut window, "Redimensionner");
    choose_in(&mut window, "Pivot", "Origine de l'objet");
    let [start, end] = [MIDDLE, MIDDLE + vec2(60.0, 0.0)];
    move_to(&mut window, Modifiers::NONE, start, Some(true));
    move_to(&mut window, Modifiers::NONE, end, None);

    press(&mut window, Modifiers::NONE, Key::Escape);
    move_to(&mut window, Modifiers::NONE, end, Some(false));
    ready(&mut window);
    assert_eq!(*mesh(&window, object), *before);
    drag(
        &mut window,
        Modifiers::NONE,
        vec2(0.0, 0.0),
        vec2(60.0, 0.0),
    );
    let after = mesh(&window, object);
    assert!(volume(&after) > volume(&before) * 1.2);
    let mask = before.values::<f32>(Domain::Vertex, names::MASK);
    let mask = mask.unwrap().iter().copied();
    let moved = motions(&before, &after).into_iter().zip(mask);
    let is_right = |(motion, mask): (Vec3, f32)| mask < 1.0 || motion == Vec3::ZERO;
    assert!(moved.into_iter().all(is_right));
    no_message(&window);
}

#[test]
fn the_pivot_goes_where_the_user_presses_and_follows_the_sculpture() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    click_tool(&mut window, "Redimensionner");
    let place = vec2(0.0, -120.0);
    place_pivot(&mut window, MIDDLE + place);
    assert_eq!(pivot(&window).as_deref(), Some("Placé à la main"));
    drag(&mut window, Modifiers::NONE, place, place + vec2(80.0, 0.0));
    let after = mesh(&window, object);
    let factor = volume(&after) / volume(&before);
    assert!(factor > 2.0, "{factor}");
    let far = after.positions().iter().map(|place| place.y);
    let [low, high] = far.fold([0.0f32; 2], |[low, high], y| [low.min(y), high.max(y)]);
    assert!(-low > high + 0.3, "{low} {high}");
    choose_in(&mut window, "Pivot", "Bord du masque");
    assert_eq!(pivot(&window).as_deref(), Some("Bord du masque"));
    no_message(&window);
}

#[test]
fn everything_can_be_done_at_once_and_step_by_step() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    click_tool(&mut window, "Tout en un");
    choose_in(&mut window, "Pivot", "Origine de l'objet");
    drag(
        &mut window,
        Modifiers::COMMAND,
        vec2(0.0, -100.0),
        vec2(0.0, -160.0),
    );
    let height = motions(&before, &mesh(&window, object))[0].y;
    assert!(height > 0.0 && (height / 0.25).fract() < 1e-3, "{height}");
    undo(&mut window);
    ready(&mut window);
    click_box(&mut window, "Miroir X");
    drag(
        &mut window,
        Modifiers::NONE,
        vec2(122.0, 0.0),
        vec2(122.0, -60.0),
    );
    let after = mesh(&window, object);
    assert!((volume(&after) - volume(&before)).abs() < 1e-2);
    assert!(
        motions(&before, &after)
            .iter()
            .any(|motion| motion.length() > 0.1)
    );
    no_message(&window);
}

#[test]
fn the_action_does_what_the_handle_did() {
    let mut session = Session::of(Copy::new(), open());
    let object = show_ball(&mut session.window);
    let window = &mut session.window;
    click_tool(window, "Déplacer");
    drag(
        window,
        Modifiers::COMMAND,
        vec2(0.0, -60.0),
        vec2(0.0, -160.0),
    );
    let drawn = mesh(window, object);
    undo(window);
    ready(window);
    let height = motions(&mesh(window, object), &drawn)[0].y;
    let settings = json!({ "offset": [0.0, height, 0.0] });
    run(
        &mut session,
        json!([{ "action": "sculpt.transform", "settings": settings }]),
    );
    let after = mesh(&session.window, object);
    let far = motions(&drawn, &after).into_iter().map(Vec3::length);
    assert!(far.fold(0.0, f32::max) < 1e-4);
}

#[test]
fn the_sides_of_a_mirror_go_away_from_each_other() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    click_tool(&mut window, "Déplacer");
    drag(
        &mut window,
        Modifiers::NONE,
        vec2(60.0, 16.0),
        vec2(90.0, 24.0),
    );
    let after = mesh(&window, object);
    let far = motions(&before, &after)[0].x.abs().max(0.05);
    for (before, after) in before.positions().iter().zip(after.positions()) {
        let side = if before.x.abs() < 1e-4 {
            0.0
        } else {
            before.x.signum()
        };
        assert!((after.x - before.x) * side >= 0.0);
        assert!(side == 0.0 || (after.x - before.x).abs() > far * 0.5);
    }
    no_message(&window);
}

#[test]
fn a_click_on_a_handle_changes_nothing() {
    let (mut window, object) = open_ball();
    let world = window.state_mut().world_mut();
    let mut place = world.get_mut::<Transform>(object).unwrap();
    place.rotation = Quat::from_rotation_z(0.5) * Quat::from_rotation_x(0.3);
    place.scale = Vec3::new(1.1, 0.9, 1.2);
    ready(&mut window);
    let before = mesh(&window, object);
    click_tool(&mut window, "Déplacer");
    drag(
        &mut window,
        Modifiers::NONE,
        vec2(0.0, -60.0),
        vec2(0.0, -60.0),
    );
    assert!(std::sync::Arc::ptr_eq(&before, &mesh(&window, object)));
    drag(
        &mut window,
        Modifiers::NONE,
        vec2(0.0, -60.0),
        vec2(0.0, -90.0),
    );
    assert_ne!(*before, *mesh(&window, object));
    no_message(&window);
}

#[test]
fn an_ai_turns_a_sculpture_around_a_place_of_the_world() {
    let mut session = Session::of(Copy::new(), open());
    let object = add_ball(&mut session.window);
    let turn = Quat::from_rotation_z(FRAC_PI_2);
    let world = session.window.state_mut().world_mut();
    world.get_mut::<Transform>(object).unwrap().rotation = turn;
    session.window.run_steps(2);
    let before = mesh(&session.window, object);
    let transform = |settings| json!([{ "action": "sculpt.transform", "settings": settings }]);
    for (settings, reason) in [
        (
            json!({ "pivot_at": "sculpt.nowhere" }),
            "sculpt.pivot_border",
        ),
        (
            json!({ "angle": 10.0, "axis": [0.0, 0.0, 0.0] }),
            "direction",
        ),
        (
            json!({ "pivot_at": "sculpt.pivot_border", "angle": 10.0 }),
            "nulle part",
        ),
        (json!({}), "Rien ne changerait"),
    ] {
        let refused = json!({ "label": "Non", "actions": transform(settings) });
        let error = session.refused("run_actions", refused);
        assert!(error.contains(reason), "{error}");
    }
    let settings = json!({
        "angle": 90.0,
        "axis": [0.0, 2.0, 0.0],
        "factors": [2.0, 1.0, 1.0],
        "offset": [0.0, 3.0, 0.0],
        "pivot": [1.0, 40.0, 0.0],
    });
    run(&mut session, transform(settings));
    let after = mesh(&session.window, object);
    for (before, after) in before.positions().iter().zip(after.positions()) {
        let [before, after] = [before, after].map(|place| turn * *place);
        let wide = (before.x - 1.0) * 2.0;
        let goal = Vec3::new(1.0 + before.z, before.y + 3.0, -wide);
        assert!(after.distance(goal) < 1e-3, "{before} {after}");
    }
}

#[test]
fn a_placed_pivot_comes_back_with_what_is_undone() {
    let (mut window, object) = open_ball();
    let start = mesh(&window, object);
    click_tool(&mut window, "Déplacer");
    let place = vec2(0.0, -120.0);
    place_pivot(&mut window, MIDDLE + place);
    let pull = |window: &mut Window, tool: &str, from: Vec2, by: Vec2| {
        click_tool(window, tool);
        drag(window, Modifiers::NONE, from, from + by);
        mesh(window, object)
    };
    let move_up = |window: &mut Window| {
        let handle = place + vec2(0.0, -60.0);
        pull(window, "Déplacer", handle, vec2(0.0, -40.0))
    };
    let resize =
        |window: &mut Window, from: Vec2| pull(window, "Redimensionner", from, vec2(60.0, 0.0));
    let take_back = |window: &mut Window| {
        undo(window);
        ready(window);
    };
    let first = resize(&mut window, place);
    assert!(*first != *start);
    take_back(&mut window);
    assert!(*move_up(&mut window) != *start);
    take_back(&mut window);
    assert!(*mesh(&window, object) == *start);
    assert!(*resize(&mut window, place) == *first);
    take_back(&mut window);

    let moved = move_up(&mut window);
    let higher = place + vec2(0.0, -40.0);
    let second = resize(&mut window, higher);
    assert!(*second != *moved);
    take_back(&mut window);
    take_back(&mut window);
    redo(&mut window);
    ready(&mut window);
    assert!(*mesh(&window, object) == *moved);
    let end = higher + vec2(60.0, 0.0);
    drag(&mut window, Modifiers::NONE, higher, end);
    assert!(*mesh(&window, object) == *second);
    no_message(&window);
}
