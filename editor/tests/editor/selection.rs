//! Several objects at once.

use crate::assistant::Session;
use crate::object_tools::{all, place, run};
use crate::window::*;
use editor_api::egui::accesskit::Role;
use editor_api::egui::{Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
use engine_api::ecs::{ChildOf, Entity, Inactive};
use glam::{Quat, Vec3};
use light_types::PointLight;
use scene_types::{GlobalTransform, Hidden, Layer, Name, Transform};
use serde_json::json;
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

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

/// Clicks on a button with keys held.
///
/// # Arguments
///
/// * `window` - The window.
/// * `keys` - The keys.
/// * `label` - What the button says.
fn click_with(window: &mut Window, keys: Modifiers, label: &str) {
    let row = window.get_by_role_and_label(Role::Button, label);
    row.click_modifiers(keys);
    window.run_steps(3);
}

/// The selected objects.
///
/// # Arguments
///
/// * `window` - The window.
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

/// The intensity is the same, so it moves for both. The ranges differ: a number that is
/// written there replaces both.
#[test]
fn a_change_goes_to_every_selected_object_and_leaves_the_rest() {
    let (mut window, lamps) = open_with_lamps();
    click(&mut window, "A");
    click_with(&mut window, Modifiers::COMMAND, "B");
    drag_number(&mut window, "120");
    let read = |window: &Window| lamps.map(|lamp| light_of(window, lamp));
    let [first, second] = read(&window);
    assert!(first.intensity > 120.0);
    assert_eq!(first.intensity, second.intensity);
    assert_eq!([first.range, second.range], [11.0, 12.0]);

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
fn an_infinite_angle_is_refused() {
    let (mut window, [lamp, _]) = open_with_lamps();
    click(&mut window, "A");
    let before = *window.state().world().get::<Transform>(lamp).unwrap();
    for text in ["inf", "1/0", "0/0"] {
        write_number(&mut window, "Rotation X", text);
        no_message(&window);
        let after = *window.state().world().get::<Transform>(lamp).unwrap();
        assert_eq!(after, before, "{text}");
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

/// Selects the objects A and B.
///
/// # Arguments
///
/// * `window` - The window.
fn select_both(window: &mut Window) {
    click(window, "A");
    click_with(window, Modifiers::COMMAND, "B");
}

/// Where an object is in the world.
///
/// # Arguments
///
/// * `window` - The window.
/// * `entity` - The object.
fn position(window: &Window, entity: Entity) -> Vec3 {
    let world = window.state().world();
    world.get::<GlobalTransform>(entity).unwrap().position()
}

#[test]
fn copies_are_selected_and_removed_by_undo() {
    let (mut window, lamps) = open_with_lamps();
    let count = window.state().world().entity_count();
    select_both(&mut window);
    press(&mut window, Modifiers::COMMAND, Key::D);
    let copies = selected(&mut window);
    assert_eq!(copies.len(), 2);
    assert!(copies.iter().all(|copy| !lamps.contains(copy)));
    assert_eq!(position(&window, copies[1]), position(&window, lamps[1]));
    undo(&mut window);
    assert_eq!(window.state().world().entity_count(), count);
    no_message(&window);
}

#[test]
fn a_group_is_in_the_middle_and_moves_nothing() {
    let (mut window, lamps) = open_with_lamps();
    let before = lamps.map(|lamp| position(&window, lamp));
    select_both(&mut window);
    press(&mut window, Modifiers::COMMAND, Key::G);
    let group = find(window.state().world(), "Groupe");
    assert_eq!(selected(&mut window), [group]);
    assert_eq!(position(&window, group), before[0].midpoint(before[1]));
    for (lamp, before) in lamps.into_iter().zip(before) {
        let parent = window.state().world().get::<ChildOf>(lamp).unwrap().0;
        assert_eq!(parent, group);
        assert!(position(&window, lamp).distance(before) < 1e-4);
    }
    undo(&mut window);
    assert_eq!(selected(&mut window), lamps);
    assert!(!window.state().world().has::<ChildOf>(lamps[0]));
    no_message(&window);
}

#[test]
fn objects_are_aligned_with_the_last_one() {
    let (mut window, lamps) = open_with_lamps();
    select_both(&mut window);
    right_click(&mut window, "B");
    click(&mut window, "Aligner en Y");
    let [a, b] = lamps.map(|lamp| position(&window, lamp));
    assert_eq!(
        (a, b),
        (Vec3::new(3.0, 12.0, 7.0), Vec3::new(3.0, 12.0, 7.0))
    );
    no_message(&window);
}

/// If something is still visible, the rest is hidden too.
#[test]
fn objects_are_hidden_and_shown_together() {
    let (mut window, lamps) = open_with_lamps();
    let hidden = |window: &Window| lamps.map(|it| window.state().world().has::<Hidden>(it));
    select_both(&mut window);
    click(&mut window, "Masquer B");
    assert_eq!(hidden(&window), [true, true]);
    assert_eq!(selected(&mut window), lamps);
    click(&mut window, "A");
    click(&mut window, "Afficher A");
    assert_eq!(hidden(&window), [false, true]);
    select_both(&mut window);
    press(&mut window, Modifiers::NONE, Key::H);
    assert_eq!(hidden(&window), [true, true]);
    press(&mut window, Modifiers::NONE, Key::H);
    assert_eq!(hidden(&window), [false, false]);
    no_message(&window);
}

/// One of them is on and the other is not: both are then on.
#[test]
fn objects_are_turned_off_from_their_properties() {
    let (mut window, [a, b]) = open_with_lamps();
    let world = window.state_mut().world_mut();
    world.insert(b, Inactive).unwrap();
    select_both(&mut window);
    let active = |window: &Window| [a, b].map(|it| window.state().world().is_active(it));
    click_box(&mut window, "Activer l'objet");
    assert_eq!(active(&window), [true, true]);
    click_box(&mut window, "Désactiver l'objet");
    assert_eq!(active(&window), [false, false]);
    undo(&mut window);
    assert_eq!(active(&window), [true, true]);
    no_message(&window);
}

#[test]
fn values_go_from_an_object_to_another() {
    let (mut window, lamps) = open_with_lamps();
    click(&mut window, "A");
    click(&mut window, "Options : Lumière ponctuelle");
    click(&mut window, "Copier les valeurs");
    click(&mut window, "B");
    click(&mut window, "Options : Placement");
    let paste = window.get_by_role_and_label(Role::Button, "Coller les valeurs");
    assert!(paste.accesskit_node().is_disabled());
    press(&mut window, Modifiers::NONE, Key::Escape);
    click(&mut window, "Options : Lumière ponctuelle");
    click(&mut window, "Coller les valeurs");
    let world = window.state().world();
    let ranges = lamps.map(|lamp| world.get::<PointLight>(lamp).unwrap().range);
    assert_eq!(ranges, [11.0, 11.0]);
    let undone = |window: &mut Window, label: &str| {
        let button = window.get_by_role_and_label(Role::Button, "Annuler");
        let place = button.rect().center();
        window.hover_at(place);
        window.run_steps(90);
        assert!(window.query_by_label_contains(label).is_some(), "{label}");
    };
    undone(&mut window, "Coller Lumière ponctuelle");
    click(&mut window, "Options : Lumière ponctuelle");
    click(&mut window, "Valeurs d'origine");
    undone(&mut window, "Rétablir Lumière ponctuelle");
    no_message(&window);
}

/// Adds an object to the scene.
///
/// # Arguments
///
/// * `session` - The editor.
/// * `parent` - The object to put it below. `None` for the root of the scene.
/// * `transform` - Where it is, from its parent.
fn add(session: &mut Session, parent: Option<Entity>, transform: Transform) -> Entity {
    let world = session.window.state_mut().world_mut();
    let object = world.spawn(transform).unwrap();
    if let Some(parent) = parent {
        world.insert(object, ChildOf(parent)).unwrap();
    }
    session.window.run_steps(2);
    object
}

/// The parent is turned and stretched, so a group without its axes would be skewed.
#[test]
fn a_group_below_a_stretched_parent_moves_nothing() {
    let mut session = Session::new();
    let stretched = Transform {
        rotation: Quat::from_rotation_y(FRAC_PI_4),
        scale: Vec3::new(2.0, 1.0, 1.0),
        ..Transform::at(Vec3::new(3.0, 1.0, 0.0))
    };
    let parent = add(&mut session, None, stretched);
    let children = [1.0, -1.0].map(|x| add(&mut session, Some(parent), Transform::at(Vec3::X * x)));
    let before = children.map(|child| place(&session, child));
    let objects = json!({ "objects": all(children) });
    run(&mut session, &[("scene.group", objects)]);
    for (child, before) in children.into_iter().zip(before) {
        let world = session.window.state().world();
        assert_ne!(world.get::<ChildOf>(child).unwrap().0, parent);
        let after = place(&session, child);
        assert!(after.abs_diff_eq(before, 1e-4), "{after} is not {before}");
    }
}

/// What does not move does not carry the others either.
#[test]
fn objects_are_aligned_with_one_of_their_parents_or_its_other_children() {
    let mut session = Session::new();
    let parent = add(&mut session, None, Transform::default());
    let [one, other] =
        [3.0, 5.0].map(|x| add(&mut session, Some(parent), Transform::at(Vec3::X * x)));
    for (objects, expected) in [(vec![one, parent], 0.0), (vec![parent, one, other], 5.0)] {
        let objects: Vec<_> = objects.iter().map(|it| format!("{it:?}")).collect();
        let align = json!({ "objects": objects, "axis": "X" });
        run(&mut session, &[("scene.align", align)]);
        assert_eq!(place(&session, one).translation.x, expected);
        assert_eq!(place(&session, parent).translation.x, 0.0);
    }
}

#[test]
fn objects_leave_their_layer_even_if_one_has_none() {
    let mut session = Session::new();
    let [one, other] = [0.0, 1.0].map(|x| add(&mut session, None, Transform::at(Vec3::X * x)));
    let world = session.window.state_mut().world_mut();
    world.insert(one, Layer("Walls".to_owned())).unwrap();
    session.window.run_steps(2);
    for objects in [vec![one, other, one], vec![other]] {
        let objects: Vec<_> = objects.iter().map(|it| format!("{it:?}")).collect();
        run(
            &mut session,
            &[("scene.set_layer", json!({ "objects": objects }))],
        );
        let world = session.window.state().world();
        assert!(!world.has::<Layer>(one) && !world.has::<Layer>(other));
    }
}
