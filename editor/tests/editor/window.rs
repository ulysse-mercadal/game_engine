//! The window of the editor, and someone with a mouse and a keyboard.

use bevy_reflect::Reflect;
use editor::{Editor, Project};
use editor_api::egui::accesskit::Role;
use editor_api::egui::{Event, Key, Modifiers, PointerButton, Pos2, Ui, Vec2};
use editor_api::ui_kit::{Icon, Language, size};
use editor_api::{
    ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, KeypadKey, Panel, PanelContext, Place,
    ViewRequest, WorldView,
};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use engine_api::ecs::{Component, Entity, World};
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, Tasks};
use glam::{IVec3, Vec3, Vec4};
use inspector_editor_types::{About, edit_value};
use light_types::PointLight;
use scene_types::Name;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The project that comes with the engine.
pub fn project() -> Project {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
    Project::open(folder).expect("the project is valid")
}

/// The editor with the plugins that most tests need, in French, with the start scene open.
///
/// What is prepared in the background is done at once, however slow the computer is.
///
/// # Arguments
///
/// * `project` - The project.
pub fn editor(project: &Project) -> Editor {
    let logic = [
        &scene::ENGINE_PLUGIN,
        &light::ENGINE_PLUGIN,
        &forward::ENGINE_PLUGIN,
        &shader_pass::ENGINE_PLUGIN,
        &import::ENGINE_PLUGIN,
        &gltf_import::ENGINE_PLUGIN,
        &overlay::ENGINE_PLUGIN,
        &debug_view::ENGINE_PLUGIN,
        &shadow::ENGINE_PLUGIN,
        &modeling::ENGINE_PLUGIN,
        &modeling_view::ENGINE_PLUGIN,
        &rig_view::ENGINE_PLUGIN,
        &sculpt_view::ENGINE_PLUGIN,
        &mesh_checks::ENGINE_PLUGIN,
        &mesh_operations::ENGINE_PLUGIN,
        &armature_modifier::ENGINE_PLUGIN,
        &array_modifier::ENGINE_PLUGIN,
        &bevel_modifier::ENGINE_PLUGIN,
        &boolean_modifier::ENGINE_PLUGIN,
        &build_modifier::ENGINE_PLUGIN,
        &cast_modifier::ENGINE_PLUGIN,
        &corrective_smooth_modifier::ENGINE_PLUGIN,
        &data_transfer_modifier::ENGINE_PLUGIN,
        &decimate_modifier::ENGINE_PLUGIN,
        &deform_modifier::ENGINE_PLUGIN,
        &displace_modifier::ENGINE_PLUGIN,
        &edge_split_modifier::ENGINE_PLUGIN,
        &free_deform_modifier::ENGINE_PLUGIN,
        &hook_modifier::ENGINE_PLUGIN,
        &lattice_modifier::ENGINE_PLUGIN,
        &mask_modifier::ENGINE_PLUGIN,
        &mesh_cache_modifier::ENGINE_PLUGIN,
        &mesh_deform_modifier::ENGINE_PLUGIN,
        &mirror_modifier::ENGINE_PLUGIN,
        &multiresolution_modifier::ENGINE_PLUGIN,
        &remesh_modifier::ENGINE_PLUGIN,
        &screw_modifier::ENGINE_PLUGIN,
        &shrinkwrap_modifier::ENGINE_PLUGIN,
        &skin_modifier::ENGINE_PLUGIN,
        &smooth_by_angle_modifier::ENGINE_PLUGIN,
        &smooth_modifier::ENGINE_PLUGIN,
        &surface_deform_modifier::ENGINE_PLUGIN,
        &surface_smooth_modifier::ENGINE_PLUGIN,
        &uv_project_modifier::ENGINE_PLUGIN,
        &uv_warp_modifier::ENGINE_PLUGIN,
        &warp_modifier::ENGINE_PLUGIN,
        &wave_modifier::ENGINE_PLUGIN,
        &weight_edit_modifier::ENGINE_PLUGIN,
        &weight_mix_modifier::ENGINE_PLUGIN,
        &weight_proximity_modifier::ENGINE_PLUGIN,
        &weighted_normals_modifier::ENGINE_PLUGIN,
        &normal_edit_modifier::ENGINE_PLUGIN,
        &solidify_modifier::ENGINE_PLUGIN,
        &subdivision_modifier::ENGINE_PLUGIN,
        &triangulate_modifier::ENGINE_PLUGIN,
        &weld_modifier::ENGINE_PLUGIN,
        &wireframe_modifier::ENGINE_PLUGIN,
        &network::ENGINE_PLUGIN,
        &network_effects::ENGINE_PLUGIN,
        &network_library::ENGINE_PLUGIN,
        &network_sockets::ENGINE_PLUGIN,
        &animation::ENGINE_PLUGIN,
        &easing::ENGINE_PLUGIN,
        &curve_modifiers::ENGINE_PLUGIN,
        &skeleton::ENGINE_PLUGIN,
        &rig::ENGINE_PLUGIN,
        &notes::ENGINE_PLUGIN,
        &vertex_points::ENGINE_PLUGIN,
        &material::ENGINE_PLUGIN,
    ];
    let panels = [
        &scene_editor::EDITOR_PLUGIN,
        &gizmo_editor::EDITOR_PLUGIN,
        &overlay_editor::EDITOR_PLUGIN,
        &debug_view_editor::EDITOR_PLUGIN,
        &light_editor::EDITOR_PLUGIN,
        &inspector_editor::EDITOR_PLUGIN,
        &asset_editor::EDITOR_PLUGIN,
        &stats_editor::EDITOR_PLUGIN,
        &import_editor::EDITOR_PLUGIN,
        &modeling_editor::EDITOR_PLUGIN,
        &mesh_checks_editor::EDITOR_PLUGIN,
        &mesh_operations_editor::EDITOR_PLUGIN,
        &object_tools_editor::EDITOR_PLUGIN,
        &cut_tools_editor::EDITOR_PLUGIN,
        &draw_tools_editor::EDITOR_PLUGIN,
        &measure_tool_editor::EDITOR_PLUGIN,
        &transform_tools_editor::EDITOR_PLUGIN,
        &notes_editor::EDITOR_PLUGIN,
        &vertex_points_editor::EDITOR_PLUGIN,
        &armature_modifier_editor::EDITOR_PLUGIN,
        &array_modifier_editor::EDITOR_PLUGIN,
        &bevel_modifier_editor::EDITOR_PLUGIN,
        &boolean_modifier_editor::EDITOR_PLUGIN,
        &build_modifier_editor::EDITOR_PLUGIN,
        &cast_modifier_editor::EDITOR_PLUGIN,
        &corrective_smooth_modifier_editor::EDITOR_PLUGIN,
        &data_transfer_modifier_editor::EDITOR_PLUGIN,
        &decimate_modifier_editor::EDITOR_PLUGIN,
        &deform_modifier_editor::EDITOR_PLUGIN,
        &displace_modifier_editor::EDITOR_PLUGIN,
        &edge_split_modifier_editor::EDITOR_PLUGIN,
        &free_deform_modifier_editor::EDITOR_PLUGIN,
        &hook_modifier_editor::EDITOR_PLUGIN,
        &lattice_modifier_editor::EDITOR_PLUGIN,
        &mask_modifier_editor::EDITOR_PLUGIN,
        &mesh_cache_modifier_editor::EDITOR_PLUGIN,
        &mesh_deform_modifier_editor::EDITOR_PLUGIN,
        &mirror_modifier_editor::EDITOR_PLUGIN,
        &multiresolution_modifier_editor::EDITOR_PLUGIN,
        &remesh_modifier_editor::EDITOR_PLUGIN,
        &screw_modifier_editor::EDITOR_PLUGIN,
        &shrinkwrap_modifier_editor::EDITOR_PLUGIN,
        &skin_modifier_editor::EDITOR_PLUGIN,
        &smooth_by_angle_modifier_editor::EDITOR_PLUGIN,
        &smooth_modifier_editor::EDITOR_PLUGIN,
        &surface_deform_modifier_editor::EDITOR_PLUGIN,
        &surface_smooth_modifier_editor::EDITOR_PLUGIN,
        &uv_project_modifier_editor::EDITOR_PLUGIN,
        &uv_warp_modifier_editor::EDITOR_PLUGIN,
        &warp_modifier_editor::EDITOR_PLUGIN,
        &wave_modifier_editor::EDITOR_PLUGIN,
        &weight_edit_modifier_editor::EDITOR_PLUGIN,
        &weight_mix_modifier_editor::EDITOR_PLUGIN,
        &weight_proximity_modifier_editor::EDITOR_PLUGIN,
        &weighted_normals_modifier_editor::EDITOR_PLUGIN,
        &normal_edit_modifier_editor::EDITOR_PLUGIN,
        &solidify_modifier_editor::EDITOR_PLUGIN,
        &subdivision_modifier_editor::EDITOR_PLUGIN,
        &triangulate_modifier_editor::EDITOR_PLUGIN,
        &weld_modifier_editor::EDITOR_PLUGIN,
        &wireframe_modifier_editor::EDITOR_PLUGIN,
        &network_editor::EDITOR_PLUGIN,
        &animation_editor::EDITOR_PLUGIN,
        &skeleton_editor::EDITOR_PLUGIN,
        &rig_editor::EDITOR_PLUGIN,
        &material_editor::EDITOR_PLUGIN,
        &brushes_editor::EDITOR_PLUGIN,
        &sculpt_areas_editor::EDITOR_PLUGIN,
        &sculpt_brushes_editor::EDITOR_PLUGIN,
        &sculpt_commands_editor::EDITOR_PLUGIN,
        &sculpt_filters_editor::EDITOR_PLUGIN,
        &sculpt_guards_editor::EDITOR_PLUGIN,
        &sculpt_editor::EDITOR_PLUGIN,
        &paint_editor::EDITOR_PLUGIN,
    ];
    let mut editor = Editor::new(project);
    editor.set_patience(Duration::from_secs(60));
    editor.set_language(Language::French);
    let logic = logic.map(|plugin| (plugin.create)()).into();
    let panels = panels.map(|plugin| (plugin.create)()).into();
    editor.install(logic, panels).expect("the plugins start");
    let opened = editor.open_scene(&project.settings.scene);
    opened.expect("the scene is valid");
    editor
}

/// Same as when the editor is opened.
pub const SIZE: Vec2 = Vec2::new(1440.0, 900.0);

/// What the list of the workspaces is called.
pub const WORKSPACES: &str = "Espace de travail";

pub type Window = Harness<'static, Editor>;

/// A component with fields of many kinds.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "test.sample")]
pub struct Sample {
    pub is_on: bool,
    pub cell: IVec3,
    pub color: Paint,
    pub far: Vec3,
    pub note: Option<String>,
}

#[derive(Reflect, Clone, Debug, Default, PartialEq)]
pub enum Paint {
    #[default]
    None,
    Mix(u8, u8),
}

/// A component with lists.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "test.lists")]
pub struct Lists {
    pub numbers: Vec<f32>,
    pub paints: Vec<Paint>,
    pub links: Vec<Entity>,
}

/// A component that is one thing or another.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "test.shape")]
pub enum Shape {
    Ball { radius: f32 },
    Cube { side: f32 },
}

impl Default for Shape {
    fn default() -> Self {
        Self::Ball { radius: 1.0 }
    }
}

/// A component whose fields are in a group, see [`TestPanels`].
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "test.grouped")]
pub struct Grouped {
    pub paint: Paint,
    pub place: Vec4,
    pub pick: String,
}

/// What the user can choose in [`Grouped::pick`]: the values and their names.
fn picks(_: WorldView, _: &serde_json::Value) -> Vec<(String, String)> {
    vec![("id_1".to_owned(), "First".to_owned())]
}

pub struct TestPlugin;

impl LogicPlugin for TestPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("test.logic", "1.0.0")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.component::<Sample>();
        registrar.component::<Lists>();
        registrar.component::<Grouped>();
        registrar.component::<Shape>();
    }
}

/// A panel driven by the test.
#[derive(Clone, Default)]
pub struct TestPanels(pub Arc<Mutex<TestPanel>>);

#[derive(Default)]
pub struct TestPanel {
    pub panics: bool,
    pub size: [u32; 2],
    pub errors: Vec<String>,
    /// How many [`Grouped`] are below, with the fields that a plugin can use in its own panel.
    pub values: usize,
}

impl EditorPlugin for TestPanels {
    fn manifest(&self) -> Manifest {
        Manifest::new("test.panels", "1.0.0")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.panel("test.panel", Place::Bottom, self.clone());
        let grouped = ComponentLook::new("test.grouped", Icon::Plugin)
            .field(FieldLook::new("pick", "Pick").choices(picks))
            .group("Together", &["pick", "paint", "place"]);
        registrar.component(grouped);
    }
}

impl Panel for TestPanels {
    fn title(&self) -> &str {
        "Test"
    }

    fn icon(&self) -> Icon {
        Icon::Plugin
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let (panics, size) = {
            let state = self.0.lock().unwrap();
            (state.panics, state.size)
        };
        assert!(!panics, "it is broken");
        ctx.view.draw(ViewRequest::new(size, None));
        let mut state = self.0.lock().unwrap();
        state.errors = ctx.view.errors().to_vec();
        for index in 0..state.values {
            let component = ctx.world.component("test.grouped").unwrap();
            let look = ctx.looks.get(component.id);
            let mut value = (component.default_value)().unwrap();
            ui.push_id(index, |ui| {
                edit_value(ui, ctx, &mut value, About { component, look })
            });
        }
    }
}

/// The window with one more plugin, and its panels.
///
/// # Arguments
///
/// * `plugin` - The plugin.
/// * `panels` - The plugin of its panels.
pub fn open_with(plugin: TestPlugin, panels: TestPanels) -> Window {
    let mut editor = editor(&project());
    let installed = editor.install(vec![Box::new(plugin)], vec![Box::new(panels)]);
    installed.expect("the plugins start");
    window(editor)
}

/// The window of an editor, once the models are read.
///
/// # Arguments
///
/// * `editor` - The editor.
pub fn window(editor: Editor) -> Window {
    let mut window = window_without_models(editor);
    show_models(&mut window);
    window
}

/// The window of an editor, after its first frames, without waiting for the models that are
/// read in the background.
///
/// # Arguments
///
/// * `editor` - The editor.
pub fn window_without_models(editor: Editor) -> Window {
    Harness::builder()
        .with_size(SIZE)
        .build_ui_state(|ui, editor: &mut Editor| editor.ui(ui), editor)
}

/// Runs the first frames, with what is read in the background: the models, then their
/// materials, then the images of these.
///
/// # Arguments
///
/// * `window` - The window.
pub fn show_models(window: &mut Window) {
    window.run_steps(1);
    let tasks = window.state().world().resource::<Tasks>().unwrap().clone();
    loop {
        let started = tasks.started();
        tasks.wait();
        window.run_steps(4);
        if tasks.started() == started {
            break;
        }
    }
}

/// The window of the project that comes with the engine.
pub fn open() -> Window {
    window(editor(&project()))
}

/// The object that has a name.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `name` - The name.
pub fn find(world: &World, name: &str) -> Entity {
    let names = world.query::<(Entity, &Name)>();
    let found = names.iter().find(|(_, other)| other.0 == name);
    found.expect("the entity exists").0
}

/// The light of a lamp.
///
/// # Arguments
///
/// * `window` - The window.
/// * `lamp` - The lamp.
pub fn light_of(window: &Window, lamp: Entity) -> PointLight {
    let light = window.state().world().get::<PointLight>(lamp);
    light.expect("it is a lamp").clone()
}

/// Clicks on a button.
///
/// # Arguments
///
/// * `window` - The window.
/// * `label` - What it says.
pub fn click(window: &mut Window, label: &str) {
    window.get_by_role_and_label(Role::Button, label).click();
    window.run_steps(3);
}

/// Clicks on a field that opens a list, then on a line of the list.
///
/// # Arguments
///
/// * `window` - The window.
/// * `field` - What the field is called.
/// * `entry` - What the line says.
pub fn choose_in(window: &mut Window, field: &str, entry: &str) {
    let role = Role::ComboBox;
    window.get_by_role_and_label(role, field).scroll_to_me();
    window.run_steps(3);
    window.get_by_role_and_label(role, field).click();
    window.run_steps(3);
    let entries = window.query_all_by_role_and_label(Role::Button, entry);
    entries.last().expect("the list has it").click();
    window.run_steps(3);
}

/// Clicks twice on a button.
///
/// # Arguments
///
/// * `window` - The window.
/// * `label` - What it says.
pub fn double_click(window: &mut Window, label: &str) {
    let button = window.get_by_role_and_label(Role::Button, label);
    let position = button.rect().center();
    double_click_at(window, position);
}

/// Clicks twice somewhere, in a single frame, since the time of a test goes too fast
/// for two clicks.
///
/// # Arguments
///
/// * `window` - The window.
/// * `position` - Where to click.
pub fn double_click_at(window: &mut Window, position: Pos2) {
    window.hover_at(position);
    window.run_steps(1);
    let events = [true, false, true, false].map(|pressed| Event::PointerButton {
        pos: position,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    });
    window.input_mut().events.extend(events);
    window.run_steps(4);
}

/// Whether there is a button.
///
/// # Arguments
///
/// * `window` - The window.
/// * `button` - What it says.
pub fn is_shown(window: &Window, button: &str) -> bool {
    let button = window.query_by_role_and_label(Role::Button, button);
    button.is_some()
}

/// Clicks on a button with the right button of the mouse.
///
/// # Arguments
///
/// * `window` - The window.
/// * `label` - What it says.
pub fn right_click(window: &mut Window, label: &str) {
    window
        .get_by_role_and_label(Role::Button, label)
        .click_secondary();
    window.run_steps(3);
}

/// Clicks on a check box.
///
/// # Arguments
///
/// * `window` - The window.
/// * `label` - What it says.
pub fn click_box(window: &mut Window, label: &str) {
    window.get_by_role_and_label(Role::CheckBox, label).click();
    window.run_steps(3);
}

/// Clicks on a tab.
///
/// # Arguments
///
/// * `window` - The window.
/// * `title` - What it says.
pub fn open_tab(window: &mut Window, title: &str) {
    window.get_by_role_and_label(Role::Tab, title).click();
    window.run_steps(3);
}

/// Chooses a workspace in the list of the toolbar.
///
/// Other buttons can have the same name, so the line of the list is the one that was not there
/// before.
///
/// # Arguments
///
/// * `window` - The window.
/// * `name` - What the workspace is called. The window grows for the line at the bottom of some of them, for the
///   panels to always have the same room.
pub fn open_workspace(window: &mut Window, name: &str) {
    let places = |window: &Window| {
        let buttons = window.query_all_by_role_and_label(Role::Button, name);
        buttons.map(|button| button.rect()).collect::<Vec<_>>()
    };
    let footer = match name {
        "Modélisation" | "UV" => size::FOOTER - size::GAP,
        _ => 0.0,
    };
    window.set_size(SIZE + Vec2::new(0.0, footer));
    window.run_steps(1);
    let before = places(window);
    let list = window.get_by_role_and_label(Role::ComboBox, WORKSPACES);
    list.click();
    window.run_steps(3);
    let mut entries = places(window).into_iter();
    let entry = entries.find(|place| !before.contains(place));
    click_at(window, entry.expect("it is in the list").center());
}

/// The name of the workspace that is open.
///
/// # Arguments
///
/// * `window` - The window.
pub fn workspace_name(window: &Window) -> String {
    let list = window.get_by_role_and_label(Role::ComboBox, WORKSPACES);
    list.value().expect("the button says it")
}

/// Presses keys, and releases them.
///
/// # Arguments
///
/// * `window` - The window.
/// * `modifiers` - The keys that are held meanwhile.
/// * `key` - The key.
pub fn press(window: &mut Window, modifiers: Modifiers, key: Key) {
    window.key_press_modifiers(modifiers, key);
    window.run_steps(3);
}

/// Presses a key of the numeric keypad.
///
/// # Arguments
///
/// * `window` - The window.
/// * `modifiers` - The keys to hold.
/// * `key` - The key to press.
pub fn press_keypad(window: &mut Window, modifiers: Modifiers, key: KeypadKey) {
    let digits = [
        Key::Num0,
        Key::Num1,
        Key::Num2,
        Key::Num3,
        Key::Num4,
        Key::Num5,
        Key::Num6,
        Key::Num7,
        Key::Num8,
        Key::Num9,
    ];
    let event = |pressed| Event::Key {
        key: match key {
            KeypadKey::Digit(digit) => digits[usize::from(digit)],
            KeypadKey::Point => Key::Period,
        },
        physical_key: Some(key.mark()),
        pressed,
        repeat: false,
        modifiers,
    };
    window.event_modifiers(event(true), modifiers);
    window.event_modifiers(event(false), modifiers);
    window.run_steps(3);
}

/// Undoes the last change, with the keyboard.
///
/// # Arguments
///
/// * `window` - The window.
pub fn undo(window: &mut Window) {
    press(window, Modifiers::COMMAND, Key::Z);
}

/// Does again what was undone, with the keyboard.
///
/// # Arguments
///
/// * `window` - The window.
pub fn redo(window: &mut Window) {
    press(window, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
}

/// Clicks somewhere.
///
/// # Arguments
///
/// * `window` - The window.
/// * `position` - Where to click.
pub fn click_at(window: &mut Window, position: Pos2) {
    window.hover_at(position);
    window.drag_at(position);
    window.drop_at(position);
    window.run_steps(3);
}

/// Types a text, for the field that has the keyboard or for what follows the mouse.
///
/// # Arguments
///
/// * `window` - The window.
/// * `text` - What to write.
pub fn type_text(window: &mut Window, text: &str) {
    window.event(Event::Text(text.to_owned()));
    window.run_steps(1);
}

/// Replaces the text of a field, without leaving it.
///
/// # Arguments
///
/// * `window` - The window.
/// * `field` - What the field is called.
/// * `text` - The new text.
pub fn write(window: &mut Window, field: &str, text: &str) {
    let field = window.get_by_role_and_label(Role::TextInput, field);
    let position = field.rect().center();
    click_at(window, position);
    press(window, Modifiers::COMMAND, Key::A);
    type_text(window, text);
}

/// Gives a number to a field, and leaves it.
///
/// # Arguments
///
/// * `window` - The window.
/// * `field` - What the field is called.
/// * `text` - The number.
pub fn write_number(window: &mut Window, field: &str, text: &str) {
    let field = window.get_by_role_and_label(Role::SpinButton, field);
    field.focus();
    window.run_steps(2);
    press(window, Modifiers::COMMAND, Key::A);
    type_text(window, text);
    press(window, Modifiers::NONE, Key::Enter);
}

/// Waits for what is done in the background and the actions that are being run, then lets the panels use it.
///
/// # Arguments
///
/// * `window` - The editor.
pub fn finish_tasks(window: &mut Window) {
    for _ in 0..2 {
        let tasks = window.state().world().resource::<Tasks>().unwrap().clone();
        tasks.wait();
        window.run_steps(3);
    }
    while window.state().is_running_actions() {
        std::thread::sleep(Duration::from_millis(1));
        window.run_steps(1);
    }
}

/// Drags the last number that starts with this text to the right.
///
/// # Arguments
///
/// * `window` - The window.
/// * `text` - How the number starts.
pub fn drag_number(window: &mut Window, text: &str) {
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

/// Checks that there is no message for the user.
///
/// # Arguments
///
/// * `window` - The window.
pub fn no_message(window: &Window) {
    let messages = window.state().messages();
    let messages: Vec<_> = messages.iter().map(|message| &message.text).collect();
    assert!(messages.is_empty(), "{messages:?}");
}
