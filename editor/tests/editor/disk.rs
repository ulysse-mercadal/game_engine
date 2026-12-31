//! Files that another program changes while the editor is open.

use crate::materials::{material_of, select_crate};
use crate::scenes::Copy;
use crate::window::*;
use editor_api::egui::{Key, Modifiers};
use engine_api::Assets;
use std::path::Path;

/// Goes to another window, does something there, then comes back.
///
/// # Arguments
///
/// * `window` - The editor.
/// * `change` - What is done elsewhere.
fn leave(window: &mut Window, change: impl FnOnce(&mut Window)) {
    window.input_mut().focused = false;
    show_models(window);
    change(window);
    window.input_mut().focused = true;
    show_models(window);
}

/// Replaces some text in a file.
///
/// # Arguments
///
/// * `path` - The file.
/// * `old` - The text, which must be there.
/// * `new` - What to put instead.
fn replace(path: &Path, old: &str, new: &str) {
    let text = std::fs::read_to_string(path).unwrap();
    assert!(text.contains(old), "{text}");
    std::fs::write(path, text.replace(old, new)).unwrap();
}

/// How many times files changed.
///
/// # Arguments
///
/// * `window` - The editor.
fn revision(window: &Window) -> u64 {
    let assets = window.state().world().resource::<Assets>().unwrap();
    assets.files_revision()
}

#[test]
fn a_material_changed_by_another_program_is_read_again() {
    let copy = Copy::new();
    let mut window = copy.open();
    let object = select_crate(&mut window);
    click(&mut window, "Rendre modifiable");
    write_number(&mut window, "Rugosité", "0.25");
    press(&mut window, Modifiers::COMMAND, Key::S);
    let (path, _) = material_of(&window, object);
    let path = copy.0.path().join(path);

    leave(&mut window, |_| replace(&path, "0.25", "0.625"));
    assert_eq!(material_of(&window, object).1.roughness, 0.625);

    let old = revision(&window);
    leave(&mut window, |_| {});
    assert_eq!(revision(&window), old, "nothing changed");
}

#[test]
fn the_open_scene_changed_by_another_program_is_read_again() {
    let copy = Copy::new();
    let mut window = copy.open();
    let scene = copy.0.path().join("scenes/start.scene");
    leave(&mut window, |_| replace(&scene, "\"Lamp\"", "\"Moon\""));
    find(window.state().world(), "Moon");

    click(&mut window, "Moon");
    write(&mut window, "Nom", "Sun 2");
    press(&mut window, Modifiers::NONE, Key::Enter);
    leave(&mut window, |_| replace(&scene, "\"Moon\"", "\"Star\""));
    find(window.state().world(), "Sun 2");
    click(&mut window, "Ne pas enregistrer");
    find(window.state().world(), "Star");
    no_message(&window);
}

/// An AI can save the scene while the user is elsewhere. It must not be opened again, or the user
/// could not undo anymore.
#[test]
fn a_scene_saved_here_is_not_read_again() {
    let copy = Copy::new();
    let mut window = copy.open();
    click(&mut window, "Lamp");
    write(&mut window, "Nom", "Moon");
    press(&mut window, Modifiers::NONE, Key::Enter);
    leave(&mut window, |window| {
        press(window, Modifiers::COMMAND, Key::S);
    });
    assert!(copy.read("start.scene").contains("Moon"));
    undo(&mut window);
    find(window.state().world(), "Lamp");
}

/// The one of the editor is then the only one left.
#[test]
fn the_open_scene_removed_by_another_program_can_be_saved() {
    let copy = Copy::new();
    let scene = copy.0.path().join("scenes/start.scene");
    let mut window = copy.open();
    leave(&mut window, |_| std::fs::remove_file(&scene).unwrap());
    find(window.state().world(), "Lamp");
    let messages: Vec<_> = window.state().messages().iter().collect();
    assert_eq!(messages.len(), 1);
    press(&mut window, Modifiers::COMMAND, Key::S);
    assert!(scene.exists(), "it is not saved");
    assert!(copy.read("start.scene").contains("Lamp"));

    click(&mut window, "Lancer");
    leave(&mut window, |_| std::fs::remove_file(&scene).unwrap());
    click(&mut window, "Arrêter");
    press(&mut window, Modifiers::COMMAND, Key::S);
    assert!(scene.exists(), "it is not saved after a game");
}
