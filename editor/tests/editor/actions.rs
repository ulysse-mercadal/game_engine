//! What a plugin can do with its actions, and what the editor does with them.

use crate::assistant::{Asked, Session, text};
use crate::scenes::Copy;
use crate::window::*;
use bevy_reflect::Reflect;
use editor_api::egui::{
    Event, Id, Key, Modifiers, PointerButton, Pos2, Ui, ViewportEvent, ViewportId,
};
use editor_api::ui_kit::Icon;
use editor_api::{
    Action, ActionContext, ActionError, ActionKind, ActionLook, ActionSettings, ComponentLook,
    EditorPlugin, EditorRegistrar, FieldLook, Panel, PanelContext, Place, Prepared, Request,
    WorldView,
};
use egui_kittest::kittest::Queryable;
use engine_api::ecs::{Component, ComponentDescriptor, Resource, World};
use engine_api::{Command, CommandError, Manifest, SetComponent, Spawn, Task};
use scene_types::{Name, Transform};
use serde_json::json;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

struct Tools;

impl EditorPlugin for Tools {
    fn manifest(&self) -> Manifest {
        Manifest::new("test.tools", "1.0.0")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        let height = FieldLook::new("height", "Height").limits(0.0, 10.0);
        let color = FieldLook::new("color", "Color").choices(colors);
        registrar.action(ActionLook::<Lift>::new("Lift").field(height).field(color));
        registrar.action(ActionLook::<Count>::new("Count"));
        registrar.action(ActionLook::<Build>::new("Build"));
        registrar.action(ActionLook::<Leave>::new("Leave"));
        registrar.action(ActionLook::<Dig>::new("Dig"));
        registrar.action(ActionLook::<Broken>::new("Broken"));
        registrar.action(ActionLook::<Flatten>::new("Flatten"));
        registrar.panel("test.lift", Place::Bottom, Lifter);
    }
}

fn colors(_: WorldView, _: &serde_json::Value) -> Vec<(String, String)> {
    ["red", "blue"]
        .map(|it| (it.to_owned(), it.to_owned()))
        .into()
}

/// Lifts the lamp from where it is.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "test.lift")]
struct Lift {
    /// How far.
    height: f32,
    /// Of nothing.
    color: String,
}

impl Action for Lift {
    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let lamp = ctx.object(None)?;
        let mut place = *ctx.world.get::<Transform>(lamp).expect("it has a place");
        place.translation.y += self.height;
        ctx.commands.run("Lift", SetComponent::new(lamp, &place));
        Ok(())
    }
}

/// Asks for a change that cannot be made.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "test.flatten")]
struct Flatten {}

impl Action for Flatten {
    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        ctx.commands.run("Flatten", Flat);
        Ok(())
    }
}

/// A change that always fails.
struct Flat;

impl Command for Flat {
    fn apply(self: Box<Self>, _: &mut World) -> Result<Box<dyn Command>, CommandError> {
        Err(CommandError::new("the object is flat"))
    }
}

/// Counts the objects.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "test.count")]
struct Count {}

impl Action for Count {
    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        ctx.answer = json!({ "objects": ctx.world.query::<&Name>().iter().count() });
        Ok(())
    }
}

/// Builds something.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "test.build")]
struct Build {
    /// What to build.
    kind: String,
    /// The settings of this kind.
    settings: ActionSettings,
}

impl Action for Build {
    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let name = format!("{} {}", self.kind, self.settings.0);
        ctx.commands
            .run("Build", Spawn::default().with(&Name(name)));
        Ok(())
    }

    fn kinds(_: &ActionContext) -> Vec<ActionKind> {
        let radius = FieldLook::new("radius", "Radius").at_least(0.0);
        let look = ComponentLook::new(Tower::ID, Icon::Material).field(radius);
        vec![
            ActionKind {
                label: "Tower",
                settings: ComponentDescriptor::of::<Tower>(),
                look: Some(look),
            },
            ActionKind {
                label: "Wall",
                settings: ComponentDescriptor::of::<Wall>(),
                look: None,
            },
        ]
    }
}

/// A round one.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "test.tower")]
struct Tower {
    /// In meters.
    radius: f32,
}

/// A long one.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "test.wall")]
struct Wall {
    /// In meters.
    length: f32,
}

/// Opens another scene.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "test.leave")]
struct Leave {
    /// The one to open.
    scene: String,
}

impl Action for Leave {
    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        ctx.commands.open_scene(self.scene);
        Ok(())
    }
}

/// Lowers the lamp by a meter, once what it needs is computed.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "test.dig")]
struct Dig {
    /// What the computation waits for, see [`open_gate`].
    gate: String,
}

/// What [`Dig`] computes.
#[derive(Resource, Default)]
#[resource(id = "test.dug")]
struct Dug(f32);

/// Those that are open.
static GATES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Lets a [`Dig`] end.
///
/// # Arguments
///
/// * `gate` - The one that it waits for.
fn open_gate(gate: &str) {
    GATES.lock().unwrap().push(gate.to_owned());
}

/// Whether a [`Dig`] can end.
///
/// # Arguments
///
/// * `gate` - The one that it waits for.
fn is_open(gate: &str) -> bool {
    GATES.lock().unwrap().iter().any(|it| it == gate)
}

impl Action for Dig {
    fn prepare(&self, ctx: &ActionContext) -> Option<Task<Prepared>> {
        let gate = self.gate.clone();
        Some(ctx.tasks.start(move || -> Prepared {
            assert_ne!(gate, "broken", "the ground is too hard");
            while !is_open(&gate) {
                thread::sleep(Duration::from_millis(1));
            }
            Box::new(|session| session.insert(Dug(1.0)))
        }))
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let dug = ctx.session.remove::<Dug>();
        let dug = dug.ok_or_else(|| ActionError::new("nothing is prepared"))?;
        let lamp = ctx.object(None)?;
        let mut place = *ctx.world.get::<Transform>(lamp).expect("it has a place");
        place.translation.y -= dug.0;
        ctx.commands.run("Dig", SetComponent::new(lamp, &place));
        Ok(())
    }
}

/// Always panics.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "test.broken")]
struct Broken {}

impl Action for Broken {
    fn run(self, _: &mut ActionContext) -> Result<(), ActionError> {
        Ok(())
    }

    fn kinds(_: &ActionContext) -> Vec<ActionKind> {
        panic!("it is broken")
    }
}

/// A button that lifts the lamp while it is held, and one that only shows it.
struct Lifter;

impl Panel for Lifter {
    fn title(&self) -> &str {
        "Lifter"
    }

    fn icon(&self) -> Icon {
        Icon::Plugin
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let lift = Lift {
            height: 1.0,
            color: String::new(),
        };
        if ui.button("Hold to lift").is_pointer_button_down_on() {
            ctx.commands.act_during(Id::unique("test.lift"), &lift);
        }
        let shown = ui.button("Hold to see");
        if shown.is_pointer_button_down_on() {
            ctx.commands.preview_act(&lift);
        }
        if ui.button("Dig and lift").clicked() {
            let gate = "panel".to_owned();
            ctx.commands.act(&Dig { gate });
            ctx.commands.act(&lift);
        }
        if ui.button("Lift once ready").clicked() {
            ctx.commands.act_late(&lift);
        }
        if ui.button("Dig with care").clicked() {
            let gate = "care".to_owned();
            ctx.commands.act(&Dig { gate });
        }
        let is_released = ui.input(|input| input.pointer.any_released());
        if is_released && shown.contains_pointer() {
            ctx.commands.act(&lift);
        }
    }
}

fn open_with_tools() -> (Copy, Window) {
    let project = Copy::new();
    let mut editor = editor(&project.project());
    let installed = editor.install(Vec::new(), vec![Box::new(Tools)]);
    installed.expect("the plugin starts");
    let mut window = window(editor);
    let lamp = find(window.state().world(), "Lamp");
    window.state_mut().selection().select(lamp);
    window.run_steps(2);
    open_tab(&mut window, "Lifter");
    (project, window)
}

/// How high the lamp is.
///
/// # Arguments
///
/// * `window` - The window of the editor.
fn height(window: &Window) -> f32 {
    let world = window.state().world();
    let place = world.get::<Transform>(find(world, "Lamp"));
    place.expect("it has a place").translation.y
}

/// Holds the mouse on a button. Returns where it is.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `label` - What is written on the button.
fn hold(window: &mut Window, label: &str) -> Pos2 {
    let center = window.get_by_label(label).rect().center();
    window.hover_at(center);
    window.run_steps(1);
    window.drag_at(center);
    window.run_steps(4);
    center
}

/// What an AI sends to run a single action.
///
/// # Arguments
///
/// * `action` - Its id.
/// * `settings` - Its settings.
fn run_one(action: &str, settings: serde_json::Value) -> serde_json::Value {
    json!({ "label": "Essai", "actions": [{ "action": action, "settings": settings }] })
}

#[test]
fn a_gesture_is_undone_at_once() {
    let (_project, mut window) = open_with_tools();
    let before = height(&window);
    let place = hold(&mut window, "Hold to lift");
    assert!(height(&window) > before + 1.5, "{}", height(&window));
    window.drop_at(place);
    window.run_steps(2);
    undo(&mut window);
    assert_eq!(height(&window), before);
}

#[test]
fn what_is_only_shown_does_not_add_up_nor_stay() {
    let (_project, mut window) = open_with_tools();
    let before = height(&window);
    let place = hold(&mut window, "Hold to see");
    assert_eq!(height(&window), before + 1.0);
    window.drop_at(place);
    window.run_steps(3);
    assert_eq!(height(&window), before + 1.0);
    undo(&mut window);
    assert_eq!(height(&window), before);
}

#[test]
fn a_change_that_fails_says_why_in_the_language_of_the_user() {
    let (project, window) = open_with_tools();
    let mut session = Session::of(project, window);
    let why = session.refused("run_actions", run_one("test.flatten", json!({})));
    assert!(why.contains("l'objet est aplati"), "{why}");
}

#[test]
fn an_action_answers_and_has_kinds() {
    let (project, window) = open_with_tools();
    let mut session = Session::of(project, window);
    let found = session.get("run_actions", run_one("test.count", json!({})));
    assert!(found.contains("\"objects\":"), "{found}");

    let read = json!({ "actions": [{ "action": "test.build", "kind": "test.tower" }] });
    let read = session.get("describe_actions", read);
    let read: serde_json::Value = serde_json::from_str(&read).unwrap();
    let radius = &read[0]["kind"]["settings"]["radius"];
    assert_eq!(radius["limits"], json!([0.0, null]));
    assert_eq!(radius["about"], "In meters.");

    let tower = |settings| json!({ "kind": "test.tower", "settings": settings });
    session.get(
        "run_actions",
        run_one("test.build", tower(json!({ "radius": 2.0 }))),
    );
    for (settings, expected) in [
        (json!({ "kind": "test.moon" }), "test.moon"),
        (tower(json!({ "length": 2.0 })), "no field `length`"),
        (tower(json!({ "radius": -2.0 })), "`radius`"),
        (tower(json!({ "radius": "NaN" })), "`radius`"),
    ] {
        let why = session.refused("run_actions", run_one("test.build", settings));
        assert!(why.contains(expected), "{why}");
    }
}

#[test]
fn settings_that_the_user_could_not_give_are_refused() {
    let (project, window) = open_with_tools();
    let mut session = Session::of(project, window);
    let read = json!({ "actions": [{ "action": "test.lift" }] });
    let read = session.get("describe_actions", read);
    assert!(read.contains("\"blue\""), "{read}");
    session.get(
        "run_actions",
        run_one("test.lift", json!({ "color": "red" })),
    );
    for settings in [
        json!({ "height": 11.0 }),
        json!({ "height": -1.0 }),
        json!({ "height": "inf" }),
        json!({ "height": 1e300 }),
        json!({ "color": "green" }),
    ] {
        session.refused("run_actions", run_one("test.lift", settings));
    }
    let move_away = json!({ "name": "$5" });
    session.get("run_actions", run_one("scene.rename", move_away));
    find(session.window.state().world(), "$5");
}

#[test]
fn an_action_that_opens_a_scene_leaves_a_history_that_works() {
    let (project, window) = open_with_tools();
    let mut session = Session::of(project, window);
    let scene = session.window.state().world().entity_count();
    let leave = json!([
        { "action": "test.leave", "settings": { "scene": "scenes/empty.scene" } },
        { "action": "test.count" },
    ]);
    session.get("new_scene", json!({}));
    session.get(
        "run_actions",
        json!({ "label": "Ailleurs", "actions": leave }),
    );
    session.window.run_steps(3);
    session.get(
        "run_actions",
        run_one("scene.add_entity", json!({ "name": "New" })),
    );
    find(session.window.state().world(), "New");
    undo(&mut session.window);
    let world = session.window.state().world();
    assert!(world.query::<&Name>().iter().all(|name| name.0 != "New"));
    assert!(scene > 0);
}

#[test]
fn an_action_whose_code_panics_does_not_stop_the_search() {
    let (project, window) = open_with_tools();
    let mut session = Session::of(project, window);
    let found = session.get("search_actions", json!({}));
    assert!(
        found.contains("test.lift") && !found.contains("test.broken"),
        "{found}"
    );
    let why = session.refused("run_actions", run_one("test.broken", json!({})));
    assert!(why.contains("test.broken"), "{why}");
}

/// An AI that lifts the lamp, digs, then lifts it again. Returns what it waits for, once it digs.
///
/// # Arguments
///
/// * `session` - The AI.
/// * `gate` - What the second action waits for.
fn begin_to_dig(session: &mut Session, gate: &str) -> Asked {
    session.window.state_mut().set_patience(Duration::ZERO);
    let before = height(&session.window);
    let actions = json!([
        { "action": "test.lift", "settings": { "height": 5.0 } },
        { "action": "test.dig", "settings": { "gate": gate } },
        { "action": "test.lift", "settings": { "height": 3.0 } },
    ]);
    let asked = session.begin(
        "run_actions",
        json!({ "label": "Creuser", "actions": actions }),
    );
    while height(&session.window) == before {
        session.window.run_steps(1);
        thread::sleep(Duration::from_millis(1));
    }
    session.window.run_steps(5);
    assert!(session.window.state().is_running_actions());
    asked
}

#[test]
fn a_slow_action_does_not_stop_the_window() {
    let (project, window) = open_with_tools();
    let mut session = Session::of(project, window);
    let before = height(&session.window);
    let asked = begin_to_dig(&mut session, "slow");

    let editor = session.window.state_mut();
    let count = editor.world().entity_count();
    editor.run(Request {
        label: "New".to_owned(),
        gesture: None,
        command: Box::new(Spawn::default()),
    });
    assert_eq!(editor.world().entity_count(), count);
    let waits = |text: &str| text.contains("Attendez la fin de « Creuser (IA) »");
    assert!(editor.messages().iter().any(|it| waits(&it.text)));
    editor.selection().clear();

    open_gate("slow");
    let reply = session.finish(asked);
    assert!(!reply.is_error, "{}", text(&reply));
    assert!(!session.window.state().is_running_actions());
    assert_eq!(height(&session.window), before + 7.0);
    undo(&mut session.window);
    assert_eq!(height(&session.window), before);
}

#[test]
fn the_user_stops_what_an_ai_does() {
    let (project, window) = open_with_tools();
    let mut session = Session::of(project, window);
    let before = height(&session.window);
    let asked = begin_to_dig(&mut session, "stopped");
    undo(&mut session.window);
    assert_eq!(height(&session.window), before);
    let reply = session.finish(asked);
    assert!(text(&reply).contains("the user stopped it"));
    open_gate("stopped");
    session.window.run_steps(3);
    assert_eq!(height(&session.window), before);
    session.get("run_actions", run_one("test.lift", json!({ "height": 1 })));
    assert_eq!(height(&session.window), before + 1.0);
}

#[test]
fn nothing_stays_of_actions_when_one_cannot_be_prepared() {
    let (project, window) = open_with_tools();
    let mut session = Session::of(project, window);
    let before = height(&session.window);
    let actions = json!([
        { "action": "test.lift", "settings": { "height": 5.0 } },
        { "action": "test.dig", "settings": { "gate": "broken" } },
    ]);
    let why = session.refused("run_actions", json!({ "label": "Non", "actions": actions }));
    assert!(why.contains("action 2, `test.dig`"), "{why}");
    assert!(why.contains("too hard"), "{why}");
    assert_eq!(height(&session.window), before);
}

/// What is selected stays as it is, and so does what a key or a button would change.
#[test]
fn nothing_starts_while_actions_are_run() {
    let (project, window) = open_with_tools();
    let mut session = Session::of(project, window);
    let before = height(&session.window);
    let lamp = find(session.window.state().world(), "Lamp");
    let asked = begin_to_dig(&mut session, "busy");
    let window = &mut session.window;
    let waits = |window: &Window| {
        let messages = window.state().messages().iter();
        let texts = messages.filter(|it| it.text.contains("Attendez la fin de"));
        texts.count()
    };

    assert_eq!(waits(window), 0);
    click(window, "Crates");
    press(window, Modifiers::NONE, Key::Delete);
    let lift = window.get_by_label("Dig and lift").rect().center();
    click_at(window, lift);
    let place = hold(window, "Hold to lift");
    assert_eq!(height(window), before + 5.0);
    window.drop_at(place);
    window.run_steps(2);
    assert!(waits(window) > 0);

    open_gate("busy");
    let reply = session.finish(asked);
    assert!(!reply.is_error, "{}", text(&reply));
    session.window.run_steps(3);
    assert!(session.window.state().world().is_alive(lamp));
    assert_eq!(session.window.state_mut().selection().main(), Some(lamp));
    assert_eq!(height(&session.window), before + 7.0);
    click(&mut session.window, "Crates");
    assert_ne!(session.window.state_mut().selection().main(), Some(lamp));
}

#[test]
fn an_ai_does_not_use_the_window_during_an_action_of_the_user() {
    let (project, window) = open_with_tools();
    let mut session = Session::of(project, window);
    session.window.state_mut().set_patience(Duration::ZERO);
    let before = height(&session.window);
    click(&mut session.window, "Dig with care");
    for (name, arguments) in [
        ("press_keys", json!({ "keys": ["Delete"] })),
        ("run_actions", run_one("test.lift", json!({ "height": 1 }))),
        ("write_file", json!({ "path": "notes.txt", "content": "" })),
    ] {
        let why = session.refused(name, arguments);
        assert!(
            why.contains("Attendez la fin de") || why.contains("middle"),
            "{why}"
        );
    }
    open_gate("care");
    finish_tasks(&mut session.window);
    assert_eq!(height(&session.window), before - 1.0);
}

/// A click with Alt goes through, since it can move the view.
#[test]
fn only_what_was_ready_late_waits_for_the_end_of_actions() {
    let (project, window) = open_with_tools();
    let mut session = Session::of(project, window);
    let before = height(&session.window);
    let asked = begin_to_dig(&mut session, "late");
    let window = &mut session.window;
    let count = window.state().messages().iter().count();
    for (label, is_refused) in [("Lift once ready", false), ("Dig and lift", true)] {
        let place = window.get_by_label(label).rect().center();
        window.hover_at(place);
        for pressed in [true, false] {
            window.event(Event::PointerButton {
                pos: place,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::ALT,
            });
            window.run_steps(1);
        }
        window.run_steps(2);
        let has_message = window.state().messages().iter().count() > count;
        assert_eq!(has_message, is_refused, "{label}");
    }
    open_gate("late");
    let reply = session.finish(asked);
    assert!(!reply.is_error, "{}", text(&reply));
    finish_tasks(&mut session.window);
    assert_eq!(height(&session.window), before + 7.0 + 1.0);
    undo(&mut session.window);
    assert_eq!(height(&session.window), before + 7.0);
}

/// What the action computes has no end before the one of the test.
#[test]
fn a_game_does_not_wait_for_an_action_that_was_given_up() {
    let (project, window) = open_with_tools();
    let mut session = Session::of(project, window);
    let asked = begin_to_dig(&mut session, "abandoned");
    undo(&mut session.window);
    session.finish(asked);
    session.get("control_game", json!({ "action": "start" }));
    session.get("control_game", json!({ "action": "stop" }));
    open_gate("abandoned");
}

#[test]
fn only_the_first_frame_waits_for_an_action() {
    let (project, window) = open_with_tools();
    let mut session = Session::of(project, window);
    let patience = Duration::from_secs(2);
    session.window.state_mut().set_patience(patience);
    let asked = session.begin(
        "run_actions",
        run_one("test.dig", json!({ "gate": "patient" })),
    );
    while !session.window.state().is_running_actions() {
        session.window.run_steps(1);
    }
    let start = Instant::now();
    session.window.run_steps(5);
    assert!(start.elapsed() < patience);
    open_gate("patient");
    let reply = session.finish(asked);
    assert!(!reply.is_error, "{}", text(&reply));
}

#[test]
fn a_text_with_a_price_is_not_an_answer() {
    let (project, window) = open_with_tools();
    let mut session = Session::of(project, window);
    let rename = json!({ "name": "$5.00" });
    session.get("run_actions", run_one("scene.rename", rename));
    find(session.window.state().world(), "$5.00");
}

#[test]
fn an_ai_opens_scenes_of_the_project_only_and_not_during_a_game() {
    let (project, window) = open_with_tools();
    let outside = Copy::new();
    let mut session = Session::of(project, window);
    let world = session.window.state().world();
    let count = world.entity_count();
    let far = outside.0.path().join("scenes/network.scene");
    for path in ["../other/start.scene", far.to_str().unwrap()] {
        for action in ["asset.open", "test.leave"] {
            let settings = match action {
                "asset.open" => json!({ "path": path }),
                _ => json!({ "scene": path }),
            };
            session.refused("run_actions", run_one(action, settings));
            assert_eq!(session.window.state().world().entity_count(), count);
        }
    }
    session.get("control_game", json!({ "action": "start" }));
    let near = run_one("asset.open", json!({ "path": "scenes/network.scene" }));
    let why = session.refused("run_actions", near.clone());
    assert!(why.contains("stop it first"), "{why}");
    session.get("control_game", json!({ "action": "stop" }));
    session.get("run_actions", near);
    session.window.run_steps(3);
    assert_ne!(session.window.state().world().entity_count(), count);
}

#[test]
fn what_the_user_asks_during_an_action_is_done_after_it() {
    let (_project, mut window) = open_with_tools();
    window.state_mut().set_patience(Duration::ZERO);
    let before = height(&window);
    click(&mut window, "Dig and lift");
    window.run_steps(5);
    assert_eq!(height(&window), before);
    open_gate("panel");
    finish_tasks(&mut window);
    assert_eq!(height(&window), before);
    undo(&mut window);
    assert_eq!(height(&window), before - 1.0);
    undo(&mut window);
    assert_eq!(height(&window), before);
}

/// How many times the user was told to wait.
///
/// # Arguments
///
/// * `window` - The window of the editor.
fn waits(window: &Window) -> usize {
    let messages = window.state().messages().iter();
    let texts = messages.filter(|it| it.text.contains("Attendez la fin de"));
    texts.count()
}

#[test]
fn a_scene_that_actions_change_is_not_saved_elsewhere() {
    let (project, window) = open_with_tools();
    let mut session = Session::of(project, window);
    let asked = begin_to_dig(&mut session, "unsaved");
    click(&mut session.window, "Enregistrer la scène");
    let name = session.window.query_by_label("Nom de la scène");
    assert!(name.is_none(), "a dialog asks for a name");
    assert_eq!(waits(&session.window), 1);
    open_gate("unsaved");
    let reply = session.finish(asked);
    assert!(!reply.is_error, "{}", text(&reply));
}

/// The change that was made before the actions is asked about.
#[test]
fn closing_the_window_gives_up_the_actions() {
    let (project, window) = open_with_tools();
    let mut session = Session::of(project, window);
    session.get("run_actions", run_one("test.lift", json!({ "height": 1 })));
    let before = height(&session.window);
    let asked = begin_to_dig(&mut session, "closing");
    let window = &mut session.window;
    let viewport = window.input_mut().viewports.entry(ViewportId::ROOT);
    viewport.or_default().events.push(ViewportEvent::Close);
    window.step();
    let viewport = window.input_mut().viewports.get_mut(&ViewportId::ROOT);
    viewport.expect("it was just used").events.clear();
    window.run_steps(2);
    let dialog = "Ne pas enregistrer";
    assert!(is_shown(window, dialog));
    press(window, Modifiers::NONE, Key::Escape);
    assert!(!is_shown(window, dialog), "the dialog does not answer");
    assert_eq!(height(window), before);
    let reply = session.finish(asked);
    assert!(text(&reply).contains("the user stopped it"));
    open_gate("closing");
}

#[test]
fn a_dialog_can_be_closed_while_actions_are_run() {
    let (project, window) = open_with_tools();
    let mut session = Session::of(project, window);
    let asked = begin_to_dig(&mut session, "reading");
    let window = &mut session.window;
    click(window, "Aide");
    click(window, "Raccourcis");
    window.run_steps(5);
    assert!(is_shown(window, "Fermer"));
    click(window, "Fermer");
    assert!(!is_shown(window, "Fermer"), "the dialog does not answer");
    assert!(window.state().is_running_actions());
    open_gate("reading");
    let reply = session.finish(asked);
    assert!(!reply.is_error, "{}", text(&reply));
}
