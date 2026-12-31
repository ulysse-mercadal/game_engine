//! The panel with the files of the project.

use crate::scenes::Copy;
use crate::window::*;
use editor_api::egui::accesskit::Role;
use editor_api::egui::{DroppedFile, Key, Modifiers, Pos2, pos2, vec2};
use egui_kittest::kittest::Queryable;
use engine_api::ecs::ChildOf;
use import_types::Model;
use scene_types::Transform;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const SEARCH: &str = "Rechercher un asset";
/// In the view, over the ground and beside the crates.
const GROUND: Pos2 = pos2(480.0, 560.0);

/// Runs the window until a button is shown, such as the tile of a file. Another thread
/// reads the disk.
///
/// # Arguments
///
/// * `window` - The window.
/// * `name` - What the button says.
fn wait_for(window: &mut Window, name: &str) {
    let start = Instant::now();
    while !is_shown(window, name) {
        assert!(start.elapsed() < Duration::from_secs(20), "no `{name}`");
        std::thread::sleep(Duration::from_millis(5));
        window.run_steps(1);
    }
}

/// Opens the folder of the models.
///
/// # Arguments
///
/// * `window` - The window.
pub fn open_models(window: &mut Window) {
    wait_for(window, "models");
    click(window, "models");
}

/// Drags a file somewhere in the window.
///
/// # Arguments
///
/// * `window` - The window.
/// * `name` - What the tile of the file says.
/// * `end` - Where to drop it.
fn drag_to(window: &mut Window, name: &str, end: Pos2) {
    let tile = window.get_by_role_and_label(Role::Button, name);
    let start = tile.rect().center();
    window.hover_at(start);
    window.drag_at(start);
    window.run_steps(1);
    window.hover_at(start.lerp(end, 0.5));
    window.run_steps(1);
    window.hover_at(end);
    window.run_steps(2);
    window.drop_at(end);
    window.run_steps(4);
}

/// The path of the model that the selected object shows.
///
/// # Arguments
///
/// * `window` - The window.
fn selected_model(window: &mut Window) -> String {
    let main = window.state_mut().selection().main();
    let main = main.expect("the new object is selected");
    let world = window.state().world();
    world
        .get::<Model>(main)
        .expect("it is a model")
        .path
        .clone()
}

/// A search starts from the current folder.
#[test]
fn files_are_found_by_folder_by_name_and_by_kind() {
    let mut window = open();
    open_models(&mut window);
    assert!(is_shown(&window, "crates.gltf"));
    assert!(!is_shown(&window, "tonemap.wgsl"));

    write(&mut window, SEARCH, "TONE");
    assert!(!is_shown(&window, "tonemap.wgsl"));
    click(&mut window, "assets");
    assert!(is_shown(&window, "tonemap.wgsl"));
    write(&mut window, SEARCH, ".");
    assert!(is_shown(&window, "crates.gltf"));
    window
        .get_by_role_and_label(Role::ComboBox, "Type d'asset")
        .click();
    window.run_steps(3);
    click(&mut window, "Scènes");
    assert!(is_shown(&window, "start.scene"));
    assert!(!is_shown(&window, "crates.gltf"));
    no_message(&window);
}

#[test]
fn a_model_is_dropped_on_the_ground() {
    let mut window = open();
    open_models(&mut window);
    let count = window.state().world().entity_count();
    drag_to(&mut window, "crates.gltf", GROUND);
    assert_eq!(selected_model(&mut window), "models/crates.gltf");
    let main = window.state_mut().selection().main().unwrap();
    let world = window.state().world();
    let place = world.get::<Transform>(main).unwrap().translation;
    assert!(place.y.abs() < 1e-3, "{place}");
    assert!(place.length() > 0.5, "{place}");
    assert_eq!(world.sources::<ChildOf>(main).len(), 1);
    undo(&mut window);
    assert_eq!(window.state().world().entity_count(), count);
    no_message(&window);
}

#[test]
fn a_model_is_dropped_below_an_object() {
    let mut window = open();
    open_models(&mut window);
    let row = window.get_by_role_and_label(Role::Button, "Lamp");
    let row = row.rect().center();
    drag_to(&mut window, "crates.gltf", row);
    assert_eq!(selected_model(&mut window), "models/crates.gltf");
    let main = window.state_mut().selection().main().unwrap();
    let world = window.state().world();
    let parent = world.get::<ChildOf>(main).map(|link| link.0);
    assert_eq!(parent, Some(find(world, "Lamp")));
    no_message(&window);
}

/// A shader is not a model, so it changes nothing there.
#[test]
fn a_field_takes_files_of_its_kind() {
    let mut window = open();
    open_models(&mut window);
    click(&mut window, "Crates");
    let crates = find(window.state().world(), "Crates");
    let path = |window: &Window| {
        let world = window.state().world();
        world.get::<Model>(crates).unwrap().path.clone()
    };
    let field = |window: &Window| {
        let field = window.get_by_role_and_label(Role::ComboBox, "Fichier");
        (field.rect().center(), field.value().unwrap())
    };
    window.hover_at(field(&window).0);
    window.run_steps(2);
    click(&mut window, "Retirer : Fichier");
    assert_eq!(path(&window), "");
    assert_eq!(field(&window).1, "Aucun");
    let place = field(&window).0;
    drag_to(&mut window, "crates.gltf", place);
    assert_eq!(path(&window), "models/crates.gltf");

    click(&mut window, "shaders");
    let place = field(&window).0;
    drag_to(&mut window, "tonemap.wgsl", place);
    assert_eq!(path(&window), "models/crates.gltf");
    no_message(&window);
}

#[test]
fn a_file_that_is_gone_is_shown() {
    let mut window = open();
    wait_for(&mut window, "models");
    let crates = find(window.state().world(), "Crates");
    let model = Model {
        path: "models/gone.gltf".to_owned(),
    };
    window
        .state_mut()
        .world_mut()
        .insert(crates, model)
        .unwrap();
    click(&mut window, "Crates");
    let field = window.get_by_role_and_label(Role::ComboBox, "Fichier");
    assert_eq!(field.value().as_deref(), Some("Fichier introuvable"));
}

/// The scene has changes, so the editor first asks whether to save them.
#[test]
fn a_scene_is_opened_from_its_file() {
    let copy = Copy::new();
    let scenes = copy.0.path().join("scenes");
    std::fs::copy(scenes.join("start.scene"), scenes.join("cave.scene")).unwrap();
    let mut window = copy.open();
    wait_for(&mut window, "scenes");
    click(&mut window, "scenes");
    click(&mut window, "Nouvel objet");
    double_click(&mut window, "cave.scene");
    click(&mut window, "Ne pas enregistrer");
    assert!(is_shown(&window, "cave"));
    let world = window.state().world();
    find(world, "Lamp");
    no_message(&window);
}

/// A file with the same name is only replaced if the user agrees. Escape refuses, since the
/// toolbar also has a button called "Annuler".
#[test]
fn files_are_brought_from_elsewhere() {
    let copy = Copy::new();
    let elsewhere = tempfile::tempdir().unwrap();
    let file = |name: &str, content: &str| {
        let path = elsewhere.path().join(name);
        std::fs::write(&path, content).unwrap();
        path
    };
    let content =
        r#"{ "asset": { "version": "2.0" }, "buffers": [{ "byteLength": 1, "uri": "a.bin" }] }"#;
    let model = file("tree.gltf", content);
    file("a.bin", "0");
    let mut window = copy.open();
    open_models(&mut window);
    let bring = |window: &mut Window, path: &Path| {
        click(window, "Importer");
        let question = window.state_mut().files().take_question();
        let question = question.expect("the window of the system opens");
        assert!(question.extensions.contains(&"gltf".to_owned()));
        let files = vec![path.to_owned()];
        window.state_mut().files().answer(question.id, files);
        window.run_steps(2);
    };
    bring(&mut window, &model);
    wait_for(&mut window, "tree.gltf");
    let models = copy.0.path().join("models");
    assert_eq!(std::fs::read(models.join("a.bin")).unwrap(), b"0");

    let other = file("tonemap.wgsl", "// mine");
    click(&mut window, "shaders");
    bring(&mut window, &other);
    let shader = copy.0.path().join("shaders/tonemap.wgsl");
    let before = std::fs::read_to_string(&shader).unwrap();
    wait_for(&mut window, "Remplacer");
    press(&mut window, Modifiers::NONE, Key::Escape);
    assert_eq!(std::fs::read_to_string(&shader).unwrap(), before);
    bring(&mut window, &other);
    wait_for(&mut window, "Remplacer");
    click(&mut window, "Remplacer");
    let start = Instant::now();
    while std::fs::read_to_string(&shader).unwrap() == before {
        assert!(start.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[derive(Debug)]
struct Dropped(PathBuf);

impl DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|error| error.to_string())
    }
}

#[test]
fn files_can_be_dropped_while_another_panel_is_shown() {
    let copy = Copy::new();
    let elsewhere = tempfile::tempdir().unwrap();
    let file = elsewhere.path().join("new.wgsl");
    std::fs::write(&file, "// new").unwrap();
    let mut window = copy.open();
    open_tab(&mut window, "Messages");
    let dropped = std::sync::Arc::new(Dropped(file));
    window.input_mut().dropped_files.push(dropped);
    window.run_steps(2);
    wait_for(&mut window, "new.wgsl");
}

/// The file is long to copy, so that the other panel is shown before the end.
#[test]
fn an_import_ends_while_another_panel_is_shown() {
    const LENGTH: u64 = 1 << 26;
    let copy = Copy::new();
    std::fs::write(copy.0.path().join("large.dat"), "old").unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let path = elsewhere.path().join("large.dat");
    let file = std::fs::File::create(&path).unwrap();
    file.set_len(LENGTH).unwrap();
    let mut window = copy.open();
    wait_for(&mut window, "large.dat");
    window.state_mut().files().drop_files([path]);
    window.run_steps(1);
    wait_for(&mut window, "Remplacer");
    let replace = window.get_by_role_and_label(Role::Button, "Remplacer");
    replace.click();
    window.run_steps(1);
    open_tab(&mut window, "Messages");
    let start = Instant::now();
    let is_told = |window: &Window| {
        let mut messages = window.state().messages().iter();
        messages.any(|message| message.text == "Un fichier importé")
    };
    while !is_told(&window) {
        assert!(start.elapsed() < Duration::from_secs(60), "no message");
        std::thread::sleep(Duration::from_millis(5));
        window.run_steps(1);
    }
    let copied = copy.0.path().join("large.dat").metadata().unwrap();
    assert_eq!(copied.len(), LENGTH);
}

/// The list of the folders replaces their tree when there is little room.
#[test]
fn a_folder_can_have_the_name_of_the_one_of_the_assets() {
    let copy = Copy::new();
    let inside = copy.0.path().join("assets");
    std::fs::create_dir(&inside).unwrap();
    std::fs::write(inside.join("inner.wgsl"), "").unwrap();
    std::fs::write(copy.0.path().join("outer.wgsl"), "").unwrap();
    let mut window = copy.open();
    window.set_size(vec2(900.0, 900.0));
    window.run_steps(3);
    wait_for(&mut window, "outer.wgsl");
    choose_in(&mut window, "Dossier", "assets");
    assert!(is_shown(&window, "inner.wgsl"));
    choose_in(&mut window, "Dossier", "assets/");
    assert!(is_shown(&window, "outer.wgsl"));
}

#[test]
fn a_scene_that_is_replaced_is_opened_again() {
    let copy = Copy::new();
    let mut window = copy.open();
    let elsewhere = tempfile::tempdir().unwrap();
    let file = elsewhere.path().join("start.scene");
    std::fs::write(&file, copy.read("start.scene").replace("Lamp", "Torch")).unwrap();
    wait_for(&mut window, "scenes");
    click(&mut window, "scenes");
    window.state_mut().files().drop_files([file]);
    window.run_steps(1);
    wait_for(&mut window, "Remplacer");
    click(&mut window, "Remplacer");
    wait_for(&mut window, "Torch");
}
