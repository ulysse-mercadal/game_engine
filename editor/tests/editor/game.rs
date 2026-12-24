//! The game, started from the editor.

use crate::window::*;
use editor_api::egui::accesskit::Role;
use editor_api::egui::{Key, Modifiers, ViewportCommand, ViewportEvent, ViewportId};
use egui_kittest::kittest::{NodeT, Queryable};
use engine_api::ecs::{Access, Entity, FnSystem, Phase, Resource, SystemConfig, SystemContext};
use engine_api::{LogicPlugin, LogicRegistrar, Manifest};
use scene_types::{Name, Transform};

/// Lifts the lamp by 1 and adds an object each frame, and removes the ground.
struct TestGame;

#[derive(Resource, Clone, Default)]
#[resource(id = "test.frames")]
struct Frames(u32);

impl LogicPlugin for TestGame {
    fn manifest(&self) -> Manifest {
        Manifest::new("test.game", "1.0.0")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.component::<Name>();
        registrar.component::<Transform>();
        registrar.game_resource(Frames::default());
        let access = Access::new()
            .query::<(Entity, &Name, &mut Transform)>()
            .write_resource::<Frames>();
        let system = SystemConfig::new(FnSystem::new("test.game", access, play));
        registrar.system(Phase::Update, system.only_in_game());
    }
}

fn play(ctx: &mut SystemContext<'_>) {
    ctx.resource_mut::<Frames>().expect("it is declared").0 += 1;
    let mut objects = ctx.query::<(Entity, &Name, &mut Transform)>();
    for (entity, name, mut transform) in objects.iter_mut() {
        match &*name.0 {
            "Lamp" => transform.translation.y += 1.0,
            "Ground" => ctx.deferred().despawn(entity),
            _ => {}
        }
    }
    ctx.deferred().spawn(Name("Spark".to_owned()));
}

fn open_game() -> Window {
    let mut editor = editor(&project());
    let installed = editor.install(vec![Box::new(TestGame)], Vec::new());
    installed.expect("the plugin starts");
    window(editor)
}

fn height(window: &Window) -> f32 {
    let world = window.state().world();
    let lamp = world.get::<Transform>(find(world, "Lamp"));
    lamp.expect("it has a place").translation.y
}

fn frames(window: &Window) -> u32 {
    window.state().world().resource::<Frames>().unwrap().0
}

fn has(window: &Window, name: &str) -> bool {
    let names = window.state().world().query::<&Name>();
    names.iter().any(|other| other.0 == name)
}

fn is_enabled(window: &Window, button: &str) -> bool {
    let button = window.get_by_role_and_label(Role::Button, button);
    !button.accesskit_node().is_disabled()
}

#[test]
fn the_scene_comes_back_once_the_game_is_stopped() {
    let mut window = open_game();
    let before = window.state_mut().world_mut().save_scene().unwrap();
    assert_eq!(frames(&window), 0);
    assert!(!is_enabled(&window, "Pause"));

    click(&mut window, "Lancer");
    assert!(frames(&window) > 0);
    assert!(has(&window, "Spark") && !has(&window, "Ground"));
    click(&mut window, "Arrêter");
    assert_eq!(frames(&window), 0);
    assert_eq!(window.state_mut().world_mut().save_scene().unwrap(), before);
    no_message(&window);
}

#[test]
fn a_paused_game_runs_one_frame_at_a_time() {
    let mut window = open_game();
    click(&mut window, "Lancer");
    click(&mut window, "Pause");
    let paused = frames(&window);
    window.run_steps(3);
    assert_eq!(frames(&window), paused);
    click(&mut window, "Image suivante");
    assert_eq!(frames(&window), paused + 1);
    click(&mut window, "Reprendre");
    assert!(frames(&window) > paused + 1);
}

#[test]
fn changes_made_during_the_game_are_not_kept() {
    let mut window = open_game();
    click(&mut window, "Lamp");
    write(&mut window, "Nom", "Moon");
    // The name is still being written.
    click(&mut window, "Lancer");
    click(&mut window, "Pause");
    assert!(has(&window, "Moon"));
    write(&mut window, "Nom", "Sun");
    press(&mut window, Modifiers::NONE, Key::Enter);
    assert!(has(&window, "Sun"));
    undo(&mut window);
    assert!(has(&window, "Moon"));
    assert!(!is_enabled(&window, "Enregistrer la scène"));

    click(&mut window, "Arrêter");
    assert!(has(&window, "Moon"));
    assert!(is_enabled(&window, "Enregistrer la scène"));
    undo(&mut window);
    assert!(has(&window, "Lamp"));
}

#[test]
fn a_deleted_object_still_comes_back_after_a_game() {
    let mut window = open_game();
    let start = height(&window);
    click(&mut window, "Lamp");
    press(&mut window, Modifiers::NONE, Key::Delete);
    assert!(!has(&window, "Lamp"));
    click(&mut window, "Lancer");
    click(&mut window, "Arrêter");
    undo(&mut window);
    assert_eq!(height(&window), start);
    no_message(&window);
}

#[test]
fn the_game_stops_before_its_scene_is_left() {
    let mut window = open_game();
    click(&mut window, "Lamp");
    press(&mut window, Modifiers::NONE, Key::Delete);
    click(&mut window, "Lancer");
    let viewport = window.input_mut().viewports.entry(ViewportId::ROOT);
    viewport.or_default().events.push(ViewportEvent::Close);
    window.step();
    let commands = &window.output().viewport_output[&ViewportId::ROOT].commands;
    assert!(commands.contains(&ViewportCommand::CancelClose));
    window.run_steps(2);
    assert!(!has(&window, "Spark"));
    window.get_by_role_and_label(Role::Button, "Lancer");
}
