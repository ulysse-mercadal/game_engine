//! Uses the editor as someone with a mouse and a keyboard would.

use bevy_reflect::Reflect;
use editor::{Editor, Project};
use editor_api::egui::accesskit::Role;
use editor_api::egui::{Event, Key, Modifiers, Pos2, Theme, Ui, Vec2, pos2};
use editor_api::ui_kit::Icon;
use editor_api::{EditorPlugin, EditorRegistrar, Panel, PanelContext, Place, Request, ViewRequest};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use egui_wgpu::{RendererOptions, WgpuSetupExisting};
use engine_api::ecs::{ChildOf, Component, Entity, World};
use engine_api::{Command, Despawn, LogicPlugin, LogicRegistrar, Manifest, Spawn};
use glam::{IVec3, Vec3};
use image::RgbaImage;
use import_types::Model;
use light_types::PointLight;
use render::Gpu;
use scene_types::{Name, Transform};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

fn project() -> Project {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
    Project::open(folder).expect("the project is valid")
}

fn editor(project: &Project) -> Editor {
    let logic = [
        &scene::ENGINE_PLUGIN,
        &light::ENGINE_PLUGIN,
        &forward::ENGINE_PLUGIN,
        &shader_pass::ENGINE_PLUGIN,
        &import::ENGINE_PLUGIN,
        &gltf_import::ENGINE_PLUGIN,
    ];
    let panels = [
        &scene_editor::EDITOR_PLUGIN,
        &light_editor::EDITOR_PLUGIN,
        &inspector_editor::EDITOR_PLUGIN,
        &stats_editor::EDITOR_PLUGIN,
        &import_editor::EDITOR_PLUGIN,
    ];
    let mut editor = Editor::new(project);
    let logic = logic.map(|plugin| (plugin.create)()).into();
    let panels = panels.map(|plugin| (plugin.create)()).into();
    editor.install(logic, panels).expect("the plugins start");
    editor.open_scene(project).expect("the scene is valid");
    editor
}

/// Same as when the editor is opened.
const SIZE: Vec2 = Vec2::new(1440.0, 900.0);

type Window = Harness<'static, Editor>;

/// A component with fields of many kinds.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "test.sample")]
struct Sample {
    cell: IVec3,
    color: Paint,
    far: Vec3,
    note: Option<String>,
}

#[derive(Reflect, Clone, Debug, Default, PartialEq)]
enum Paint {
    #[default]
    None,
    Mix(u8, u8),
}

struct TestPlugin;

impl LogicPlugin for TestPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("test.logic", "1.0.0")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.component::<Sample>();
    }
}

/// A panel driven by the test.
#[derive(Clone, Default)]
struct TestPanels(Arc<Mutex<TestPanel>>);

#[derive(Default)]
struct TestPanel {
    panics: bool,
    size: [u32; 2],
    errors: Vec<String>,
}

impl EditorPlugin for TestPanels {
    fn manifest(&self) -> Manifest {
        Manifest::new("test.panels", "1.0.0")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.panel("test.panel", Place::Bottom, self.clone());
    }
}

impl Panel for TestPanels {
    fn title(&self) -> &str {
        "Test"
    }

    fn icon(&self) -> Icon {
        Icon::Plugin
    }

    fn ui(&mut self, _: &mut Ui, ctx: &mut PanelContext) {
        let (panics, size) = {
            let state = self.0.lock().unwrap();
            (state.panics, state.size)
        };
        assert!(!panics, "it is broken");
        ctx.view.draw(ViewRequest::new(size, None));
        self.0.lock().unwrap().errors = ctx.view.errors().to_vec();
    }
}

fn open_with(plugin: TestPlugin, panels: TestPanels) -> Window {
    let mut editor = editor(&project());
    let installed = editor.install(vec![Box::new(plugin)], vec![Box::new(panels)]);
    installed.expect("the plugins start");
    window(editor)
}

fn window(editor: Editor) -> Window {
    let mut window = Harness::builder()
        .with_size(SIZE)
        .build_ui_state(|ui, editor: &mut Editor| editor.ui(ui), editor);
    // Imported models appear on the second frame.
    window.run_steps(4);
    window
}

fn open() -> Window {
    window(editor(&project()))
}

fn find(world: &World, name: &str) -> Entity {
    let names = world.query::<(Entity, &Name)>();
    let found = names.iter().find(|(_, other)| other.0 == name);
    found.expect("the entity exists").0
}

fn click(window: &mut Window, label: &str) {
    window.get_by_role_and_label(Role::Button, label).click();
    window.run_steps(3);
}

fn open_tab(window: &mut Window, title: &str) {
    window.get_by_role_and_label(Role::Tab, title).click();
    window.run_steps(3);
}

fn press(window: &mut Window, modifiers: Modifiers, key: Key) {
    window.key_press_modifiers(modifiers, key);
    window.run_steps(3);
}

fn undo(window: &mut Window) {
    press(window, Modifiers::COMMAND, Key::Z);
}

fn redo(window: &mut Window) {
    press(window, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
}

fn click_at(window: &mut Window, position: Pos2) {
    window.hover_at(position);
    window.drag_at(position);
    window.drop_at(position);
    window.run_steps(3);
}

/// Replaces the text of a field, without leaving it.
fn write(window: &mut Window, field: &str, text: &str) {
    let field = window.get_by_role_and_label(Role::TextInput, field);
    let position = field.rect().center();
    click_at(window, position);
    press(window, Modifiers::COMMAND, Key::A);
    window.event(Event::Text(text.to_owned()));
    window.run_steps(1);
}

/// Drags the last number that starts with this text to the right.
fn drag_number(window: &mut Window, text: &str) {
    let start = {
        let numbers = window.get_all_by_role(Role::SpinButton);
        let is_shown = |value: String| value.starts_with(text);
        let mut numbers = numbers.filter(|it| it.value().is_some_and(is_shown));
        let number = numbers.next_back().expect("the number is shown");
        number.rect().center()
    };
    window.hover_at(start);
    window.drag_at(start);
    window.run_steps(1);
    for step in 1..6 {
        window.hover_at(start + Vec2::new(step as f32 * 10.0, 0.0));
        window.run_steps(1);
    }
    window.drop_at(start + Vec2::new(50.0, 0.0));
    window.run_steps(2);
}

fn no_message(window: &Window) {
    let messages = window.state().messages();
    let messages: Vec<_> = messages.iter().map(|message| &message.text).collect();
    assert!(messages.is_empty(), "{messages:?}");
}

#[test]
fn a_deleted_entity_comes_back_with_its_children() {
    let mut window = open();
    let count = window.state().world().entity_count();
    let crates = find(window.state().world(), "Crates");
    click(&mut window, "Crates");
    window.hover_at(
        window
            .get_by_role_and_label(Role::Button, "Crates")
            .rect()
            .center(),
    );
    press(&mut window, Modifiers::NONE, Key::Delete);
    assert!(!window.state().world().is_alive(crates));

    undo(&mut window);
    let world = window.state().world();
    assert_eq!(world.entity_count(), count);
    assert_eq!(world.get::<Name>(crates).unwrap().0, "Crates");
    assert_eq!(world.sources::<ChildOf>(crates).len(), 1);
    redo(&mut window);
    assert!(!window.state().world().is_alive(crates));
    no_message(&window);
}

#[test]
fn an_entity_is_added_and_selected() {
    let mut window = open();
    click(&mut window, "Nouvel objet");
    let added = find(window.state().world(), "Objet");
    assert!(window.state_mut().selection().contains(added));
    assert!(window.state().world().has::<Transform>(added));
    no_message(&window);
}

#[test]
fn a_new_name_is_one_change() {
    let mut window = open();
    click(&mut window, "Lamp");
    let lamp = find(window.state().world(), "Lamp");
    write(&mut window, "Nom", "Moon");
    press(&mut window, Modifiers::NONE, Key::Enter);
    let name = |window: &Window| window.state().world().get::<Name>(lamp).unwrap().0.clone();
    assert_eq!(name(&window), "Moon");
    undo(&mut window);
    assert_eq!(name(&window), "Lamp");
    no_message(&window);
}

#[test]
fn a_whole_drag_is_undone_at_once() {
    let mut window = open();
    click(&mut window, "Lamp");
    let lamp = find(window.state().world(), "Lamp");
    let read = |window: &Window| *window.state().world().get::<PointLight>(lamp).unwrap();
    let before = read(&window);

    drag_number(&mut window, "10");
    assert!(read(&window).range > before.range, "{:?}", read(&window));
    undo(&mut window);
    assert_eq!(read(&window), before);
    no_message(&window);
}

#[test]
fn a_component_is_added_from_the_menu() {
    let mut window = open();
    click(&mut window, "Nouvel objet");
    let entity = find(window.state().world(), "Objet");
    click(&mut window, "Ajouter un composant");
    click(&mut window, "PointLight");
    assert!(window.state().world().has::<PointLight>(entity));
    undo(&mut window);
    assert!(!window.state().world().has::<PointLight>(entity));
    no_message(&window);
}

#[test]
fn a_click_in_the_view_selects_what_is_there() {
    let mut window = open();
    // The crates are in the middle of the start scene.
    let center = pos2(695.0, 397.0);
    window.hover_at(center);
    window.drag_at(center);
    window.drop_at(center);
    window.run_steps(2);
    let selected = window.state_mut().selection().entity();
    let selected = selected.expect("something is selected");
    let name = window
        .state()
        .world()
        .get::<Name>(selected)
        .unwrap()
        .0
        .clone();
    assert!(["Bottom", "Top"].contains(&&*name), "{name}");
}

#[test]
fn a_name_being_written_is_kept_when_something_else_is_selected() {
    let mut window = open();
    click(&mut window, "Lamp");
    let lamp = find(window.state().world(), "Lamp");
    write(&mut window, "Nom", "Moon");
    click(&mut window, "Crates");
    let name = window.state().world().get::<Name>(lamp).unwrap().0.clone();
    assert_eq!(name, "Moon");
    let crates = find(window.state().world(), "Crates");
    assert!(window.state_mut().selection().contains(crates));
    no_message(&window);
}

#[test]
fn escape_gives_up_what_was_written() {
    let mut window = open();
    click(&mut window, "Lamp");
    write(&mut window, "Nom", "Moon");
    press(&mut window, Modifiers::NONE, Key::Escape);
    find(window.state().world(), "Lamp");
    no_message(&window);
}

#[test]
fn an_import_is_undone_after_a_deleted_entity() {
    let mut window = open();
    let count = window.state().world().entity_count();
    let lamp = find(window.state().world(), "Lamp");
    let run = |window: &mut Window, command: Box<dyn Command>| {
        let label = String::new();
        window.state_mut().run(Request {
            label,
            gesture: None,
            command,
        });
        window.run_steps(3);
    };
    run(&mut window, Box::new(Despawn(lamp)));
    // Something that the user did not do, so that is not undone.
    let other = window.state_mut().world_mut().spawn(()).unwrap();
    let model = Model {
        path: "models/crates.gltf".to_owned(),
    };
    run(&mut window, Box::new(Spawn::default().with(&model)));
    assert!(window.state().world().entity_count() > count);
    undo(&mut window);
    undo(&mut window);
    assert_eq!(window.state().world().entity_count(), count + 1);
    assert!(window.state().world().is_alive(lamp));
    assert!(window.state().world().is_alive(other));
    no_message(&window);
}

#[test]
fn every_kind_of_field_can_be_changed() {
    let mut window = open_with(TestPlugin, TestPanels::default());
    let sample = Sample {
        cell: IVec3::splat(10),
        color: Paint::Mix(20, 21),
        note: Some("red".to_owned()),
        far: Vec3::splat(f32::INFINITY),
    };
    let world = window.state_mut().world_mut();
    let entity = world.spawn((Name("Sample".to_owned()), sample)).unwrap();
    window.run_steps(1);
    click(&mut window, "Sample");
    let read = |window: &Window| {
        let world = window.state().world();
        world.get::<Sample>(entity).unwrap().clone()
    };
    drag_number(&mut window, "10");
    assert!(read(&window).cell.z > 10, "{:?}", read(&window));
    drag_number(&mut window, "21");
    let Paint::Mix(20, changed) = read(&window).color else {
        panic!("{:?}", read(&window));
    };
    assert!(changed > 21);
    assert_eq!(read(&window).far, Vec3::splat(f32::INFINITY));

    let is_there = |window: &Window| {
        window
            .get_all_by_role(Role::CheckBox)
            .last()
            .unwrap()
            .rect()
    };
    let position = is_there(&window).center();
    click_at(&mut window, position);
    assert_eq!(read(&window).note, None);
    click_at(&mut window, position);
    assert_eq!(read(&window).note, Some(String::new()));
    no_message(&window);
}

#[test]
fn a_panel_that_panics_is_stopped() {
    let panels = TestPanels::default();
    let mut window = open_with(TestPlugin, panels.clone());
    open_tab(&mut window, "Test");
    window.run_steps(3);
    no_message(&window);
    panels.0.lock().unwrap().panics = true;
    window.run_steps(2);
    panels.0.lock().unwrap().panics = false;
    window.run_steps(2);
    let messages = window.state().messages();
    let messages: Vec<_> = messages.iter().map(|message| &*message.text).collect();
    assert_eq!(messages, ["Test s'est arrêté : it is broken"]);
    let is_shown = |window: &Window, label| window.query_by_label(label).is_some();
    assert!(is_shown(&window, "it is broken"));
    click(&mut window, "Relancer");
    assert!(!is_shown(&window, "it is broken"));
    // The others still work.
    click(&mut window, "Lamp");
    assert!(window.state_mut().selection().entity().is_some());
}

#[test]
fn a_view_recovers_from_a_size_that_is_refused() {
    let _alone = use_gpu_alone();
    for gpu in render_testing::all() {
        let project = project();
        let panels = TestPanels::default();
        let mut editor = editor(&project);
        let plugin = Box::new(panels.clone());
        editor.install(Vec::new(), vec![plugin]).unwrap();
        editor.use_gpu(&project, render_state(gpu)).unwrap();
        let mut errors_with = |size| {
            panels.0.lock().unwrap().size = size;
            let mut window = window(std::mem::take(&mut editor));
            open_tab(&mut window, "Test");
            window.run_steps(3);
            editor = std::mem::take(window.state_mut());
            panels.0.lock().unwrap().errors.clone()
        };
        let errors = errors_with([100_000, 64]);
        assert!(errors.iter().any(|it| it.contains("100000")), "{errors:?}");
        assert!(errors_with([64, 64]).is_empty());
    }
}

#[test]
fn the_window_is_drawn_with_the_scene() {
    // Without the text around it, which changes at each run.
    let view = [270, 170, 780, 490];
    let reference = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/images/view.png");
    let _alone = use_gpu_alone();
    for gpu in render_testing::all() {
        let project = project();
        let mut editor = editor(&project);
        let gpu = render_state(gpu);
        editor.use_gpu(&project, gpu.clone()).unwrap();
        let renderer = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(gpu);
        let mut window = Harness::builder()
            .with_size(SIZE)
            .renderer(renderer)
            .build_ui_state(|ui, editor: &mut Editor| editor.ui(ui), editor);
        window.run_steps(4);
        let image = window.render().expect("the window is drawn");
        let pixels = crop(&image, view);
        render_testing::compare(&pixels, [view[2], view[3]], &reference);
        no_message(&window);
    }
}

fn crop(image: &RgbaImage, [left, top, width, height]: [u32; 4]) -> Vec<u8> {
    let rows = image.rows().skip(top as usize).take(height as usize);
    let pixels = rows.flat_map(|row| row.skip(left as usize).take(width as usize));
    pixels.flat_map(|pixel| pixel.0).collect()
}

/// `render_state` lists the graphics cards again, and OpenGL refuses that while another
/// thread draws.
fn use_gpu_alone() -> MutexGuard<'static, ()> {
    static GPU: Mutex<()> = Mutex::new(());
    GPU.lock().unwrap_or_else(PoisonError::into_inner)
}

fn render_state(gpu: &Gpu) -> egui_wgpu::RenderState {
    let Gpu {
        instance,
        adapter,
        device,
        queue,
    } = gpu.clone();
    let setup = WgpuSetupExisting {
        instance,
        adapter,
        device,
        queue,
    };
    egui_kittest::wgpu::create_render_state(setup.into(), RendererOptions::default())
}

fn choose(window: &mut Window, menu: &str, item: &str) {
    click(window, menu);
    click(window, item);
}

#[test]
fn the_theme_and_the_font_change_without_a_restart() {
    let mut window = open();
    assert_eq!(window.ctx.theme(), Theme::Dark);
    choose(&mut window, "Affichage", "Thème clair");
    assert_eq!(window.ctx.theme(), Theme::Light);
    let width = |window: &Window| {
        let tab = window.get_by_role_and_label(Role::Tab, "Statistiques");
        tab.rect().width()
    };
    let before = width(&window);
    choose(&mut window, "Affichage", "Police Inter");
    assert_ne!(width(&window), before);
    no_message(&window);
}

#[test]
fn a_panel_is_closed_and_opened_from_the_menu() {
    let mut window = open();
    let is_open = |window: &Window| {
        let tab = window.query_by_role_and_label(Role::Tab, "Statistiques");
        tab.is_some()
    };
    choose(&mut window, "Panneaux", "Statistiques");
    assert!(!is_open(&window));
    choose(&mut window, "Panneaux", "Statistiques");
    assert!(is_open(&window));
    choose(&mut window, "Panneaux", "Statistiques");
    choose(&mut window, "Panneaux", "Rétablir la disposition");
    assert!(is_open(&window));
}

#[test]
fn a_dragged_tab_joins_another_side() {
    let mut window = open();
    let tab = |window: &Window, title| {
        let tab = window.get_by_role_and_label(Role::Tab, title);
        tab.rect().center()
    };
    let start = tab(&window, "Statistiques");
    let end = tab(&window, "Propriétés");
    window.hover_at(start);
    window.drag_at(start);
    window.run_steps(1);
    for step in 1..=5 {
        window.hover_at(start.lerp(end, step as f32 / 5.0));
        window.run_steps(1);
    }
    window.drop_at(end);
    window.run_steps(3);
    assert_eq!(tab(&window, "Statistiques").y, tab(&window, "Propriétés").y);
}

#[test]
fn the_search_hides_the_other_objects() {
    let mut window = open();
    write(&mut window, "Rechercher un objet", "lam");
    window.run_steps(2);
    assert!(window.query_by_label("Lamp").is_some());
    assert!(window.query_by_label("Camera").is_none());
}

#[test]
fn an_object_is_renamed_in_the_hierarchy() {
    let mut window = open();
    click(&mut window, "Lamp");
    let lamp = find(window.state().world(), "Lamp");
    press(&mut window, Modifiers::NONE, Key::F2);
    window.event(Event::Text("Moon".to_owned()));
    press(&mut window, Modifiers::NONE, Key::Enter);
    let name = &window.state().world().get::<Name>(lamp).unwrap().0;
    assert_eq!(name, "Moon");
    no_message(&window);
}

#[test]
fn escape_gives_up_a_new_name_in_the_hierarchy() {
    let mut window = open();
    click(&mut window, "Lamp");
    press(&mut window, Modifiers::NONE, Key::F2);
    window.event(Event::Text("Moon".to_owned()));
    press(&mut window, Modifiers::NONE, Key::Escape);
    click(&mut window, "Crates");
    find(window.state().world(), "Lamp");
}

#[test]
fn escape_takes_back_a_drag() {
    let mut window = open();
    click(&mut window, "Lamp");
    let lamp = find(window.state().world(), "Lamp");
    let read = |window: &Window| *window.state().world().get::<PointLight>(lamp).unwrap();
    let before = read(&window);
    let start = window.get_by_label("Portée").rect().center();
    window.hover_at(start);
    window.drag_at(start);
    window.run_steps(1);
    window.hover_at(start + Vec2::new(40.0, 0.0));
    window.run_steps(2);
    assert_ne!(read(&window), before);
    press(&mut window, Modifiers::NONE, Key::Escape);
    assert_eq!(read(&window), before);
}

#[test]
fn the_view_takes_its_place_back_once_it_is_opened_again() {
    let mut window = open();
    let left = |window: &Window, title| {
        let tab = window.get_by_role_and_label(Role::Tab, title);
        tab.rect().left()
    };
    let before = left(&window, "Scène");
    choose(&mut window, "Panneaux", "Jeu");
    click(&mut window, "Panneaux");
    let entry = window
        .get_all_by_role_and_label(Role::Button, "Scène")
        .next_back();
    entry.expect("the panel is in the menu").click();
    window.run_steps(3);
    assert!(window.query_by_role_and_label(Role::Tab, "Scène").is_none());
    click(&mut window, "Panneaux");
    let entry = window
        .get_all_by_role_and_label(Role::Button, "Scène")
        .next_back();
    entry.expect("the panel is in the menu").click();
    window.run_steps(3);
    assert_eq!(left(&window, "Scène"), before);
    assert!(left(&window, "Scène") < left(&window, "Propriétés"));
}
