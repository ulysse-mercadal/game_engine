//! Skeletons made in the view, and meshes attached to them.

use crate::window::*;
use edit_mesh_types::EditableMesh;
use editor_api::egui::{Key, Modifiers, Pos2, pos2, vec2};
use engine_api::ecs::{ChildOf, Entity};
use scene_types::{GlobalTransform, Hidden};
use skeleton_types::{Binding, Bone, Skin};

/// Where the bottom crate is in the view.
pub const CRATE: Pos2 = pos2(695.0, 420.0);

/// The last selected object.
///
/// # Arguments
///
/// * `window` - The window of the editor.
fn selected(window: &mut Window) -> Entity {
    let main = window.state_mut().selection().main();
    main.expect("something is selected")
}

/// How many bones the scene has.
///
/// # Arguments
///
/// * `window` - The window of the editor.
fn bones(window: &Window) -> usize {
    window.state().world().query::<&Bone>().iter().count()
}

/// Adds a bone with the keyboard and the mouse, after the selected one.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `place` - Where to click.
pub fn add_bone(window: &mut Window, place: Pos2) -> Entity {
    window.hover_at(place);
    window.run_steps(1);
    press(window, Modifiers::SHIFT, Key::B);
    window.hover_at(place);
    window.run_steps(1);
    click_at(window, place);
    window.run_steps(2);
    selected(window)
}

/// Selects the crate and takes the tool. Returns the crate.
pub fn open_with_tool() -> (Window, Entity) {
    let mut window = open();
    click_at(&mut window, CRATE);
    let object = selected(&mut window);
    press(&mut window, Modifiers::NONE, Key::B);
    (window, object)
}

#[test]
fn bones_are_added_one_after_the_other() {
    let (mut window, _) = open_with_tool();
    let first = add_bone(&mut window, CRATE);
    let second = add_bone(&mut window, CRATE + vec2(0.0, -80.0));
    let world = window.state().world();
    assert_eq!(world.get::<ChildOf>(second).unwrap().0, first);
    let names = [first, second].map(|bone| world.get::<Bone>(bone).unwrap().name.clone());
    assert_eq!(names, ["Os", "Os 2"]);
    let height = |bone| world.get::<GlobalTransform>(bone).unwrap().position().y;
    assert!(height(second) > height(first) + 0.1);
    assert_eq!(bones(&window), 2);
    undo(&mut window);
    assert_eq!(bones(&window), 1);
    redo(&mut window);
    assert_eq!(bones(&window), 2);

    press(&mut window, Modifiers::SHIFT, Key::B);
    press(&mut window, Modifiers::NONE, Key::Escape);
    click_at(&mut window, CRATE + vec2(0.0, -120.0));
    assert_eq!(bones(&window), 2);
    no_message(&window);
}

#[test]
fn a_mesh_is_attached_to_the_selected_bone() {
    let (mut window, object) = open_with_tool();
    let first = add_bone(&mut window, CRATE);
    add_bone(&mut window, CRATE + vec2(0.0, -40.0));
    window.state_mut().selection().select_all([object, first]);
    window.run_steps(2);
    press(&mut window, Modifiers::COMMAND, Key::P);
    window.run_steps(3);
    no_message(&window);
    let world = window.state().world();
    assert_eq!(world.get::<Binding>(object).unwrap().bones.len(), 2);
    assert!(world.has::<Skin>(object) && world.has::<EditableMesh>(object));
    undo(&mut window);
    let world = window.state().world();
    assert!(!world.has::<Skin>(object) && !world.has::<EditableMesh>(object));
}

#[test]
fn a_hidden_bone_cannot_be_clicked() {
    let (mut window, _) = open_with_tool();
    let place = CRATE + vec2(0.0, -120.0);
    let bone = add_bone(&mut window, place);
    press(&mut window, Modifiers::NONE, Key::Q);
    click_at(&mut window, place);
    window.run_steps(2);
    assert_eq!(selected(&mut window), bone);
    let world = window.state_mut().world_mut();
    world.insert(bone, Hidden).unwrap();
    window.run_steps(2);
    click_at(&mut window, place);
    window.run_steps(2);
    assert_ne!(window.state_mut().selection().main(), Some(bone));
}
