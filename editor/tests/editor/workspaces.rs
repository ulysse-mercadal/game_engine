use crate::choose;
use crate::window::*;
use editor::Editor;
use editor_api::egui::accesskit::Role;
use editor_api::egui::{Key, Modifiers, Ui};
use editor_api::ui_kit::{Icon, Language};
use editor_api::{EditorPlugin, EditorRegistrar, Panel, PanelContext, Place, Workspace};
use egui_kittest::kittest::Queryable;
use engine_api::Manifest;

const SCENE: &str = "Espace de travail Scène";
const PAINT: &str = "Espace de travail Painting";

/// A workspace with a panel of its own, and the view of the scene.
struct Paint;

impl EditorPlugin for Paint {
    fn manifest(&self) -> Manifest {
        Manifest::new("test.paint", "1.0.0")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.workspace(
            Workspace::new("test.paint", "Painting", Icon::Texture)
                .panel("scene.viewport", Place::Center)
                .wide_panel("test.brushes", Place::Left, 400.0)
                .with_own_tools(),
        );
        registrar.workspace_panel("test.brushes", Brushes);
    }
}

struct Brushes;

impl Panel for Brushes {
    fn title(&self) -> &str {
        "Brushes"
    }

    fn icon(&self) -> Icon {
        Icon::Texture
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        if ui.button(ctx.workspace).clicked() {
            ctx.commands.open_workspace("scene");
        }
    }
}

fn open_with_paint() -> Window {
    let mut editor = editor(&project());
    let installed = editor.install(Vec::new(), vec![Box::new(Paint)]);
    installed.expect("the plugin starts");
    window(editor)
}

fn has_tab(window: &Window, title: &str) -> bool {
    window.query_by_role_and_label(Role::Tab, title).is_some()
}

#[test]
fn a_workspace_only_shows_the_panels_that_it_names() {
    let mut window = open_with_paint();
    assert!(has_tab(&window, "Hiérarchie") && !has_tab(&window, "Brushes"));
    open_tab(&mut window, PAINT);
    assert!(!has_tab(&window, "Hiérarchie") && has_tab(&window, "Brushes"));
    let view = window.get_by_role_and_label(Role::Tab, "Scène");
    assert!(view.rect().left() > 400.0);
    // A panel can go to another workspace.
    click(&mut window, "test.paint");
    assert!(has_tab(&window, "Hiérarchie") && !has_tab(&window, "Brushes"));
}

#[test]
fn each_workspace_keeps_its_own_arrangement() {
    let mut window = open_with_paint();
    open_tab(&mut window, PAINT);
    choose(&mut window, "Panneaux", "Hiérarchie");
    choose(&mut window, "Panneaux", "Brushes");
    assert!(has_tab(&window, "Hiérarchie") && !has_tab(&window, "Brushes"));
    open_tab(&mut window, SCENE);
    choose(&mut window, "Panneaux", "Hiérarchie");
    assert!(!has_tab(&window, "Hiérarchie"));
    press(&mut window, Modifiers::COMMAND, Key::PageDown);
    assert!(has_tab(&window, "Hiérarchie") && !has_tab(&window, "Brushes"));
    choose(&mut window, "Panneaux", "Rétablir la disposition");
    assert!(!has_tab(&window, "Hiérarchie") && has_tab(&window, "Brushes"));
    press(&mut window, Modifiers::COMMAND, Key::PageDown);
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
    open_tab(&mut window, PAINT);
    assert!(!has_magnet(&window));
    press(&mut window, Modifiers::NONE, Key::Delete);
    assert_eq!(count(&window), before);
    open_tab(&mut window, SCENE);
    press(&mut window, Modifiers::NONE, Key::Delete);
    assert!(count(&window) < before);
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

#[test]
fn panels_are_shown_even_if_no_plugin_has_a_workspace() {
    let mut editor = Editor::new(&project());
    // It is the same for all the tests.
    editor.set_language(Language::French);
    let window = window_without_models(editor);
    assert!(has_tab(&window, "Messages"));
}
