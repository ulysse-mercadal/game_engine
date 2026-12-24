//! Uses the editor as someone with a mouse and a keyboard would.

use editor::{Editor, Project};
use editor_api::egui::{Key, Modifiers, Vec2, accesskit::Role, pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use egui_wgpu::{RendererOptions, WgpuSetupExisting};
use engine_api::ecs::{ChildOf, Entity, World};
use image::RgbaImage;
use light_types::PointLight;
use render::Gpu;
use scene_types::{Name, Transform};
use std::path::Path;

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

type Window = Harness<'static, Editor>;

fn window(editor: Editor) -> Window {
    let mut window = Harness::builder()
        .with_size(Vec2::new(1200.0, 800.0))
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

fn no_message(window: &Window) {
    let messages = window.state().messages();
    let messages: Vec<_> = messages.iter().map(ToString::to_string).collect();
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
    click(&mut window, "Add entity");
    let added = find(window.state().world(), "Entity");
    assert!(window.state_mut().selection().contains(added));
    assert!(window.state().world().has::<Transform>(added));
    no_message(&window);
}

#[test]
fn a_new_name_is_one_change() {
    let mut window = open();
    click(&mut window, "Lamp");
    let lamp = find(window.state().world(), "Lamp");
    let field = |window: &Window| {
        let field = window.get_all_by_role(Role::TextInput).next();
        field.expect("the name can be edited").rect().center()
    };
    let position = field(&window);
    window.hover_at(position);
    window.drag_at(position);
    window.drop_at(position);
    window.run_steps(2);
    press(&mut window, Modifiers::COMMAND, Key::A);
    let text = editor_api::egui::Event::Text("Moon".to_owned());
    window.event(text);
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

    let range = window.get_all_by_role(Role::SpinButton);
    let mut range = range.filter(|widget| widget.value().is_some_and(|it| it.starts_with("10")));
    let start = range.next_back().expect("the range is shown").rect().center();
    window.hover_at(start);
    window.drag_at(start);
    window.run_steps(1);
    for step in 1..6 {
        window.hover_at(start + Vec2::new(step as f32 * 10.0, 0.0));
        window.run_steps(1);
    }
    window.drop_at(start + Vec2::new(50.0, 0.0));
    window.run_steps(2);
    assert!(read(&window).range > before.range, "{:?}", read(&window));
    undo(&mut window);
    assert_eq!(read(&window), before);
    no_message(&window);
}

#[test]
fn a_component_is_added_from_the_menu() {
    let mut window = open();
    click(&mut window, "Add entity");
    let entity = find(window.state().world(), "Entity");
    click(&mut window, "Add component");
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
    let center = pos2(540.0, 330.0);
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
fn the_window_is_drawn_with_the_scene() {
    // Without the text around it, which changes at each run.
    let view = [200, 100, 680, 480];
    let reference = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/images/view.png");
    for gpu in render_testing::all() {
        let project = project();
        let mut editor = editor(&project);
        let gpu = render_state(gpu);
        editor.use_gpu(&project, gpu.clone()).unwrap();
        let renderer = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(gpu);
        let mut window = Harness::builder()
            .with_size(Vec2::new(1200.0, 800.0))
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
