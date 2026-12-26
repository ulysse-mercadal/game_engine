use crate::choose;
use crate::scenes::Copy;
use crate::window::*;
use bevy_reflect::Reflect;
use editor::{Editor, Project};
use editor_api::egui::accesskit::Role;
use editor_api::egui::{Key, KeyboardShortcut, Modifiers, Ui, Vec2};
use editor_api::ui_kit::{Icon, Language};
use editor_api::{
    Action, ActionContext, ActionEntry, ActionError, ActionLook, EditorPlugin, EditorRegistrar,
    Panel, PanelContext, Place, SavedFile, SavedFiles, SavesFiles, Workspace, WorldView,
};
use egui_kittest::kittest::Queryable;
use engine_api::ecs::{Component, Resource, World};
use engine_api::{Manifest, Spawn};
use scene_types::Name;
use std::sync::atomic::{AtomicBool, Ordering};

const SCENE: &str = "Scène";
const PAINT: &str = "Painting";

/// A workspace with a panel of its own, and the view of the scene.
struct Paint;

impl EditorPlugin for Paint {
    fn manifest(&self) -> Manifest {
        Manifest::new("test.paint", "1.0.0")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.workspace(
            Workspace::new("test.paint", "Painting", Icon::Texture)
                .order(10)
                .panel("scene.viewport", Place::Center)
                .wide_panel("test.brushes", Place::Left, 400.0)
                .with_own_tools(),
        );
        registrar.workspace_panel("test.brushes", Pens);
        registrar.provide::<SavedFiles>(Box::new(Painting));
        let mut look = ActionLook::new("Add");
        for (id, modifiers) in [("Paint", Modifiers::NONE), ("Fill", Modifiers::ALT)] {
            let entry = ActionEntry::new(
                id,
                Add {
                    name: id.to_owned(),
                },
            )
            .only_in("test.paint");
            let entry = entry.shortcut(KeyboardShortcut::new(modifiers, Key::Delete));
            look = look.entry(entry);
        }
        registrar.action(look);
    }
}

/// Adds an object with a name.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "test.add")]
struct Add {
    /// The name.
    name: String,
}

impl Action for Add {
    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let object = Spawn::default().with(&Name(self.name.clone()));
        ctx.commands.run(self.name, object);
        Ok(())
    }
}

/// What the file has, as far as the plugin knows.
#[derive(Resource)]
#[resource(id = "test.saved_count")]
struct SavedCount(Option<String>);

/// A file with the number of objects.
struct Painting;

impl SavesFiles for Painting {
    fn files(&self, world: WorldView) -> Result<Vec<SavedFile>, String> {
        let count = world.query::<&Name>().iter().count();
        Ok(vec![SavedFile {
            path: "paintings/count.txt".into(),
            content: count.to_string().into_bytes(),
        }])
    }

    fn saved(&self, world: &mut World, files: &[SavedFile]) {
        let count = String::from_utf8(files[0].content.clone()).unwrap();
        world.insert_resource(SavedCount(Some(count)));
    }

    fn forget_changes(&self, world: &mut World) {
        world.insert_resource(SavedCount(None));
    }
}

struct Pens;

impl Panel for Pens {
    fn title(&self) -> &str {
        "Pens"
    }

    fn icon(&self) -> Icon {
        Icon::Texture
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        if ui.button(ctx.workspace.id).clicked() {
            ctx.commands.open_workspace("scene");
        }
    }
}

fn open_with_paint() -> Window {
    open_project(&project())
}

/// The window of a project, with one more workspace.
///
/// # Arguments
///
/// * `project` - The project.
fn open_project(project: &Project) -> Window {
    let mut editor = editor(project);
    let installed = editor.install(Vec::new(), vec![Box::new(Paint)]);
    installed.expect("the plugin starts");
    window(editor)
}

/// Whether there is a tab.
///
/// # Arguments
///
/// * `window` - The window.
/// * `title` - What it says.
fn has_tab(window: &Window, title: &str) -> bool {
    window.query_by_role_and_label(Role::Tab, title).is_some()
}

/// A panel can go to another workspace.
#[test]
fn a_workspace_only_shows_the_panels_that_it_names() {
    let mut window = open_with_paint();
    assert!(has_tab(&window, "Hiérarchie") && !has_tab(&window, "Pens"));
    open_workspace(&mut window, PAINT);
    assert!(!has_tab(&window, "Hiérarchie") && has_tab(&window, "Pens"));
    let view = window.get_by_role_and_label(Role::Tab, "Scène");
    assert!(view.rect().left() > 400.0);
    click(&mut window, "test.paint");
    assert!(has_tab(&window, "Hiérarchie") && !has_tab(&window, "Pens"));
}

#[test]
fn each_workspace_keeps_its_own_arrangement() {
    let mut window = open_with_paint();
    open_workspace(&mut window, PAINT);
    choose(&mut window, "Panneaux", "Hiérarchie");
    choose(&mut window, "Panneaux", "Pens");
    assert!(has_tab(&window, "Hiérarchie") && !has_tab(&window, "Pens"));
    open_workspace(&mut window, SCENE);
    choose(&mut window, "Panneaux", "Hiérarchie");
    assert!(!has_tab(&window, "Hiérarchie"));
    open_workspace(&mut window, PAINT);
    assert!(has_tab(&window, "Hiérarchie") && !has_tab(&window, "Pens"));
    choose(&mut window, "Panneaux", "Rétablir la disposition");
    assert!(!has_tab(&window, "Hiérarchie") && has_tab(&window, "Pens"));
    open_workspace(&mut window, SCENE);
    assert!(!has_tab(&window, "Hiérarchie"));
    press(&mut window, Modifiers::COMMAND, Key::PageDown);
    assert!(has_tab(&window, "Hiérarchie"));
    press(&mut window, Modifiers::COMMAND, Key::PageUp);
    press(&mut window, Modifiers::COMMAND, Key::PageUp);
    assert!(!has_tab(&window, "Hiérarchie"));
}

#[test]
fn a_workspace_with_its_own_tools_turns_the_others_off() {
    let mut window = open_with_paint();
    click(&mut window, "Crates");
    let count = |window: &Window| window.state().world().entity_count();
    let before = count(&window);
    let has_magnet = |window: &Window| {
        let magnet = window.query_by_role_and_label(Role::CheckBox, "Aimant");
        magnet.is_some()
    };
    assert!(has_magnet(&window));
    open_workspace(&mut window, PAINT);
    assert!(!has_magnet(&window));
    press(&mut window, Modifiers::NONE, Key::Delete);
    find(window.state().world(), "Paint");
    press(&mut window, Modifiers::ALT, Key::Delete);
    find(window.state().world(), "Fill");
    assert_eq!(count(&window), before + 2);
    open_workspace(&mut window, SCENE);
    press(&mut window, Modifiers::ALT, Key::Delete);
    assert_eq!(count(&window), before + 2);
    press(&mut window, Modifiers::NONE, Key::Delete);
    assert!(count(&window) < before + 2);
}

#[test]
fn what_a_plugin_keeps_is_saved_with_the_scene() {
    let copy = Copy::new();
    let mut window = open_project(&copy.project());
    open_workspace(&mut window, PAINT);
    press(&mut window, Modifiers::NONE, Key::Delete);
    press(&mut window, Modifiers::COMMAND, Key::S);
    let count = window.state().world().query::<&Name>().iter().count();
    let file = copy.0.path().join("paintings/count.txt");
    assert_eq!(std::fs::read_to_string(file).unwrap(), count.to_string());
    let known = |window: &Window| {
        let known = window.state().world().resource::<SavedCount>().unwrap();
        known.0.clone()
    };
    assert_eq!(known(&window), Some(count.to_string()));
    press(&mut window, Modifiers::COMMAND, Key::N);
    assert_eq!(known(&window), None);
}

/// The file is written, but the plugin does not know it since it stops at that moment.
#[test]
fn what_a_stopped_plugin_keeps_is_still_saved() {
    struct Stopping;
    impl SavesFiles for Stopping {
        fn files(&self, world: WorldView) -> Result<Vec<SavedFile>, String> {
            Painting.files(world)
        }

        fn saved(&self, _: &mut World, _: &[SavedFile]) {
            panic!("it is broken");
        }
    }
    impl EditorPlugin for Stopping {
        fn manifest(&self) -> Manifest {
            Manifest::new("test.stopping", "1.0.0")
        }

        fn register(&self, registrar: &mut EditorRegistrar) {
            registrar.provide::<SavedFiles>(Box::new(Stopping));
        }
    }
    let copy = Copy::new();
    let mut editor = editor(&copy.project());
    let installed = editor.install(Vec::new(), vec![Box::new(Stopping)]);
    installed.expect("the plugin starts");
    let mut window = window(editor);
    let file = copy.0.path().join("paintings/count.txt");
    for _ in 0..2 {
        click(&mut window, "Nouvel objet");
        press(&mut window, Modifiers::COMMAND, Key::S);
        let count = window.state().world().query::<&Name>().iter().count();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), count.to_string());
    }
    assert_eq!(window.state().messages().iter().count(), 1);
}

/// It stops when it learns that its files are saved, and gives no file from then on.
#[test]
fn a_stopped_plugin_that_fails_does_not_prevent_from_saving() {
    #[derive(Default)]
    struct Failing(AtomicBool);
    impl SavesFiles for Failing {
        fn files(&self, _: WorldView) -> Result<Vec<SavedFile>, String> {
            match self.0.load(Ordering::Relaxed) {
                true => Err("nothing works".to_owned()),
                false => Ok(Vec::new()),
            }
        }

        fn saved(&self, _: &mut World, _: &[SavedFile]) {
            self.0.store(true, Ordering::Relaxed);
            panic!("it is broken");
        }
    }
    impl EditorPlugin for Failing {
        fn manifest(&self) -> Manifest {
            Manifest::new("test.failing", "1.0.0")
        }

        fn register(&self, registrar: &mut EditorRegistrar) {
            registrar.provide::<SavedFiles>(Box::new(Failing::default()));
        }
    }
    let copy = Copy::new();
    let mut editor = editor(&copy.project());
    let installed = editor.install(Vec::new(), vec![Box::new(Failing::default())]);
    installed.expect("the plugin starts");
    let mut window = window(editor);
    let mut before = copy.read("start.scene");
    for _ in 0..2 {
        click(&mut window, "Nouvel objet");
        press(&mut window, Modifiers::COMMAND, Key::S);
        let after = copy.read("start.scene");
        assert!(after.len() > before.len(), "the scene is not saved");
        before = after;
    }
    let messages = window.state().messages().iter();
    let is_told = |text: &str| text.contains("nothing works");
    assert_eq!(messages.filter(|it| is_told(&it.text)).count(), 1);
}

#[test]
fn the_current_workspace_is_shown_even_in_a_small_window() {
    let mut window = open_with_paint();
    window.set_size(Vec2::new(900.0, 560.0));
    open_workspace(&mut window, PAINT);
    assert_eq!(workspace_name(&window), PAINT);
    open_workspace(&mut window, SCENE);
    assert_eq!(workspace_name(&window), SCENE);
}

/// The order of [`Workspace::order`] is only the one inside a group.
#[test]
fn the_workspaces_are_listed_by_group() {
    let mut window = open_with_paint();
    let list = window.get_by_role_and_label(Role::ComboBox, WORKSPACES);
    list.click();
    window.run_steps(3);
    let place = |name: &str| {
        let entries = window.get_all_by_role_and_label(Role::Button, name);
        entries.last().expect("it is in the list").rect()
    };
    let [scene, modeling, paint, network] = [SCENE, "Modélisation", PAINT, "Réseau"].map(place);
    assert!(scene.right() <= modeling.left() && modeling.right() <= network.left());
    assert_eq!(modeling.left(), paint.left());
    assert_eq!([scene.top(), network.top()], [modeling.top(); 2]);
    assert!(paint.top() > modeling.top());
}

#[test]
fn two_plugins_cannot_have_the_same_workspace() {
    struct Other;
    impl EditorPlugin for Other {
        fn manifest(&self) -> Manifest {
            Manifest::new("test.other", "1.0.0")
        }

        fn register(&self, registrar: &mut EditorRegistrar) {
            registrar.workspace(Workspace::new("test.paint", "Other", Icon::Texture));
        }
    }
    let mut editor = editor(&project());
    let plugins: Vec<Box<dyn EditorPlugin>> = vec![Box::new(Paint), Box::new(Other)];
    let error = editor.install(Vec::new(), plugins).unwrap_err();
    assert!(error.to_string().contains("test.paint"), "{error}");
}

/// The language is the same for all the tests of the program, so it has to be French here
/// too.
#[test]
fn panels_are_shown_even_if_no_plugin_has_a_workspace() {
    let mut editor = Editor::new(&project());
    editor.set_language(Language::French);
    let window = window_without_models(editor);
    assert!(has_tab(&window, "Messages"));
}
