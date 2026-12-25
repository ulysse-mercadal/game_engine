//! What a plugin can do with its actions, and what the editor does with them.

use crate::assistant::Session;
use crate::scenes::Copy;
use crate::window::*;
use bevy_reflect::Reflect;
use editor_api::egui::{Id, Pos2, Ui};
use editor_api::ui_kit::Icon;
use editor_api::{
    Action, ActionContext, ActionError, ActionKind, ActionLook, ActionSettings, ComponentLook,
    EditorPlugin, EditorRegistrar, FieldLook, Panel, PanelContext, Place, WorldView,
};
use egui_kittest::kittest::Queryable;
use engine_api::ecs::{Component, ComponentDescriptor};
use engine_api::{Manifest, SetComponent, Spawn};
use scene_types::{Name, Transform};
use serde_json::json;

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
        registrar.action(ActionLook::<Broken>::new("Broken"));
        registrar.panel("test.lift", Place::Left, Lifter);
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
