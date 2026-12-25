//! Objects changed with the mouse, in the view.

use crate::window::*;
use editor_api::egui::accesskit::Role;
use editor_api::egui::{Key, Modifiers, Pos2, Vec2, pos2, vec2};
use editor_api::ui_kit::view;
use egui_kittest::kittest::{NodeT, Queryable};
use engine_api::ecs::ChildOf;
use glam::Vec3;
use scene_types::Transform;

/// Selects the bottom crate, which is at the origin, and takes a tool.
///
/// # Arguments
///
/// * `tool` - The key of the tool.
fn open_on_crate(tool: Key) -> Window {
    let mut window = open();
    click_at(&mut window, pos2(695.0, 420.0));
    press(&mut window, Modifiers::NONE, tool);
    window
}

/// The place of the selected crate.
///
/// # Arguments
///
/// * `window` - The window.
fn crate_place(window: &mut Window) -> Transform {
    let entity = window.state_mut().selection().main();
    let entity = entity.expect("the crate is selected");
    *window.state().world().get::<Transform>(entity).unwrap()
}

/// The end of the handle of an axis: the tip of the last line of its color.
///
/// # Arguments
///
/// * `window` - The window.
/// * `axis` - The axis: 0 for X, 1 for Y and 2 for Z.
fn end_of_axis(window: &Window, axis: usize) -> Pos2 {
    use editor_api::egui::Shape;
    let shapes = window.output().shapes.iter().map(|clipped| &clipped.shape);
    let mut ends = shapes.filter_map(|shape| match shape {
        Shape::LineSegment { points, stroke } => {
            let is_handle = stroke.width == 2.5 && stroke.color == view::AXES[axis];
            is_handle.then_some(points[1])
        }
        _ => None,
    });
    ends.next_back().expect("the handle is drawn")
}

/// Drags the mouse, and keeps its button pressed.
///
/// # Arguments
///
/// * `window` - The window.
/// * `start` - Where it is pressed.
/// * `moved` - How far it goes.
fn drag(window: &mut Window, start: Pos2, moved: Vec2) {
    window.hover_at(start);
    window.run_steps(1);
    window.drag_at(start);
    window.run_steps(1);
    for step in 1..=5 {
        window.hover_at(start + moved * step as f32 / 5.0);
        window.run_steps(1);
    }
}

/// Releases the button of the mouse.
///
/// # Arguments
///
/// * `window` - The window.
/// * `end` - Where the mouse is.
fn drop(window: &mut Window, end: Pos2) {
    window.drop_at(end);
    window.run_steps(3);
}

/// The arrow follows the mouse, apart from the perspective.
#[test]
fn an_arrow_moves_an_object_along_one_axis() {
    let mut window = open_on_crate(Key::W);
    let old = crate_place(&mut window);
    let start = end_of_axis(&window, 1);
    let up = vec2(0.0, -60.0);
    drag(&mut window, start, up);
    drop(&mut window, start + up);
    let new = crate_place(&mut window);
    let moved = new.translation - old.translation;
    assert!(moved.y > 0.2, "{moved}");
    assert!(moved.x.abs() < 1e-4 && moved.z.abs() < 1e-4, "{moved}");
    let end = end_of_axis(&window, 1);
    let expected = start + up;
    assert!(end.distance(expected) < 8.0, "{end:?} is not {expected:?}");

    undo(&mut window);
    assert_eq!(crate_place(&mut window), old);
    no_message(&window);
}

#[test]
fn the_magnet_gives_whole_steps() {
    let mut window = open_on_crate(Key::W);
    window
        .get_by_role_and_label(Role::CheckBox, "Aimant")
        .click();
    window.run_steps(2);
    let old = crate_place(&mut window);
    let start = end_of_axis(&window, 1);
    let up = vec2(0.0, -60.0);
    drag(&mut window, start, up);
    drop(&mut window, start + up);
    let steps = (crate_place(&mut window).translation.y - old.translation.y) / 0.25;
    assert!(steps >= 0.9, "{steps}");
    assert!((steps - steps.round()).abs() < 1e-3, "{steps}");
}

#[test]
fn a_size_changes_along_one_axis() {
    let mut window = open_on_crate(Key::R);
    let old = crate_place(&mut window);
    let start = end_of_axis(&window, 1);
    let up = vec2(0.0, -50.0);
    drag(&mut window, start, up);
    drop(&mut window, start + up);
    let new = crate_place(&mut window);
    let factors = new.scale / old.scale;
    assert!(factors.y > 1.2, "{factors}");
    assert_eq!(factors.with_y(1.0), Vec3::ONE);
}

#[test]
fn escape_takes_back_what_a_tool_did() {
    let mut window = open_on_crate(Key::W);
    let old = crate_place(&mut window);
    let start = end_of_axis(&window, 1);
    drag(&mut window, start, vec2(0.0, -60.0));
    assert_ne!(crate_place(&mut window), old);
    press(&mut window, Modifiers::NONE, Key::Escape);
    window.hover_at(start);
    window.run_steps(2);
    drop(&mut window, start);
    assert_eq!(crate_place(&mut window), old);
    let undo = window.get_by_role_and_label(Role::Button, "Annuler");
    assert!(undo.accesskit_node().is_disabled());
    no_message(&window);
}

/// The ring around everything is a bit further than the arrows, that lean.
#[test]
fn an_object_is_turned_by_the_ring_around_it() {
    let mut window = open_on_crate(Key::W);
    let old = crate_place(&mut window);
    let top = end_of_axis(&window, 1);
    press(&mut window, Modifiers::NONE, Key::E);
    let start = top - vec2(0.0, 1.0) * ring_offset(&window, top);
    let moved = vec2(60.0, 0.0);
    drag(&mut window, start, moved);
    drop(&mut window, start + moved);
    let new = crate_place(&mut window);
    let angle = old.rotation.angle_between(new.rotation);
    assert!((angle - 60.0 / 111.0).abs() < 0.05, "{angle}");
    assert_eq!(new.scale, old.scale);
}

#[test]
fn angles_of_the_properties_follow_the_magnet() {
    let mut window = open_on_crate(Key::W);
    window
        .get_by_role_and_label(Role::CheckBox, "Aimant")
        .click();
    window.run_steps(2);
    let old = crate_place(&mut window);
    drag_number(&mut window, "0.0");
    let angle = crate_place(&mut window)
        .rotation
        .angle_between(old.rotation);
    let steps = angle.to_degrees() / 15.0;
    assert!(steps > 0.9, "{steps}");
    assert!((steps - steps.round()).abs() < 1e-2, "{steps}");
}

#[test]
fn a_tool_is_kept_until_the_mouse_is_released() {
    let mut window = open_on_crate(Key::W);
    let start = end_of_axis(&window, 1);
    let up = vec2(0.0, -60.0);
    drag(&mut window, start, up);
    press(&mut window, Modifiers::NONE, Key::Q);
    drop(&mut window, start + up);
    let moved = crate_place(&mut window);
    press(&mut window, Modifiers::NONE, Key::Q);
    window.hover_at(start + vec2(80.0, 90.0));
    press(&mut window, Modifiers::NONE, Key::W);
    assert_eq!(crate_place(&mut window), moved);
    undo(&mut window);
    assert_ne!(crate_place(&mut window), moved);
}

/// A child of a selected object stays where it is from its parent, which already moves
/// it.
#[test]
fn several_objects_turn_around_the_main_one() {
    let mut window = open();
    let world = window.state_mut().world_mut();
    let near = world.spawn(Transform::at(Vec3::Y)).unwrap();
    let below = Transform::at(Vec3::X);
    let child = world.spawn((below, ChildOf(near))).unwrap();
    let main = world.spawn(Transform::default()).unwrap();
    window.run_steps(2);
    let selection = window.state_mut().selection();
    selection.select_all([child, near, main]);
    press(&mut window, Modifiers::NONE, Key::W);
    let top = end_of_axis(&window, 1);
    press(&mut window, Modifiers::NONE, Key::E);
    let start = top - vec2(0.0, 1.0) * ring_offset(&window, top);
    let moved = vec2(60.0, 0.0);
    drag(&mut window, start, moved);
    drop(&mut window, start + moved);

    let world = window.state().world();
    let place = |entity| *world.get::<Transform>(entity).unwrap();
    assert_eq!(place(main).translation, Vec3::ZERO);
    let turned = place(near);
    assert!(turned.translation.distance(Vec3::Y) > 0.3);
    assert!((turned.translation.length() - 1.0).abs() < 1e-4);
    assert_eq!(place(child), below);
}

/// How far above a point the outer ring is.
///
/// # Arguments
///
/// * `window` - The window.
/// * `point` - The point.
fn ring_offset(window: &Window, point: Pos2) -> f32 {
    use editor_api::egui::Shape;
    let shapes = window.output().shapes.iter().map(|clipped| &clipped.shape);
    let highest = shapes.filter_map(|shape| match shape {
        Shape::LineSegment { points, stroke } if stroke.width == 1.5 => Some(points[0].y),
        _ => None,
    });
    point.y - highest.fold(f32::INFINITY, f32::min)
}
