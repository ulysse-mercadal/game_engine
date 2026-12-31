//! Files that another program changes while the editor is open.

use crate::assistant::Session;
use crate::materials::{material_of, select_crate};
use crate::scenes::Copy;
use crate::window::*;
use editor_api::egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use engine_api::Assets;
use serde_json::json;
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

/// Changes the open scene here, then in another program.
///
/// # Arguments
///
/// * `copy` - The copy of the project.
fn changed_twice(copy: &Copy) -> Window {
    let mut window = copy.open();
    let scene = copy.0.path().join("scenes/start.scene");
    click(&mut window, "Lamp");
    write(&mut window, "Nom", "Moon");
    press(&mut window, Modifiers::NONE, Key::Enter);
    leave(&mut window, |_| replace(&scene, "\"Lamp\"", "\"Star\""));
    window
}

#[test]
fn the_user_knows_that_another_program_changed_the_open_scene() {
    let copy = Copy::new();
    let mut window = changed_twice(&copy);
    let warning = "Son fichier a été remplacé entre-temps, par un autre programme ou un import. \
                   Enregistrez vos changements sous un autre nom pour garder les deux.";
    assert!(window.query_by_label(warning).is_some(), "nothing is said");
    assert!(!is_shown(&window, "Enregistrer"));
    click(&mut window, "Ne pas enregistrer");
    find(window.state().world(), "Star");
    no_message(&window);
}

/// Another name is proposed, then the other version is opened.
#[test]
fn saving_does_not_replace_what_another_program_wrote() {
    let copy = Copy::new();
    let mut window = changed_twice(&copy);
    let save = match is_shown(&window, "Enregistrer") {
        true => "Enregistrer",
        false => "Enregistrer sous…",
    };
    click(&mut window, save);
    assert!(copy.read("start.scene").contains("Star"), "it is lost");
    click(&mut window, "Enregistrer");
    assert!(copy.read("start 2.scene").contains("Moon"));
    assert!(copy.read("start.scene").contains("Star"));
    find(window.state().world(), "Star");
    no_message(&window);
}

#[test]
fn writing_the_name_of_a_scene_that_another_program_changed_warns() {
    let copy = Copy::new();
    let mut window = changed_twice(&copy);
    click(&mut window, "Enregistrer sous…");
    write(&mut window, "Nom de la scène", "start");
    assert!(copy.read("start.scene").contains("Star"));
    click(&mut window, "Remplacer");
    assert!(copy.read("start.scene").contains("Moon"));
    find(window.state().world(), "Moon");
    no_message(&window);
}

/// It has to say that the other version can be lost.
#[test]
fn an_ai_does_not_replace_what_another_program_wrote() {
    let copy = Copy::new();
    let window = changed_twice(&copy);
    let scene = copy.0.path().join("scenes/start.scene");
    let has = |name: &str| std::fs::read_to_string(&scene).unwrap().contains(name);
    let mut session = Session::of(copy, window);
    let why = session.refused("save_scene", json!({}));
    assert!(why.contains("another program"), "{why}");
    let open = json!({ "path": "scenes/start.scene", "unsaved": "save" });
    session.refused("open_scene", open);
    assert!(has("Star"), "it is lost");
    session.get("save_scene", json!({ "replace": true }));
    assert!(has("Moon"));
}
