//! Uses the editor as someone with a mouse and a keyboard would.

mod actions;
mod animation;
mod any_order;
mod assets;
mod assistant;
mod assistant_tools;
mod bones;
mod bound_modifiers;
mod disk;
mod extensions;
mod eyedropper;
mod game;
mod materials;
mod modeling;
mod modeling_view;
mod network;
mod object_tools;
mod painting;
mod properties;
mod scenes;
mod sculpt_areas;
mod sculpt_cloth;
mod sculpt_detail;
mod sculpt_filters;
mod sculpt_goals;
mod sculpt_levels;
mod sculpt_paint;
mod sculpt_remakes;
mod sculpt_spreads;
mod sculpt_transform;
mod sculpting;
mod selection;
mod shortcuts;
mod texture_coordinates;
mod tools;
mod weights;
mod window;
mod workspaces;

use assets::open_models;
use editor::{Editor, Project};
use editor_api::egui::accesskit::{Role, Toggled};
use editor_api::egui::{
    Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Theme, TouchPhase,
    Vec2, pos2, vec2,
};
use editor_api::ui_kit::tr;
use editor_api::{KeypadKey, Request};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_wgpu::wgpu::PollType;
use egui_wgpu::{RendererOptions, WgpuSetupExisting};
use engine_api::ecs::{ChildOf, Entity};
use engine_api::{Assets, Command, Despawn, Spawn};
use glam::{IVec3, Vec3};
use image::{Rgba, RgbaImage};
use import_types::Model;
use light_types::PointLight;
use render::Gpu;
use scene_types::{Material, Mesh, MeshInstance, Name, Transform, Transparency};
use scenes::Copy;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use window::*;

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
    let read = |window: &Window| light_of(window, lamp);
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
    window
        .get_by_role_and_label(Role::Button, "Lumière ponctuelle")
        .scroll_to_me();
    window.run_steps(3);
    click(&mut window, "Lumière ponctuelle");
    assert!(window.state().world().has::<PointLight>(entity));
    undo(&mut window);
    assert!(!window.state().world().has::<PointLight>(entity));
    no_message(&window);
}

/// The crates are in the middle of the start scene.
#[test]
fn a_click_in_the_view_selects_what_is_there() {
    let mut window = open();
    let center = pos2(695.0, 397.0);
    window.hover_at(center);
    window.drag_at(center);
    window.drop_at(center);
    window.run_steps(2);
    let selected = window.state_mut().selection().main();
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

/// What the user did not do is not undone.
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
        is_on: false,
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

/// The other panels still work.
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
    click(&mut window, "Lamp");
    assert!(window.state_mut().selection().main().is_some());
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

/// Only the view is compared, without the text around it, which changes at each run.
#[test]
fn the_window_is_drawn_with_the_scene() {
    let view = [270, 170, 780, 490];
    let reference = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/images/view.png");
    let _alone = use_gpu_alone();
    for gpu in render_testing::all() {
        let mut window = open_with_gpu(gpu);
        let image = picture(&mut window, gpu);
        let pixels = crop(&image, view);
        render_testing::compare(&pixels, [view[2], view[3]], &reference);
        no_message(&window);
    }
}

/// The color is the one of a plank of a crate, far from the pointer when the eyedropper
/// is taken.
///
/// The click does not reach the view.
#[test]
fn a_color_is_taken_from_the_window() {
    let _alone = use_gpu_alone();
    for gpu in render_testing::all() {
        let mut window = open_with_gpu(gpu);
        click(&mut window, "Lamp");
        let lamp = find(window.state().world(), "Lamp");
        let before = light_of(&window, lamp).color;
        let place = pos2(690.0, 300.0);

        take_eyedropper(&mut window);
        press(&mut window, Modifiers::NONE, Key::Escape);
        click_at(&mut window, place);
        assert_eq!(light_of(&window, lamp).color, before);

        click(&mut window, "Lamp");
        take_eyedropper(&mut window);
        let image = picture(&mut window, gpu);
        let [red, green, blue, _] = image.get_pixel(place.x as u32, place.y as u32).0;
        click_at(&mut window, place);
        assert_ne!(light_of(&window, lamp).color, before);
        let code = format!("#{red:02X}{green:02X}{blue:02X}");
        let field = window.get_by_role_and_label(Role::TextInput, "Couleur");
        assert_eq!(field.value().as_deref(), Some(&*code));
        assert!(window.state_mut().selection().contains(lamp));
        undo(&mut window);
        assert_eq!(light_of(&window, lamp).color, before);
        no_message(&window);
    }
}

/// The button is there when the pointer is over the field.
///
/// # Arguments
///
/// * `window` - The window.
fn take_eyedropper(window: &mut Window) {
    let field = window.get_by_role_and_label(Role::TextInput, "Couleur");
    let position = field.rect().center();
    window.hover_at(position);
    window.run_steps(2);
    click(window, "Prélever la couleur : Couleur");
}

/// A window with a picture. Call [`use_gpu_alone`] before.
///
/// # Arguments
///
/// * `gpu` - The graphics card.
fn open_with_gpu(gpu: &Gpu) -> Window {
    open_project_with_gpu(&project(), gpu)
}

/// The window of a project, as the graphics card draws it.
///
/// # Arguments
///
/// * `project` - The project.
/// * `gpu` - The graphics card.
fn open_project_with_gpu(project: &Project, gpu: &Gpu) -> Window {
    draw_with_gpu(editor(project), project, gpu)
}

/// The window of an editor, as the graphics card draws it.
///
/// # Arguments
///
/// * `editor` - The editor.
/// * `project` - Its project.
/// * `gpu` - The graphics card.
fn draw_with_gpu(mut editor: Editor, project: &Project, gpu: &Gpu) -> Window {
    let gpu = render_state(gpu);
    editor.use_gpu(project, gpu.clone()).unwrap();
    let renderer = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(gpu);
    let mut window = Harness::builder()
        .with_size(SIZE)
        .renderer(renderer)
        .build_ui_state(|ui, editor: &mut Editor| editor.ui(ui), editor);
    show_models(&mut window);
    window
}

/// What the window shows.
///
/// `Harness::render` fails if the graphics card needs more than ten seconds. A processor that does its
/// work can need more for the frames of a project that opens, so they are drawn first.
///
/// # Arguments
///
/// * `window` - The window.
/// * `gpu` - The graphics card that draws it.
fn picture(window: &mut Window, gpu: &Gpu) -> RgbaImage {
    let drawn = gpu.device.poll(PollType::wait_indefinitely());
    drawn.expect("the graphics card works");
    window.render().expect("the window is drawn")
}

/// The color in the middle of the tile of a file.
///
/// # Arguments
///
/// * `window` - The window.
/// * `gpu` - The graphics card that draws it.
/// * `name` - What the tile says.
fn picture_color(window: &mut Window, gpu: &Gpu, name: &str) -> [u8; 3] {
    let tile = window.get_by_role_and_label(Role::Button, name).rect();
    let center = tile.center_top() + vec2(0.0, tile.width() / 2.0);
    let image = picture(window, gpu);
    let [red, green, blue, _] = image.get_pixel(center.x as u32, center.y as u32).0;
    [red, green, blue]
}

/// The picture of the crates is brown.
///
/// The other picture is then changed, as another program does.
#[test]
fn files_have_a_picture() {
    let _alone = use_gpu_alone();
    for gpu in render_testing::all() {
        let copy = Copy::new();
        let red = RgbaImage::from_pixel(8, 4, Rgba([255, 0, 0, 255]));
        red.save(copy.0.path().join("models/red.png")).unwrap();
        let mut window = open_project_with_gpu(&copy.project(), gpu);
        open_models(&mut window);
        let start = Instant::now();
        let is_ready = |window: &mut Window| {
            let [red, _, blue] = picture_color(window, gpu, "crates.gltf");
            picture_color(window, gpu, "red.png") == [255, 0, 0] && red > blue.saturating_add(40)
        };
        while !is_ready(&mut window) {
            assert!(start.elapsed() < Duration::from_secs(60));
            std::thread::sleep(Duration::from_millis(5));
            window.run_steps(1);
        }
        let blue = RgbaImage::from_pixel(9, 9, Rgba([0, 0, 255, 255]));
        blue.save(copy.0.path().join("models/red.png")).unwrap();
        while picture_color(&mut window, gpu, "red.png") != [0, 0, 255] {
            assert!(start.elapsed() < Duration::from_secs(60));
            std::thread::sleep(Duration::from_millis(20));
            window.run_steps(1);
        }
        no_message(&window);
    }
}

/// The pixels of a part of a picture.
///
/// # Arguments
///
/// * `image` - The picture.
/// * `left` - Where the part starts from the left, in pixels.
/// * `top` - Where it starts from the top, in pixels.
/// * `width` - Its width, in pixels.
/// * `height` - Its height, in pixels.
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

/// The graphics card as egui wants it.
///
/// # Arguments
///
/// * `gpu` - The graphics card.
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

/// Clicks on an item of a menu.
///
/// # Arguments
///
/// * `window` - The window.
/// * `menu` - The title of the menu.
/// * `item` - What the item says.
fn choose(window: &mut Window, menu: &str, item: &str) {
    click(window, menu);
    click(window, item);
}

/// Numbers do not change how the scene is drawn: they are for the elements of a mesh.
#[test]
fn a_key_opens_the_ways_to_draw() {
    let mut window = open();
    let shown = |window: &Window| {
        let menu = window.get_by_role_and_label(Role::ComboBox, "Rendu");
        menu.value().expect("the menu shows the mode")
    };
    let over = pos2(695.0, 397.0);
    for label in ["Solide", "Fil de fer", "Rendu"] {
        let before = shown(&window);
        window.hover_at(over);
        for key in [Key::Num1, Key::Num2, Key::Num3] {
            press(&mut window, Modifiers::NONE, key);
            assert_eq!(shown(&window), before);
        }
        press(&mut window, Modifiers::NONE, Key::Z);
        window.run_steps(2);
        let line = window.get_all_by_label(label).last();
        line.expect("the menu has it").click();
        window.run_steps(3);
        assert_eq!(shown(&window), label);
    }
    no_message(&window);
}

/// A wheel, and fingers that slide or get closer, still look from the front.
#[test]
fn two_fingers_turn_around_the_scene() {
    let mut window = open();
    look_from_the_front(&mut window);
    let scroll = |window: &mut Window, unit, modifiers| {
        window.hover_at(pos2(695.0, 397.0));
        let wheel = Event::MouseWheel {
            unit,
            delta: Vec2::new(12.0, 6.0),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Unknown,
            modifiers,
        };
        window.event_modifiers(wheel, modifiers);
        window.run_steps(3);
    };
    scroll(&mut window, MouseWheelUnit::Line, Modifiers::NONE);
    scroll(&mut window, MouseWheelUnit::Point, Modifiers::SHIFT);
    scroll(&mut window, MouseWheelUnit::Point, Modifiers::COMMAND);
    assert_eq!(camera(&mut window), Camera::Side("De face"));
    scroll(&mut window, MouseWheelUnit::Point, Modifiers::NONE);
    assert_eq!(camera(&mut window), Camera::Flat);
    no_message(&window);
}

#[test]
fn a_drag_with_alt_turns_around_the_scene() {
    let mut window = open();
    look_from_the_front(&mut window);
    let start = pos2(695.0, 397.0);
    window.hover_at(start);
    let press = Event::PointerButton {
        pos: start,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::ALT,
    };
    window.event_modifiers(press, Modifiers::ALT);
    window.run_steps(1);
    for step in 1..6 {
        let moved = Event::PointerMoved(start + Vec2::new(step as f32 * 10.0, 0.0));
        window.event_modifiers(moved, Modifiers::ALT);
        window.run_steps(1);
    }
    assert_eq!(camera(&mut window), Camera::Flat);
}

/// From the front, X goes to the right.
#[test]
fn the_axes_in_the_corner_turn_the_view() {
    let mut window = open();
    let axes = |window: &Window| {
        let axes = window.get_by_role_and_label(Role::Button, "Tourner la vue");
        axes.rect().center()
    };
    look_from_the_front(&mut window);
    let end = axes(&window) + Vec2::new(22.0, 0.0);
    click_at(&mut window, end);
    assert_eq!(camera(&mut window), Camera::Side("De droite"));
    let start = axes(&window);
    window.hover_at(start);
    window.drag_at(start);
    window.run_steps(1);
    window.hover_at(start + Vec2::new(30.0, 10.0));
    window.run_steps(1);
    window.drop_at(start + Vec2::new(30.0, 10.0));
    window.run_steps(1);
    assert_eq!(camera(&mut window), Camera::Flat);
    no_message(&window);
}

#[test]
fn moving_the_view_leaves_the_camera_of_the_game() {
    let mut window = open();
    let place = |window: &Window| {
        let world = window.state().world();
        *world.get::<Transform>(find(world, "Camera")).unwrap()
    };
    let before = place(&window);
    open_view_menu(&mut window);
    window.get_by_label("Caméra du jeu").click();
    window.hover_at(pos2(695.0, 397.0));
    window.run_steps(3);
    assert_eq!(camera(&mut window), Camera::Game);
    window.event(Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: Vec2::new(0.0, 1.0),
        phase: TouchPhase::Move,
        source: MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    });
    window.run_steps(3);
    assert_eq!(camera(&mut window), Camera::Free);
    assert_eq!(place(&window), before);
    no_message(&window);
}

/// The box is far from what the camera of the game sees.
#[test]
fn looking_at_an_object_leaves_the_camera_of_the_game() {
    let mut window = open();
    let cube = add_box(&mut window, Material::default(), Vec3::new(30.0, 0.0, 30.0));
    for entry in ["Cadrer la sélection", "Tout cadrer"] {
        window.state_mut().selection().select_all([cube]);
        window.run_steps(1);
        for entry in ["Caméra du jeu", entry] {
            open_view_menu(&mut window);
            window.get_by_label(entry).click();
            window.run_steps(3);
        }
        assert_eq!(camera(&mut window), Camera::Free, "{entry}");
    }
    open_view_menu(&mut window);
    click(&mut window, "Cadrer la sélection");
    window.state_mut().selection().select_all([]);
    click_at(&mut window, pos2(695.0, 397.0));
    assert_eq!(window.state_mut().selection().main(), Some(cube));
    no_message(&window);
}

/// Adds a box of two meters. Returns its entity.
///
/// # Arguments
///
/// * `window` - The window.
/// * `material` - What it is made of.
/// * `place` - Where it is.
fn add_box(window: &mut Window, material: Material, place: Vec3) -> Entity {
    const NAME: &str = "test box";
    let world = window.state_mut().world_mut();
    let mut assets = world.resource_mut::<Assets>().unwrap();
    assets.insert(NAME, Mesh::cuboid(Vec3::splat(2.0)));
    assets.insert(NAME, material);
    drop(assets);
    let mesh = MeshInstance {
        mesh: NAME.to_owned(),
        material: NAME.to_owned(),
    };
    let added = world.spawn((mesh, Transform::at(place)));
    window.run_steps(3);
    added.unwrap()
}

/// Clicks on a list, then on one of its lines, whether it is a button or a box.
///
/// # Arguments
///
/// * `window` - The window.
/// * `list` - What the list is called.
/// * `line` - What the line says.
fn choose_line(window: &mut Window, list: &str, line: &str) {
    window.get_by_role_and_label(Role::ComboBox, list).click();
    window.run_steps(3);
    let lines = window.get_all_by_label(line);
    lines.last().expect("the list has it").click();
    window.run_steps(3);
}

/// The solid shapes hide what is behind glass, and the lit scene shows it.
#[test]
fn the_grid_is_behind_glass_that_is_drawn_solid() {
    const INSIDE: [u32; 4] = [665, 367, 60, 60];
    const VIEW: [u32; 4] = [270, 170, 780, 490];
    let _alone = use_gpu_alone();
    for gpu in render_testing::all() {
        let mut window = open_with_gpu(gpu);
        let world = window.state_mut().world_mut();
        let crates = find(world, "Crates");
        world.despawn(crates);
        let glass = Material {
            opacity: 0.3,
            transparency: Transparency::Blended,
            ..Material::default()
        };
        add_box(&mut window, glass, Vec3::ZERO);
        for (mode, is_seen) in [("Rendu", true), ("Solide", false)] {
            choose_line(&mut window, "Rendu", mode);
            let [with, without] = [(); 2].map(|()| {
                window.hover_at(pos2(695.0, 5.0));
                window.run_steps(3);
                let image = picture(&mut window, gpu);
                choose_line(&mut window, "Affichage", "Grille");
                press(&mut window, Modifiers::NONE, Key::Escape);
                [VIEW, INSIDE].map(|part| crop(&image, part))
            });
            assert!(with[0] != without[0], "the grid is there");
            assert_eq!(with[1] != without[1], is_seen, "{mode}");
        }
        no_message(&window);
    }
}

/// How the scene is seen.
#[derive(Debug, PartialEq)]
enum Camera {
    Game,
    Side(&'static str),
    /// Without perspective, from anywhere.
    Flat,
    Free,
}

/// The camera that the view shows, as its menu tells.
///
/// # Arguments
///
/// * `window` - The window.
fn camera(window: &mut Window) -> Camera {
    const SIDES: [&str; 6] = [
        "De face",
        "De dos",
        "De droite",
        "De gauche",
        "De dessus",
        "De dessous",
    ];
    open_view_menu(window);
    let is_on = |window: &Window, line: &str| {
        let line = window.get_by_label(line);
        line.accesskit_node().toggled() == Some(Toggled::True)
    };
    let (is_game, is_flat) = (
        is_on(window, "Caméra du jeu"),
        is_on(window, "Sans perspective"),
    );
    let sides = window.get_by_role_and_label(Role::Button, "Regarder");
    window.hover_at(sides.rect().center());
    window.run_steps(20);
    let side = SIDES.into_iter().find(|side| is_on(window, side));
    for _ in 0..2 {
        press(window, Modifiers::NONE, Key::Escape);
    }
    match (is_game, side) {
        (true, _) => Camera::Game,
        (false, Some(side)) => Camera::Side(side),
        (false, None) if is_flat => Camera::Flat,
        (false, None) => Camera::Free,
    }
}

/// Opens the menu of where the scene is seen from.
///
/// # Arguments
///
/// * `window` - The window.
fn open_view_menu(window: &mut Window) {
    window.get_by_role_and_label(Role::Button, "Vue").click();
    window.run_steps(3);
}

/// Looks at the scene from the front, with the numeric keypad.
///
/// # Arguments
///
/// * `window` - The window.
fn look_from_the_front(window: &mut Window) {
    window.hover_at(pos2(695.0, 397.0));
    press_keypad(window, Modifiers::NONE, KeypadKey::Digit(1));
    assert_eq!(camera(window), Camera::Side("De face"));
}

/// The crates are still in the middle, and can be selected there.
#[test]
fn the_scene_is_seen_from_a_side() {
    let mut window = open();
    look_from_the_front(&mut window);
    click_at(&mut window, pos2(695.0, 397.0));
    assert!(window.state_mut().selection().main().is_some());

    no_message(&window);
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
    let read = |window: &Window| light_of(window, lamp);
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

#[test]
fn nothing_stays_in_english() {
    let mut window = open();
    click(&mut window, "Lamp");
    let world = window.state().world();
    let names: Vec<_> = {
        let names = world.query::<&Name>();
        names.iter().map(|name| name.0.clone()).collect()
    };
    for tab in ["Statistiques", "Fichiers importés", "Messages", "Assets"] {
        window.get_by_role_and_label(Role::Tab, tab).click();
        window.run_steps(3);
        for node in window.root().children_recursive() {
            let node = node.accesskit_node();
            for text in [node.label(), node.value()].into_iter().flatten() {
                let is_name = names.contains(&text);
                assert!(is_name || tr(&text) == text, "`{text}` in {tab}");
            }
        }
    }
}
