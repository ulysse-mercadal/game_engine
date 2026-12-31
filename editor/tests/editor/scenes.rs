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
    /// Copies the project of the engine in a folder that goes away with this.
    pub fn new() -> Self {
        let folder = tempfile::tempdir().expect("the disk has room");
        copy(&project().folder, folder.path());
        Self(folder)
    }

    /// The window of the project.
    pub fn open(&self) -> Window {
        window(editor(&self.project()))
    }

    /// The project.
    pub fn project(&self) -> Project {
        Project::open(self.0.path()).expect("the copy is valid")
    }

    /// The text of a scene.
    ///
    /// # Arguments
    ///
    /// * `scene` - The name of its file.
    pub fn read(&self, scene: &str) -> String {
        let path = self.0.path().join("scenes").join(scene);
        std::fs::read_to_string(path).expect("the scene was saved")
    }
}

/// Copies a folder with everything inside.
///
/// # Arguments
///
/// * `from` - The folder.
/// * `to` - Where to put it.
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

/// Calls the lamp Moon.
///
/// # Arguments
///
/// * `window` - The window.
fn rename_lamp(window: &mut Window) {
    click(window, "Lamp");
    write(window, "Nom", "Moon");
    press(window, Modifiers::NONE, Key::Enter);
}

/// The name of every object.
///
/// # Arguments
///
/// * `window` - The window.
fn names(window: &Window) -> Vec<String> {
    let names = window.state().world().query::<&Name>();
    names.iter().map(|name| name.0.clone()).collect()
}

/// Models are not filled twice, and a change that is taken back does not change the
/// file.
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
    let crates = find(again.state().world(), "Crates");
    assert_eq!(again.state().world().sources::<ChildOf>(crates).len(), 1);

    rename_lamp_back(&mut again);
    press(&mut again, Modifiers::COMMAND, Key::S);
    assert_eq!(copy.read("start.scene"), saved);
    no_message(&again);
}

/// Changes a name twice, to end up with the same.
///
/// # Arguments
///
/// * `window` - The window.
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

/// A click on the button leaves the field, which then shows the last name that was accepted.
#[test]
fn a_refused_name_does_not_save_with_the_last_one() {
    let copy = Copy::new();
    let mut window = copy.open();
    rename_lamp(&mut window);
    let before = copy.read("start.scene");
    press(&mut window, Modifiers::COMMAND | Modifiers::SHIFT, Key::S);
    write(&mut window, "Nom de la scène", "a: b");
    click(&mut window, "Enregistrer");
    assert_eq!(copy.read("start.scene"), before);
    assert!(is_shown(&window, "Enregistrer"));
}

#[test]
fn a_name_that_is_written_warns_before_it_replaces_a_scene() {
    let copy = Copy::new();
    std::fs::write(copy.0.path().join("scenes/cave.scene"), "kept").unwrap();
    let mut window = copy.open();
    rename_lamp(&mut window);
    press(&mut window, Modifiers::COMMAND | Modifiers::SHIFT, Key::S);
    write(&mut window, "Nom de la scène", "cave");
    assert!(!is_shown(&window, "Enregistrer"));
    assert_eq!(copy.read("cave.scene"), "kept");
    click(&mut window, "Remplacer");
    assert!(copy.read("cave.scene").contains("Moon"));
    no_message(&window);
}

/// Without changes, nothing is asked.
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

/// What the last frame asked the system to do with the window.
///
/// # Arguments
///
/// * `window` - The window.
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

/// A folder has the name of the draft, so it cannot be written.
#[test]
fn a_scene_that_cannot_be_saved_can_be_saved_elsewhere() {
    let copy = Copy::new();
    let mut window = copy.open();
    rename_lamp(&mut window);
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

/// A link that leads out of the project is replaced instead: nothing is written there.
#[cfg(unix)]
#[test]
fn a_scene_that_is_a_link_is_saved_where_it_leads() {
    let copy = Copy::new();
    let outside = tempfile::tempdir().unwrap();
    let scene = copy.0.path().join("scenes/start.scene");
    let original = copy.read("start.scene");
    for (folder, is_kept) in [
        (copy.0.path().join("shared"), true),
        (outside.path().into(), false),
    ] {
        let target = folder.join("level.scene");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(&target, &original).unwrap();
        std::fs::remove_file(&scene).unwrap();
        std::os::unix::fs::symlink(&target, &scene).unwrap();
        let mut window = copy.open();
        rename_lamp(&mut window);
        press(&mut window, Modifiers::COMMAND, Key::S);
        assert!(copy.read("start.scene").contains("Moon"));
        assert_eq!(scene.is_symlink(), is_kept, "{}", target.display());
        let written = std::fs::read_to_string(&target).unwrap();
        assert_eq!(written.contains("Moon"), is_kept);
        no_message(&window);
    }
}
