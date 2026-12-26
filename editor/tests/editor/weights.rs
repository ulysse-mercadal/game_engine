//! The influence of bones, painted in the workspace "Weights".

use crate::bones::{CRATE, add_bone, open_with_tool};
use crate::painting::draw_in_a_frame;
use crate::window::*;
use edit_mesh_types::{EditMesh, EditableMesh, StoredMesh};
use editor_api::egui::accesskit::Role;
use editor_api::egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2, vec2};
use egui_kittest::kittest::Queryable;
use engine_api::Assets;
use engine_api::ecs::Entity;
use std::sync::Arc;

const WEIGHTS: &str = "Espace de travail Poids";
/// Around the crate once the view looks at it.
const CENTER: Pos2 = pos2(500.0, 430.0);

/// A crate attached to the bones "Os" and "Os 2", in the workspace. The second one is selected.
fn open_weights() -> (Window, Entity, [Entity; 2]) {
    let (mut window, object) = open_with_tool();
    let first = add_bone(&mut window, CRATE);
    let second = add_bone(&mut window, CRATE + vec2(0.0, -40.0));
    window.state_mut().selection().select_all([object, first]);
    window.run_steps(2);
    press(&mut window, Modifiers::COMMAND, Key::P);
    finish_tasks(&mut window);
    window.state_mut().selection().select(object);
    window.hover_at(CRATE);
    window.run_steps(2);
    press(&mut window, Modifiers::NONE, Key::F);
    open_tab(&mut window, WEIGHTS);
    window.state_mut().selection().select(second);
    window.run_steps(3);
    (window, object, [first, second])
}

/// The mesh of an object, as it is now.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `object` - What has the mesh.
pub fn mesh(window: &Window, object: Entity) -> Arc<EditMesh> {
    let world = window.state().world();
    let path = world.get::<EditableMesh>(object).unwrap().path.clone();
    let assets = world.resource::<Assets>().unwrap();
    assets.get::<StoredMesh>(&path).unwrap().0.clone()
}

/// The sum of the weights of all the vertices for a bone.
///
/// # Arguments
///
/// * `mesh` - What has the weights.
/// * `bone` - The name of the bone.
fn total(mesh: &EditMesh, bone: &str) -> f32 {
    let weights = mesh.weights();
    let Some(group) = weights.group(bone) else {
        return 0.0;
    };
    let vertices = 0..mesh.positions().len() as u32;
    vertices.map(|vertex| weights.value(vertex, group)).sum()
}

/// Paints a short line.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `from` - Where the button goes down.
fn paint(window: &mut Window, from: Pos2) {
    window.hover_at(from);
    window.run_steps(1);
    window.drag_at(from);
    window.run_steps(1);
    for step in 1..=3 {
        window.hover_at(from + vec2(step as f32 * 10.0, 0.0));
        window.run_steps(1);
    }
    window.drop_at(from + vec2(30.0, 0.0));
    window.run_steps(3);
}

/// Clicks while Ctrl is held.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `place` - Where to click.
fn click_with_control(window: &mut Window, place: Pos2) {
    window.hover_at(place);
    window.run_steps(1);
    for pressed in [true, false] {
        window.input_mut().events.push(Event::PointerButton {
            pos: place,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::COMMAND,
        });
        window.run_steps(1);
    }
    window.run_steps(2);
}

#[test]
fn a_stroke_gives_weight_to_the_selected_bone_and_is_undone_at_once() {
    let (mut window, object, _) = open_weights();
    write_number(&mut window, "Rayon", "300");
    let before = mesh(&window, object);
    paint(&mut window, CENTER);
    let after = mesh(&window, object);
    let totals = [&before, &after].map(|mesh| [total(mesh, "Os"), total(mesh, "Os 2")]);
    assert!(totals[1][1] > totals[0][1] + 0.2, "{totals:?}");
    assert!(total(&after, "Os") < total(&before, "Os") - 0.2);
    let sum = total(&after, "Os 2") + total(&after, "Os");
    assert!((sum - after.positions().len() as f32).abs() < 1e-3, "{sum}");
    undo(&mut window);
    assert_eq!(*mesh(&window, object), *before);
    redo(&mut window);
    assert_eq!(*mesh(&window, object), *after);
    no_message(&window);
}

#[test]
fn escape_takes_back_a_stroke() {
    let (mut window, object, _) = open_weights();
    write_number(&mut window, "Rayon", "300");
    let before = mesh(&window, object);
    window.hover_at(CENTER);
    window.run_steps(1);
    window.drag_at(CENTER);
    window.run_steps(2);
    assert_ne!(*mesh(&window, object), *before);
    press(&mut window, Modifiers::NONE, Key::Escape);
    window.drop_at(CENTER);
    window.run_steps(3);
    assert_eq!(*mesh(&window, object), *before);
    paint(&mut window, CENTER);
    assert_ne!(*mesh(&window, object), *before);
}

#[test]
fn the_panel_chooses_the_bone_and_the_brush() {
    let (mut window, object, [first, _]) = open_weights();
    write_number(&mut window, "Rayon", "300");
    window.get_by_role_and_label(Role::ComboBox, "Os").click();
    window.run_steps(3);
    let entries = window.get_all_by_role_and_label(Role::Button, "Os");
    entries.last().expect("it is in the list").click();
    window.run_steps(3);
    assert_eq!(window.state_mut().selection().main(), Some(first));
    let before = mesh(&window, object);
    click(&mut window, "Soustraire");
    paint(&mut window, CENTER);
    let after = mesh(&window, object);
    assert!(total(&after, "Os") < total(&before, "Os") - 0.2);
}

#[test]
fn a_click_beside_the_mesh_selects_and_paints_nothing() {
    let (mut window, object, _) = open_weights();
    write_number(&mut window, "Rayon", "5");
    let before = mesh(&window, object);
    click_at(&mut window, pos2(120.0, 700.0));
    assert!(Arc::ptr_eq(&mesh(&window, object), &before));
    assert_eq!(window.state_mut().selection().main(), None);
    no_message(&window);
}

#[test]
fn two_strokes_of_a_frame_are_undone_one_after_the_other() {
    let (mut window, object, _) = open_weights();
    write_number(&mut window, "Rayon", "300");
    write_number(&mut window, "Force", "0.5");
    let before = mesh(&window, object);
    draw_in_a_frame(&mut window, &[&[CENTER]]);
    let first = mesh(&window, object);
    assert_ne!(*first, *before);
    undo(&mut window);
    draw_in_a_frame(
        &mut window,
        &[&[CENTER], &[CENTER, CENTER + vec2(40.0, 0.0)]],
    );
    assert_ne!(*mesh(&window, object), *first);
    undo(&mut window);
    assert_eq!(*mesh(&window, object), *first);
    undo(&mut window);
    assert_eq!(*mesh(&window, object), *before);
}

#[test]
fn a_long_stroke_can_be_in_a_single_frame() {
    let (mut window, object, _) = open_weights();
    write_number(&mut window, "Rayon", "300");
    let before = mesh(&window, object);
    draw_in_a_frame(&mut window, &[&[CENTER, CENTER + vec2(60.0, 0.0)]]);
    assert_ne!(*mesh(&window, object), *before);
}

#[test]
fn a_click_with_control_paints_the_bone_that_is_there() {
    let (mut window, object, [first, second]) = open_weights();
    let before = mesh(&window, object);
    for (y, bone) in [(520.0, first), (400.0, second), (520.0, first)] {
        click_with_control(&mut window, pos2(565.0, y));
        assert_eq!(window.state_mut().selection().main(), Some(bone));
    }
    assert_eq!(*mesh(&window, object), *before);
}
