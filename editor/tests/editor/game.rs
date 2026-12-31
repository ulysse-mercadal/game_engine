//! The game, started from the editor.

use crate::window::*;
use editor_api::egui::accesskit::{Role, Toggled};
use editor_api::egui::{
    self, Event, Modifiers, MouseWheelSource, MouseWheelUnit, TouchPhase, ViewportCommand,
    ViewportEvent, ViewportId, pos2,
};
use editor_api::ui_kit::Icon;
use editor_api::{EditorPlugin, EditorRegistrar, GameState, Panel, PanelContext, Place};
use egui_kittest::kittest::{NodeT, Queryable};
use engine_api::ecs::{Access, Entity, FnSystem, Phase, Resource, SystemConfig, SystemContext};
use engine_api::{
    Cursor, Input, Key, LogicPlugin, LogicRegistrar, Manifest, MouseButton, SetComponent,
};
use glam::Vec2;
use scene_types::{Name, Transform};

/// Lifts the lamp by 1 and adds an object each frame, and removes the ground.
struct TestGame;

#[derive(Resource, Clone, Default)]
#[resource(id = "test.frames")]
struct Frames(u32);

/// What the player did since the start.
#[derive(Resource, Clone, Default)]
#[resource(id = "test.played")]
struct Played {
    jumps: u32,
    shots: Vec<Vec2>,
    is_walking: bool,
    scrolled: Vec2,
}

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
        registrar.game_resource(Played::default());
        let access = Access::new()
            .read_resource::<Input>()
            .write_resource::<Cursor>()
            .write_resource::<Played>();
        let system = SystemConfig::new(FnSystem::new("test.input", access, follow_player));
        registrar.system(Phase::Input, system.only_in_game());
    }
}

/// Counts the frames, moves the lamp, removes the ground, and creates an object at each
/// frame.
///
/// # Arguments
///
/// * `ctx` - What a system can use.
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

/// Keeps what the player does, and hides the cursor when they press C.
///
/// # Arguments
///
/// * `ctx` - What a system can use.
fn follow_player(ctx: &mut SystemContext<'_>) {
    let input = ctx.resource::<Input>().expect("it is always there");
    let mut played = ctx.resource_mut::<Played>().expect("it is declared");
    played.is_walking = input.keys.is_held(Key::W);
    played.scrolled += input.mouse.scroll;
    played.jumps += u32::from(input.keys.is_pressed(Key::Space));
    if input.keys.is_pressed(Key::C) {
        let mut cursor = ctx.resource_mut::<Cursor>().expect("it is always there");
        cursor.is_captured = true;
    }
    if input.mouse.buttons.is_pressed(MouseButton::Left) {
        played.shots.extend(input.mouse.position);
    }
}

/// What the game got from the player.
///
/// # Arguments
///
/// * `window` - The window.
fn played(window: &Window) -> Played {
    let played = window.state().world().resource::<Played>();
    played.expect("the plugin runs").clone()
}

fn open_game() -> Window {
    let mut editor = editor(&project());
    let installed = editor.install(vec![Box::new(TestGame)], Vec::new());
    installed.expect("the plugin starts");
    window(editor)
}

/// How high the lamp is.
///
/// # Arguments
///
/// * `window` - The window.
fn height(window: &Window) -> f32 {
    let world = window.state().world();
    let lamp = world.get::<Transform>(find(world, "Lamp"));
    lamp.expect("it has a place").translation.y
}

/// How many frames the game ran.
///
/// # Arguments
///
/// * `window` - The window.
fn frames(window: &Window) -> u32 {
    window.state().world().resource::<Frames>().unwrap().0
}

/// Whether there is an object with a name.
///
/// # Arguments
///
/// * `window` - The window.
/// * `name` - The name.
fn has(window: &Window, name: &str) -> bool {
    let names = window.state().world().query::<&Name>();
    names.iter().any(|other| other.0 == name)
}

/// Whether a button can be used.
///
/// # Arguments
///
/// * `window` - The window.
/// * `button` - What it says.
fn is_enabled(window: &Window, button: &str) -> bool {
    let button = window.get_by_role_and_label(Role::Button, button);
    !button.accesskit_node().is_disabled()
}

#[test]
fn the_scene_comes_back_once_the_game_is_stopped() {
    let mut window = open_game();
    let before = window.state_mut().world_mut().save_scene().unwrap();
    assert_eq!(frames(&window), 0);
    assert!(!is_shown(&window, "Pause"));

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

/// A name that is still being written is kept when the game starts.
#[test]
fn changes_made_during_the_game_are_not_kept() {
    let mut window = open_game();
    click(&mut window, "Lamp");
    write(&mut window, "Nom", "Moon");
    click(&mut window, "Lancer");
    click(&mut window, "Pause");
    assert!(has(&window, "Moon"));
    write(&mut window, "Nom", "Sun");
    press(&mut window, Modifiers::NONE, egui::Key::Enter);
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
    press(&mut window, Modifiers::NONE, egui::Key::Delete);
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
    press(&mut window, Modifiers::NONE, egui::Key::Delete);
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

/// W is also the key of a tool, which does not get it.
///
/// A click in the view gives the keys back to the game.
#[test]
fn keys_are_for_the_game_until_escape() {
    let mut window = open_game();
    click(&mut window, "Lancer");
    window.key_down(egui::Key::W);
    window.key_down(egui::Key::Space);
    window.run_steps(3);
    assert!(played(&window).is_walking);
    assert_eq!(played(&window).jumps, 1);
    let tool = window.get_by_role_and_label(Role::Button, "Déplacer");
    assert_eq!(tool.accesskit_node().toggled(), Some(Toggled::False));

    press(&mut window, Modifiers::NONE, egui::Key::Escape);
    assert!(!played(&window).is_walking);
    press(&mut window, Modifiers::NONE, egui::Key::Space);
    assert_eq!(played(&window).jumps, 1);
    click_at(&mut window, pos2(695.0, 400.0));
    press(&mut window, Modifiers::NONE, egui::Key::Space);
    assert_eq!(played(&window).jumps, 2);
}

#[test]
fn a_click_goes_to_the_game_or_to_the_editor() {
    let mut window = open_game();
    click(&mut window, "Lancer");
    click_at(&mut window, pos2(695.0, 397.0));
    let shots = played(&window).shots;
    assert!(shots[0].abs_diff_eq(Vec2::splat(0.5), 0.01), "{shots:?}");
    click(&mut window, "Lamp");
    assert_eq!(played(&window).shots.len(), 1);
    assert!(!window.state_mut().selection().entities().is_empty());
    press(&mut window, Modifiers::NONE, egui::Key::Space);
    assert_eq!(played(&window).jumps, 0);
}

/// The window counts how far the content moves to the right.
#[test]
fn a_scroll_to_the_right_is_positive_for_the_game() {
    let mut window = open_game();
    click(&mut window, "Lancer");
    window.hover_at(pos2(695.0, 397.0));
    window.event(Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: egui::vec2(-1.0, 1.0),
        phase: TouchPhase::Move,
        source: MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    });
    window.run_steps(3);
    assert_eq!(played(&window).scrolled, Vec2::ONE);
}

#[test]
fn a_captured_cursor_stays_over_the_game() {
    let mut window = open_game();
    click(&mut window, "Lancer");
    let toolbar = Event::PointerMoved(pos2(690.0, 54.0));
    let hold = |window: &Window| {
        let mut events = [toolbar.clone()];
        window.state().hold_cursor(&mut events);
        events
    };
    assert!(hold(&window).contains(&toolbar));
    press(&mut window, Modifiers::NONE, egui::Key::C);
    let [Event::PointerMoved(place)] = hold(&window) else {
        panic!("it is still a movement");
    };
    assert!(place.distance(pos2(695.0, 397.0)) < 5.0, "{place:?}");
    press(&mut window, Modifiers::NONE, egui::Key::Escape);
    assert!(hold(&window).contains(&toolbar));
}

#[test]
fn keys_are_for_the_game_again_after_a_pause() {
    let mut window = open_game();
    click(&mut window, "Lancer");
    window.key_down(egui::Key::W);
    window.run_steps(2);
    assert!(played(&window).is_walking);
    click(&mut window, "Pause");
    click(&mut window, "Reprendre");
    assert!(!played(&window).is_walking);
    press(&mut window, Modifiers::NONE, egui::Key::Space);
    assert_eq!(played(&window).jumps, 1);
}

/// Shows the lamp higher than it is, during the game.
struct Holder;

impl EditorPlugin for Holder {
    fn manifest(&self) -> Manifest {
        Manifest::new("test.holder", "1.0.0")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.panel("test.holder", Place::Bottom, Holder);
    }
}

impl Panel for Holder {
    fn title(&self) -> &str {
        "Holder"
    }

    fn icon(&self) -> Icon {
        Icon::Plugin
    }

    fn ui(&mut self, _: &mut egui::Ui, ctx: &mut PanelContext) {
        if ctx.game == GameState::Stopped {
            return;
        }
        let lamps = ctx.world.query::<(Entity, &Name, &Transform)>();
        let lamp = lamps.iter().find(|(_, name, _)| name.0 == "Lamp");
        let (lamp, _, place) = lamp.expect("the scene has a lamp");
        let mut higher = *place;
        higher.translation.y += 10.0;
        ctx.commands.hold(SetComponent::new(lamp, &higher));
    }
}

#[test]
fn what_is_shown_during_the_game_does_not_stay_after_it() {
    let mut window = open_game();
    let editor = window.state_mut();
    editor.install(Vec::new(), vec![Box::new(Holder)]).unwrap();
    window.run_steps(2);
    let before = height(&window);
    click(&mut window, "Lancer");
    open_tab(&mut window, "Holder");
    assert!(height(&window) > before + 10.0);
    click(&mut window, "Arrêter");
    assert_eq!(height(&window), before);
    no_message(&window);
}
