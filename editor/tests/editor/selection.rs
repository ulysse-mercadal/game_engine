//! Several objects at once.

use crate::window::*;
use editor_api::egui::accesskit::Role;
use editor_api::egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use engine_api::ecs::{ChildOf, Entity};
use glam::Vec3;
use light_types::PointLight;
use scene_types::{Name, Transform};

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
    field.focus();
    window.run_steps(2);
    type_text(&mut window, "5");
    press(&mut window, Modifiers::NONE, Key::Enter);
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
