//! The tools of the sculptures that work on a part of the view.

use crate::assistant::{Session, run};
use crate::scenes::Copy;
use crate::sculpting::{
    CENTER, add_ball, groups, open_ball, protected, put_away, ready, stroke, volume,
};
use crate::weights::mesh;
use crate::window::*;
use edit_mesh_types::{Domain, names};
use editor_api::egui::accesskit::Role;
use editor_api::egui::{Event, Key, Modifiers, PointerButton, Vec2, vec2};
use egui_kittest::kittest::Queryable;
use glam::Vec3;
use serde_json::json;

/// Drags the mouse over the view, and waits for what it does.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `modifiers` - The keys that are held.
/// * `from` - Where the button goes down, from the middle of the view.
/// * `to` - Where it goes up.
pub fn drag(window: &mut Window, modifiers: Modifiers, from: Vec2, to: Vec2) {
    window.hover_at(CENTER + from);
    window.run_steps(1);
    for (place, pressed) in [(from, Some(true)), (to, None), (to, Some(false))] {
        move_to(window, modifiers, place, pressed);
    }
    ready(window);
}

/// Moves the mouse, for a frame.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `modifiers` - The keys that are held.
/// * `place` - Where it goes, from the middle of the view.
/// * `pressed` - Whether the button goes down or up. `None` if it stays as it is.
pub fn move_to(window: &mut Window, modifiers: Modifiers, place: Vec2, pressed: Option<bool>) {
    let pos = CENTER + place;
    window.hover_at(pos);
    let events = &mut window.input_mut().events;
    events.extend(pressed.map(|pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers,
    }));
    window.run_steps(1);
}

/// Chooses what the user draws.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `shape` - What they read.
fn choose_shape(window: &mut Window, shape: &str) {
    window
        .get_by_role_and_label(Role::RadioButton, shape)
        .click();
    window.run_steps(2);
}

/// Takes a tool of the toolbar. A brush can have the same name.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `tool` - What the user reads.
pub fn click_tool(window: &mut Window, tool: &str) {
    let tools = window.get_all_by_role_and_label(Role::Button, tool);
    let tool = tools.min_by(|a, b| a.rect().top().total_cmp(&b.rect().top()));
    tool.unwrap().click();
    window.run_steps(3);
}

#[test]
fn a_box_protects_a_part_of_the_view_and_control_frees_it() {
    let (mut window, object) = open_ball();
    click_tool(&mut window, "Protéger");
    let half = Vec2::splat(60.0);
    drag(&mut window, Modifiers::NONE, -half, half);
    let first = protected(&mesh(&window, object));
    assert!(first > 0.0);
    drag(&mut window, Modifiers::COMMAND, -half / 2.0, half / 2.0);
    let second = protected(&mesh(&window, object));
    assert!(second > 0.0 && second < first, "{second}, {first}");
    undo(&mut window);
    assert_eq!(protected(&mesh(&window, object)), first);
    click_tool(&mut window, "Protéger");
    let before = mesh(&window, object);
    stroke(&mut window, Modifiers::NONE, vec2(150.0, 0.0));
    assert_ne!(mesh(&window, object).positions(), before.positions());
    no_message(&window);
}

#[test]
fn a_key_takes_the_tool_and_gives_the_brush_back() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    window.hover_at(CENTER);
    window.run_steps(1);
    press(&mut window, Modifiers::NONE, Key::B);
    let half = Vec2::splat(60.0);
    drag(&mut window, Modifiers::NONE, -half, half);
    let after = mesh(&window, object);
    assert_eq!(after.positions(), before.positions());
    assert!(protected(&after) > 0.0);
    window.hover_at(CENTER);
    window.run_steps(1);
    press(&mut window, Modifiers::NONE, Key::B);
    drag(
        &mut window,
        Modifiers::NONE,
        vec2(120.0, 0.0),
        vec2(160.0, 0.0),
    );
    assert_ne!(mesh(&window, object).positions(), before.positions());
}

#[test]
fn a_polygon_puts_faces_away_and_escape_gives_it_up() {
    let (mut window, object) = open_ball();
    choose_shape(&mut window, "Polygone");
    click_tool(&mut window, "Masquer");
    let corners = [vec2(-60.0, 50.0), vec2(60.0, 50.0), vec2(0.0, -70.0)];
    let draw = |window: &mut Window, end: Key| {
        for corner in corners {
            click_at(window, CENTER + corner);
        }
        press(window, Modifiers::NONE, end);
        ready(window);
    };
    for corner in corners {
        click_at(&mut window, CENTER + corner);
    }
    click_tool(&mut window, "Protéger");
    click_tool(&mut window, "Masquer");
    window.hover_at(CENTER);
    window.run_steps(1);
    press(&mut window, Modifiers::NONE, Key::Enter);
    draw(&mut window, Key::Escape);
    assert_eq!(put_away(&mesh(&window, object)), 0);
    draw(&mut window, Key::Enter);
    assert!(put_away(&mesh(&window, object)) > 0);
    no_message(&window);
}

/// The second box starts while the first one is still at work.
#[test]
fn two_boxes_follow_each_other_closely() {
    let (mut window, object) = open_ball();
    click_tool(&mut window, "Masquer");
    let boxes = [[-150.0, -100.0], [-60.0, -10.0]].map(|[left, right]| {
        let place = |x: f32| vec2(x, if x == left { -40.0 } else { 40.0 });
        [place(left), place(right)]
    });
    let steps = boxes.map(|[from, to]| [(from, Some(true)), (to, None), (to, Some(false))]);
    for (place, pressed) in steps.concat() {
        move_to(&mut window, Modifiers::NONE, place, pressed);
    }
    ready(&mut window);
    let both = put_away(&mesh(&window, object));
    undo(&mut window);
    let first = put_away(&mesh(&window, object));
    assert!(first > 0 && both > first, "{first}, {both}");
}

#[test]
fn a_line_groups_one_side_and_flattens_another_one() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    click_tool(&mut window, "Aplatir");
    let [left, right] = [vec2(-180.0, -100.0), vec2(180.0, -100.0)];
    drag(&mut window, Modifiers::NONE, right, left);
    let after = mesh(&window, object);
    let top = |all: &[Vec3]| all.iter().map(|it| it.y).fold(f32::MIN, f32::max);
    assert!(top(after.positions()) < top(before.positions()) - 0.05);
    click_tool(&mut window, "Grouper");
    choose_shape(&mut window, "Ligne");
    let across = vec2(180.0, 0.0);
    drag(&mut window, Modifiers::NONE, -across, across);
    let groups = groups(&mesh(&window, object));
    assert!(groups.contains(&0) && groups.contains(&1));
    no_message(&window);
}

#[test]
fn a_box_cuts_the_mesh_and_what_is_left_can_be_sculpted() {
    let (mut window, object) = open_ball();
    click_tool(&mut window, "Couper");
    let before = mesh(&window, object);
    drag(
        &mut window,
        Modifiers::NONE,
        vec2(-300.0, -260.0),
        vec2(300.0, -60.0),
    );
    let cut = mesh(&window, object);
    assert!(volume(&cut) < volume(&before) * 0.9);
    choose_shape(&mut window, "Ajouter");
    drag(
        &mut window,
        Modifiers::NONE,
        vec2(-60.0, -20.0),
        vec2(60.0, 300.0),
    );
    assert!(volume(&mesh(&window, object)) > volume(&cut));
    undo(&mut window);
    ready(&mut window);
    click_tool(&mut window, "Couper");
    stroke(&mut window, Modifiers::NONE, vec2(60.0, 40.0));
    assert_ne!(mesh(&window, object).positions(), cut.positions());
    no_message(&window);
}

#[test]
fn an_ai_protects_what_is_behind_an_outline() {
    let mut session = Session::of(Copy::new(), open());
    let object = add_ball(&mut session.window);
    let area = |tool: &str, count: usize| {
        let corners = [[-0.5, 40.0, 1.0], [0.5, 40.0, 1.0], [0.0, 40.9, 1.0]];
        json!([{
            "action": "sculpt.area",
            "settings": {
                "tool": tool,
                "outline": &corners[..count],
                "view": { "from": [0.0, 40.0, 5.0], "ahead": [0.0, 0.0, -1.0], "up": [0.0, 1.0, 0.0] },
            },
        }])
    };
    run(&mut session, area("sculpt.area_mask", 3));
    let after = mesh(&session.window, object);
    let mask = after.values::<f32>(Domain::Vertex, names::MASK).unwrap();
    for (place, mask) in after.positions().iter().zip(mask) {
        assert!(*mask == 0.0 || place.y > -0.1, "{place}");
        assert!(*mask == 1.0 || place.with_z(0.0).distance(Vec3::Y * 0.3) > 0.1);
    }
    for (actions, reason) in [
        (area("sculpt.nothing", 3), "sculpt.area_group"),
        (area("sculpt.area_flatten", 3), "ligne"),
        (area("sculpt.area_mask", 1), "deux points"),
    ] {
        let refused = json!({ "label": "Non", "actions": actions });
        let error = session.refused("run_actions", refused);
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn an_ai_cuts_the_other_side_of_a_line() {
    let mut session = Session::of(Copy::new(), open());
    let object = add_ball(&mut session.window);
    let cut = |options: &[u32]| {
        json!([{
            "action": "sculpt.area",
            "settings": {
                "tool": "sculpt.area_trim",
                "outline": [[0.0, 39.5, 1.0], [0.0, 40.5, 1.0]],
                "view": { "from": [0.0, 40.0, 5.0], "ahead": [0.0, 0.0, -1.0], "up": [0.0, 1.0, 0.0] },
                "is_outside": true,
                "options": options,
            },
        }])
    };
    for (options, reason) in [([7, 0], "1 Ajouter"), ([0, 1], "surface")] {
        let refused = json!({ "label": "Non", "actions": cut(&options) });
        let error = session.refused("run_actions", refused);
        assert!(error.contains(reason), "{error}");
    }
    run(&mut session, cut(&[]));
    let after = mesh(&session.window, object);
    assert!(after.positions().iter().all(|place| place.x > -1e-3));
    assert!(after.positions().iter().any(|place| place.x > 0.4));
}

#[test]
fn a_cut_around_its_start_can_be_drawn_from_beside_the_mesh() {
    let (mut window, object) = open_ball();
    click_tool(&mut window, "Couper");
    let [from, to] = [vec2(-300.0, -260.0), vec2(20.0, 300.0)];
    drag(&mut window, Modifiers::NONE, from, to);
    let whole = volume(&mesh(&window, object));
    undo(&mut window);
    ready(&mut window);
    choose_shape(&mut window, "Locale");
    drag(&mut window, Modifiers::NONE, from, to);
    let around = volume(&mesh(&window, object));
    undo(&mut window);
    assert!(whole < around && around < volume(&mesh(&window, object)));
    no_message(&window);
}

/// Presses the button with Alt, which turns the view, moves the mouse and releases it.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `from` - Where the button goes down, from the middle of the view.
/// * `to` - Where it goes up.
pub fn turn_view(window: &mut Window, from: Vec2, to: Vec2) {
    let button = |place, pressed| Event::PointerButton {
        pos: CENTER + place,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::ALT,
    };
    let events = [
        Event::PointerMoved(CENTER + from),
        button(from, true),
        Event::PointerMoved(CENTER + to),
        button(to, false),
    ];
    for event in events {
        window.event_modifiers(event, Modifiers::ALT);
        window.run_steps(1);
    }
}

#[test]
fn turning_the_view_adds_no_corner_to_a_polygon() {
    let (mut window, object) = open_ball();
    choose_shape(&mut window, "Polygone");
    click_tool(&mut window, "Masquer");
    let [first, second, third] = [vec2(-60.0, 50.0), vec2(60.0, 50.0), vec2(0.0, -70.0)];
    let end = |window: &mut Window| {
        window.hover_at(CENTER + first);
        window.run_steps(1);
        press(window, Modifiers::NONE, Key::Enter);
        ready(window);
        put_away(&mesh(window, object))
    };
    for corner in [first, second] {
        click_at(&mut window, CENTER + corner);
    }
    turn_view(&mut window, third, third);
    assert_eq!(end(&mut window), 0);
    for corner in [first, second, third] {
        click_at(&mut window, CENTER + corner);
    }
    assert!(end(&mut window) > 0);
    no_message(&window);
}
