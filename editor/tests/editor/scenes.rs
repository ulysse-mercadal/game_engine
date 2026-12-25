//! Scenes in the files of a project.

use crate::window::*;
use editor::Project;
use editor_api::egui::accesskit::Role;
use editor_api::egui::{Key, Modifiers, ViewportCommand, ViewportEvent, ViewportId};
use egui_kittest::kittest::Queryable;
use engine_api::ecs::ChildOf;
use scene_types::Name;
use std::path::Path;
use tempfile::TempDir;

/// A copy of the project, that goes away with the test.
pub struct Copy(pub TempDir);

impl Copy {
    pub fn new() -> Self {
        let folder = tempfile::tempdir().expect("the disk has room");
        copy(&project().folder, folder.path());
        Self(folder)
    }

    pub fn open(&self) -> Window {
        window(editor(&self.project()))
    }

    pub fn project(&self) -> Project {
        Project::open(self.0.path()).expect("the copy is valid")
    }

    pub fn read(&self, scene: &str) -> String {
        let path = self.0.path().join("scenes").join(scene);
        std::fs::read_to_string(path).expect("the scene was saved")
    }
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        match entry.path().is_dir() {
            true => copy(&entry.path(), &to),
            false => _ = std::fs::copy(entry.path(), to).unwrap(),
        }
    }
}

fn rename_lamp(window: &mut Window) {
    click(window, "Lamp");
    write(window, "Nom", "Moon");
    press(window, Modifiers::NONE, Key::Enter);
}

fn names(window: &Window) -> Vec<String> {
    let names = window.state().world().query::<&Name>();
    names.iter().map(|name| name.0.clone()).collect()
}

fn is_shown(window: &Window, button: &str) -> bool {
    window
        .query_by_role_and_label(Role::Button, button)
        .is_some()
}

#[test]
fn a_saved_scene_is_the_same_once_opened_again() {
    let copy = Copy::new();
    let mut window = copy.open();
    rename_lamp(&mut window);
    press(&mut window, Modifiers::COMMAND, Key::S);
    let saved = copy.read("start.scene");

    let mut again = copy.open();
    let mut found = names(&again);
    let mut expected = names(&window);
    found.sort();
    expected.sort();
    assert_eq!(found, expected);
    assert!(found.contains(&"Moon".to_owned()));
    // Models are not filled twice.
    let crates = find(again.state().world(), "Crates");
    assert_eq!(again.state().world().sources::<ChildOf>(crates).len(), 1);

    // Nothing changed: a change that is taken back does not change the file either.
    rename_lamp_back(&mut again);
    press(&mut again, Modifiers::COMMAND, Key::S);
    assert_eq!(copy.read("start.scene"), saved);
    no_message(&again);
}

/// Changes a name twice, to end up with the same.
fn rename_lamp_back(window: &mut Window) {
    for name in ["Sun 2", "Moon"] {
        let old = if name == "Moon" { "Sun 2" } else { "Moon" };
        click(window, old);
        write(window, "Nom", name);
        press(window, Modifiers::NONE, Key::Enter);
    }
}

#[test]
fn a_new_scene_gets_a_name_when_it_is_saved() {
    let copy = Copy::new();
    let mut window = copy.open();
    press(&mut window, Modifiers::COMMAND, Key::N);
    assert_eq!(window.state().world().entity_count(), 0);
    click(&mut window, "Nouvel objet");
    press(&mut window, Modifiers::COMMAND, Key::S);
    write(&mut window, "Nom de la scène", "start");
    press(&mut window, Modifiers::NONE, Key::Enter);
    assert!(is_shown(&window, "Remplacer"));
    write(&mut window, "Nom de la scène", "cave");
    press(&mut window, Modifiers::NONE, Key::Enter);
    click(&mut window, "Enregistrer");
    assert!(copy.read("cave.scene").contains("Objet"));
    assert!(copy.read("start.scene").contains("Lamp"));

    press(&mut window, Modifiers::COMMAND, Key::O);
    click(&mut window, "scenes/start");
    find(window.state().world(), "Lamp");
    assert!(!names(&window).contains(&"Objet".to_owned()));
    no_message(&window);
}

#[test]
fn changes_are_not_lost_without_asking() {
    let copy = Copy::new();
    let mut window = copy.open();
    rename_lamp(&mut window);
    press(&mut window, Modifiers::COMMAND, Key::N);
    press(&mut window, Modifiers::NONE, Key::Escape);
    find(window.state().world(), "Moon");

    press(&mut window, Modifiers::COMMAND, Key::N);
    let dialog = "Ne pas enregistrer";
    assert!(is_shown(&window, dialog));
    click(&mut window, dialog);
    assert_eq!(window.state().world().entity_count(), 0);
    assert!(copy.read("start.scene").contains("Lamp"));

    // Without changes, nothing is asked.
    press(&mut window, Modifiers::COMMAND, Key::O);
    click(&mut window, "scenes/start");
    rename_lamp(&mut window);
    undo(&mut window);
    press(&mut window, Modifiers::COMMAND, Key::N);
    assert!(!is_shown(&window, dialog));
    assert_eq!(window.state().world().entity_count(), 0);
}

#[test]
fn the_window_stays_open_until_the_changes_are_saved() {
    let copy = Copy::new();
    let mut window = copy.open();
    rename_lamp(&mut window);
    let viewport = window.input_mut().viewports.entry(ViewportId::ROOT);
    viewport.or_default().events.push(ViewportEvent::Close);
    window.step();
    assert!(commands(&window).contains(&ViewportCommand::CancelClose));
    let viewport = window.input_mut().viewports.get_mut(&ViewportId::ROOT);
    viewport.expect("it was just used").events.clear();
    window.run_steps(2);
    window
        .get_by_role_and_label(Role::Button, "Enregistrer")
        .click();
    window.step();
    window.step();
    assert!(copy.read("start.scene").contains("Moon"));
}

fn commands(window: &Window) -> Vec<ViewportCommand> {
    let output = window.output().viewport_output.values();
    output.flat_map(|output| output.commands.clone()).collect()
}

#[test]
fn a_scene_that_cannot_be_read_leaves_the_open_one() {
    let copy = Copy::new();
    std::fs::write(copy.0.path().join("scenes/broken.scene"), "{").unwrap();
    let mut window = copy.open();
    press(&mut window, Modifiers::COMMAND, Key::O);
    click(&mut window, "scenes/broken");
    find(window.state().world(), "Lamp");
    assert_eq!(window.state().messages().iter().count(), 1);
}

#[test]
fn a_text_being_written_is_saved_too() {
    let copy = Copy::new();
    let mut window = copy.open();
    click(&mut window, "Lamp");
    write(&mut window, "Nom", "Moon");
    press(&mut window, Modifiers::COMMAND, Key::S);
    assert!(copy.read("start.scene").contains("Moon"));
    no_message(&window);
}

#[test]
fn a_scene_that_cannot_be_saved_can_be_saved_elsewhere() {
    let copy = Copy::new();
    let mut window = copy.open();
    rename_lamp(&mut window);
    // A folder has the name of the draft.
    let draft = format!("scenes/.start.scene.{}.tmp", std::process::id());
    let folder = copy.0.path().join(draft);
    std::fs::create_dir(&folder).unwrap();
    press(&mut window, Modifiers::COMMAND, Key::S);
    assert!(copy.read("start.scene").contains("Lamp"));
    write(&mut window, "Nom de la scène", "other");
    press(&mut window, Modifiers::NONE, Key::Enter);
    click(&mut window, "Enregistrer");
    assert!(copy.read("other.scene").contains("Moon"));
}
