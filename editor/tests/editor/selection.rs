//! Several objects at once.

use crate::window::*;
use editor_api::egui::accesskit::Role;
use editor_api::egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use engine_api::ecs::{ChildOf, Entity};
use glam::{Quat, Vec3};
use light_types::PointLight;
use scene_types::{Name, Transform};
use std::f32::consts::FRAC_PI_2;

/// Two lamps that only differ by their range and their height.
fn open_with_lamps() -> (Window, [Entity; 2]) {
    let mut window = open();
    let world = window.state_mut().world_mut();
    let lamps = [("A", 11.0), ("B", 12.0)].map(|(name, range)| {
        let light = PointLight {
            range,
            ..PointLight::default()
        };
        let place = Transform::at(Vec3::new(3.0, range, 7.0));
        let name = Name(name.to_owned());
        world.spawn((name, light, place)).unwrap()
    });
    window.run_steps(2);
    (window, lamps)
}

fn click_with(window: &mut Window, keys: Modifiers, label: &str) {
    let row = window.get_by_role_and_label(Role::Button, label);
    row.click_modifiers(keys);
    window.run_steps(3);
}

fn write_number(window: &mut Window, field: &str, text: &str) {
    let field = window.get_by_role_and_label(Role::SpinButton, field);
    field.focus();
    window.run_steps(2);
    press(window, Modifiers::COMMAND, Key::A);
    type_text(window, text);
    press(window, Modifiers::NONE, Key::Enter);
}

fn selected(window: &mut Window) -> Vec<Entity> {
    window.state_mut().selection().entities().to_vec()
}

#[test]
fn rows_are_added_one_by_one_or_as_a_range() {
    let (mut window, [a, b]) = open_with_lamps();
    click(&mut window, "B");
    click_with(&mut window, Modifiers::COMMAND, "A");
    assert_eq!(selected(&mut window), [b, a]);
    click_with(&mut window, Modifiers::COMMAND, "B");
    assert_eq!(selected(&mut window), [a]);

    click(&mut window, "Crates");
    click_with(&mut window, Modifiers::SHIFT, "B");
    let range = selected(&mut window);
    let crates = find(window.state().world(), "Crates");
    assert_eq!(range.last(), Some(&crates));
    assert!(range.contains(&a) && range.contains(&b));
}

#[test]
fn a_change_goes_to_every_selected_object_and_leaves_the_rest() {
    let (mut window, lamps) = open_with_lamps();
    click(&mut window, "A");
    click_with(&mut window, Modifiers::COMMAND, "B");
    // The intensity is the same: it moves for both.
    drag_number(&mut window, "10");
    let read = |window: &Window| {
        lamps.map(|lamp| *window.state().world().get::<PointLight>(lamp).unwrap())
    };
    let [first, second] = read(&window);
    assert!(first.intensity > 10.0);
    assert_eq!(first.intensity, second.intensity);
    assert_eq!([first.range, second.range], [11.0, 12.0]);

    // The ranges differ: a number written there replaces both.
    let field = window.get_by_role_and_label(Role::SpinButton, "Portée");
    assert_eq!(field.value().as_deref(), Some("Plusieurs"));
    write_number(&mut window, "Portée", "5");
    assert_eq!(read(&window).map(|light| light.range), [5.0, 5.0]);
    undo(&mut window);
    assert_eq!(read(&window), [first, second]);
    no_message(&window);
}

#[test]
fn a_parent_and_its_child_are_deleted_together() {
    let (mut window, [a, b]) = open_with_lamps();
    let world = window.state_mut().world_mut();
    world.insert(b, ChildOf(a)).unwrap();
    window.state_mut().selection().select_all([a, b]);
    window.run_steps(3);
    press(&mut window, Modifiers::NONE, Key::Delete);
    let alive = |window: &Window| [a, b].map(|it| window.state().world().is_alive(it));
    assert_eq!(alive(&window), [false, false]);
    undo(&mut window);
    assert_eq!(alive(&window), [true, true]);
    assert_eq!(selected(&mut window), [a]);
    no_message(&window);
}

#[test]
fn an_angle_changes_without_the_others() {
    let (mut window, lamps) = open_with_lamps();
    let world = window.state_mut().world_mut();
    for (lamp, turn) in lamps.into_iter().zip([0.5, 1.0]) {
        let mut place = world.get_mut::<Transform>(lamp).unwrap();
        place.rotation = Quat::from_rotation_y(turn);
    }
    click(&mut window, "A");
    click_with(&mut window, Modifiers::COMMAND, "B");
    write_number(&mut window, "Rotation X", "90");
    let world = window.state().world();
    for (lamp, turn) in lamps.into_iter().zip([0.5, 1.0]) {
        let expected = Quat::from_rotation_y(turn) * Quat::from_rotation_x(FRAC_PI_2);
        let rotation = world.get::<Transform>(lamp).unwrap().rotation;
        assert!(rotation.angle_between(expected) < 1e-2, "{rotation}");
    }
}

#[test]
fn a_mixed_box_stays_when_something_else_changes() {
    let mut window = open_with(TestPlugin, TestPanels::default());
    let world = window.state_mut().world_mut();
    let objects = [false, true].map(|is_on| {
        let sample = Sample {
            is_on,
            ..Sample::default()
        };
        world.spawn(sample).unwrap()
    });
    window.run_steps(2);
    window.state_mut().selection().select_all(objects);
    window.run_steps(3);
    write_number(&mut window, "Cell X", "4");
    let world = window.state().world();
    for (object, is_on) in objects.into_iter().zip([false, true]) {
        let sample = world.get::<Sample>(object).unwrap();
        assert_eq!((sample.cell.x, sample.is_on), (4, is_on));
    }
}
