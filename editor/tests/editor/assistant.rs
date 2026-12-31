//! An AI that uses the editor, from the program it speaks with.

use crate::animation::{frames, open_animation};
use crate::scenes::Copy;
use crate::window::*;
use ai_link::{Client, Content, Place, Reply};
use animation_types::Curves;
use edit_mesh_types::{EditableMesh, StoredMesh};
use editor_api::egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2};
use engine_api::ecs::{ChildOf, Entity};
use engine_api::{Assets, Input};
use glam::Vec3;
use scene_types::{Filter, Image, Material, MeshInstance, Transform};
use serde_json::{Value, json};
use skeleton_types::Binding;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tempfile::TempDir;

/// What an AI waits for.
pub type Asked = JoinHandle<(Client, Reply)>;

/// An editor, and an AI that is connected to it.
pub struct Session {
    pub window: Window,
    client: Option<Client>,
    _place: TempDir,
    project: Copy,
}

impl Session {
    /// A session on a copy of the project.
    pub fn new() -> Self {
        let project = Copy::new();
        let window = project.open();
        Self::of(project, window)
    }

    /// The same for an editor that is already open.
    ///
    /// # Arguments
    ///
    /// * `project` - Its project.
    /// * `window` - Its window.
    pub fn of(project: Copy, mut window: Window) -> Self {
        let place = tempfile::tempdir().unwrap();
        let ctx = window.ctx.clone();
        let opened = window.state_mut().allow_ai(&ctx, place.path());
        opened.expect("the computer can listen");
        let client = Client::new(place.path().to_owned());
        *client.name().lock().unwrap() = "Testeur".to_owned();
        Self {
            window,
            client: Some(client),
            _place: place,
            project,
        }
    }

    /// Asks for something, and draws the window until there is an answer.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the tool.
    /// * `arguments` - What it needs.
    fn ask(&mut self, name: &str, arguments: Value) -> Reply {
        let asked = self.begin(name, arguments);
        self.finish(asked)
    }

    /// Asks for something, without waiting for the answer.
    ///
    /// # Arguments
    ///
    /// * `name` - The tool.
    /// * `arguments` - What it gets.
    pub fn begin(&mut self, name: &str, arguments: Value) -> Asked {
        let mut client = self.client.take().expect("one call at a time");
        let call = json!({ "name": name, "arguments": arguments });
        thread::spawn(move || {
            let reply = client.call(&call);
            (client, reply)
        })
    }

    /// Draws the window until there is an answer.
    ///
    /// # Arguments
    ///
    /// * `asked` - What [`begin`](Self::begin) gave.
    pub fn finish(&mut self, asked: Asked) -> Reply {
        let start = Instant::now();
        while !asked.is_finished() {
            assert!(start.elapsed() < Duration::from_secs(30), "it has no end");
            self.window.run_steps(1);
            thread::sleep(Duration::from_millis(1));
        }
        let (client, reply) = asked.join().unwrap();
        self.client = Some(client);
        reply
    }

    /// Asks for something that must work. Returns the text of the answer.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the tool.
    /// * `arguments` - What it needs.
    pub fn get(&mut self, name: &str, arguments: Value) -> String {
        let reply = self.ask(name, arguments);
        assert!(!reply.is_error, "{name}: {}", text(&reply));
        text(&reply)
    }

    /// Asks for something that must fail. Returns why it did.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the tool.
    /// * `arguments` - What it needs.
    pub fn refused(&mut self, name: &str, arguments: Value) -> String {
        let reply = self.ask(name, arguments.clone());
        assert!(reply.is_error, "{name} {arguments}: {}", text(&reply));
        text(&reply)
    }

    /// Clicks on what has this name.
    ///
    /// # Arguments
    ///
    /// * `name` - The name.
    fn click(&mut self, name: &str) {
        let found = self.get("read_window", json!({ "search": name }));
        let line = found
            .lines()
            .find(|line| line.contains(&format!("{name:?}")));
        let line = line.unwrap_or_else(|| panic!("no {name:?} in {found}"));
        let element = line.split(' ').next().unwrap();
        self.get("click", json!({ "target": { "element": element } }));
    }
}

/// The text of an answer, with the type of the images.
///
/// # Arguments
///
/// * `reply` - The answer.
pub fn text(reply: &Reply) -> String {
    let texts = reply.content.iter().map(|content| match content {
        Content::Text { text } => &**text,
        Content::Image { mime_type, .. } => mime_type,
    });
    texts.collect::<Vec<_>>().join("\n")
}

#[test]
fn an_ai_builds_a_scene_that_can_be_undone() {
    let mut session = Session::new();
    let known = session.get("list_components", json!({ "search": "point" }));
    assert!(known.contains("light.point"), "{known}");
    let changes = json!([
        { "do": "create", "key": "house", "name": "House", "components": { "scene.transform": {} } },
        {
            "do": "create", "key": "lamp", "name": "Night", "parent": "house",
            "components": { "scene.transform": {}, "light.point": {} },
        },
        { "do": "set", "object": "lamp", "component": "light.point", "value": { "range": 7.5 } },
        { "do": "duplicate", "object": "house" },
    ]);
    let count = session.window.state().world().entity_count();
    let changed = json!({ "label": "Ajouter une maison", "changes": changes });
    let answer = session.get("change_scene", changed);
    assert!(
        answer.contains("house: ") && answer.contains("change 4: "),
        "{answer}"
    );
    let world = session.window.state().world();
    assert_eq!(world.entity_count(), count + 4);
    let line = answer.lines().find_map(|line| line.strip_prefix("lamp: "));
    let lamp = line.unwrap().to_owned();
    let read = session.get("read_objects", json!({ "objects": [lamp] }));
    let read: Value = serde_json::from_str(&read).unwrap();
    assert_eq!(read[&lamp]["light.point"]["range"], 7.5);
    let listed = session.get("list_objects", json!({}));
    assert!(listed.contains(&format!("  {lamp} \"Night\"")), "{listed}");

    undo(&mut session.window);
    assert_eq!(session.window.state().world().entity_count(), count);
}

#[test]
fn a_change_that_fails_leaves_the_scene_as_it_was() {
    let mut session = Session::new();
    let count = session.window.state().world().entity_count();
    for wrong in [
        json!({ "do": "delete", "object": "999v1" }),
        json!({ "do": "set", "object": "new", "component": "no.such", "value": {} }),
        json!({ "do": "set", "object": "new", "component": "light.point", "value": { "range": "far" } }),
        json!({ "do": "move", "object": "new", "parent": "new" }),
        json!({ "do": "create", "components": { "scene.transform": { "position": [1, 2, 3] } } }),
    ] {
        let changes = json!([{ "do": "create", "key": "new" }, wrong]);
        let changed = json!({ "label": "Essai", "changes": changes });
        let why = session.refused("change_scene", changed);
        assert!(why.contains("change 2"), "{why}");
        assert_eq!(session.window.state().world().entity_count(), count);
    }
    assert!(
        session
            .get("describe_editor", json!({}))
            .contains("\"has unsaved changes\": false")
    );
}

#[test]
fn an_ai_uses_the_window() {
    let mut session = Session::new();
    session.click("Lamp");
    let lamp = find(session.window.state().world(), "Lamp");
    assert_eq!(session.window.state_mut().selection().main(), Some(lamp));
    let keys = json!({ "keys": ["D"], "modifiers": ["control"] });
    let count = session.window.state().world().entity_count();
    session.get("press_keys", keys);
    assert_eq!(session.window.state().world().entity_count(), count + 1);
    session.get("use_menu", json!({ "item": "undo" }));
    assert_eq!(session.window.state().world().entity_count(), count);

    session.click("Rechercher un objet");
    session.get("type_text", json!({ "text": "cam" }));
    let shown = session.get("read_window", json!({}));
    assert!(
        shown.contains("\"Camera\"") && !shown.contains("\"Sun\""),
        "{shown}"
    );
    session.refused("click", json!({ "target": { "element": "12" } }));
    session.refused("use_menu", json!({ "item": "redo everything" }));
    let corner = json!({ "x": 700, "y": 400 });
    session.refused("scroll", json!({ "target": corner, "lines": 1e30 }));
    session.refused("click", json!({ "target": { "x": -5, "y": 400 } }));
}

/// The button is at the bottom of the properties.
#[test]
fn an_ai_does_not_click_on_what_is_out_of_sight() {
    let mut session = Session::new();
    session.get("change_scene", json!({
        "label": "Essai",
        "changes": [{
            "do": "create",
            "components": { "scene.transform": {}, "light.point": {}, "light.directional": {}, "scene.camera": {} },
        }],
    }));
    let found = session.get("read_window", json!({}));
    let line = found
        .lines()
        .find(|line| line.contains("Ajouter un composant"));
    let line = line.unwrap();
    assert!(line.contains("out of sight"), "{line}");
    let element = line.split(' ').next().unwrap();
    let why = session.refused("click", json!({ "target": { "element": element } }));
    assert!(why.contains("scroll"), "{why}");
    let above = json!({ "x": 1280, "y": 600 });
    session.get("scroll", json!({ "target": above, "lines": -100 }));
    session.get("click", json!({ "target": { "element": element } }));
}

#[test]
fn an_ai_does_not_click_behind_a_dialog() {
    let mut session = Session::new();
    let find = |session: &mut Session| {
        let found = session.get("read_window", json!({ "search": "Lancer" }));
        found.lines().next().unwrap().to_owned()
    };
    assert!(find(&mut session).contains(" at "));
    session.get("use_menu", json!({ "item": "assistant" }));
    let behind = find(&mut session);
    assert!(behind.contains("out of sight"), "{behind}");
}

#[test]
fn an_ai_drags_an_object_below_another() {
    let mut session = Session::new();
    let place = |session: &mut Session, name: &str| {
        let found = session.get("read_window", json!({ "search": name }));
        let line = found
            .lines()
            .find(|line| line.contains(&format!("Button {name:?}")));
        json!({ "element": line.unwrap().split(' ').next().unwrap() })
    };
    let from = place(&mut session, "Lamp");
    let to = place(&mut session, "Camera");
    session.get("drag", json!({ "from": from, "to": to }));
    let world = session.window.state().world();
    let parent = world.get::<ChildOf>(find(world, "Lamp")).map(|link| link.0);
    assert_eq!(parent, Some(find(world, "Camera")));
}

#[test]
fn an_ai_plays_the_game() {
    let mut session = Session::new();
    session.refused("control_game", json!({ "action": "pause" }));
    session.get("control_game", json!({ "action": "start" }));
    let changed = json!({ "label": "Essai", "changes": [{ "do": "create" }] });
    let answer = session.get("change_scene", changed);
    assert!(answer.contains("lost"), "{answer}");
    session.refused("save_scene", json!({}));
    session.get("control_game", json!({ "action": "stop" }));
    let input = session.window.state().world().resource::<Input>().unwrap();
    assert!(!input.keys.is_held(engine_api::Key::W));
}

/// Changes are not lost without a word.
#[test]
fn files_and_scenes_stay_in_the_project() {
    let mut session = Session::new();
    let scene = session.get("read_file", json!({ "path": "scenes/start.scene" }));
    let cave = scene.replace("Lamp", "Torch");
    session.get(
        "write_file",
        json!({ "path": "scenes/cave.scene", "content": cave }),
    );
    let listed = session.get("list_files", json!({ "search": ".scene" }));
    let listed: Vec<_> = listed.lines().collect();
    assert_eq!(
        listed,
        [
            "scenes/cave.scene",
            "scenes/network.scene",
            "scenes/start.scene"
        ]
    );
    let open = json!({ "path": "scenes/cave.scene" });
    session.get("open_scene", open.clone());
    find(session.window.state().world(), "Torch");

    let changed = json!({ "label": "Essai", "changes": [{ "do": "create", "name": "New" }] });
    session.get("change_scene", changed);
    session.refused("open_scene", open);
    let write = json!({ "path": "scenes/cave.scene", "content": "" });
    session.refused("write_file", write);
    session.refused("save_scene", json!({ "path": "scenes/start.scene" }));
    session.get("save_scene", json!({ "path": "scenes/other.scene" }));
    assert!(session.project.read("other.scene").contains("New"));
    assert!(!session.project.read("cave.scene").contains("New"));

    for path in ["../secret", "/etc/hostname", ".git/config"] {
        session.refused("read_file", json!({ "path": path }));
        session.refused("write_file", json!({ "path": path, "content": "" }));
        session.refused("save_scene", json!({ "path": path }));
    }
}

#[test]
fn the_user_decides_who_connects() {
    let mut session = Session::new();
    session.get("describe_editor", json!({}));
    let clients = |window: &Window| {
        let messages = window.state().messages().iter();
        messages
            .map(|message| message.text.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(clients(&session.window), ["Testeur est connecté"]);
    let window = &mut session.window;
    click(window, "Extensions");
    click(window, "Connexion d'une IA…");
    click_box(window, "Autoriser la connexion");
    press(window, Modifiers::NONE, Key::Escape);
    let place = Place::read(session._place.path());
    assert!(place.is_err());
    let why = session.refused("describe_editor", json!({}));
    assert!(why.contains("Connexion d'une IA"), "{why}");
}

/// The words can be in the language of the user too.
#[test]
fn an_ai_finds_an_action_and_learns_its_settings() {
    let mut session = Session::new();
    let found = session.get("search_actions", json!({ "words": "align some objects" }));
    let first = found.lines().next().unwrap();
    assert!(first.starts_with("scene.align \"Align\""), "{found}");
    let found = session.get("search_actions", json!({ "words": "dupliquer" }));
    assert!(found.starts_with("scene.duplicate"), "{found}");
    let all = session.get("search_actions", json!({}));
    assert!(all.contains("scene.add_entity, scene.duplicate"), "{all}");
    let none = session.get("search_actions", json!({ "words": "xylophone" }));
    assert!(none.starts_with("nothing"), "{none}");

    let names = json!({ "actions": [{ "action": "scene.align" }] });
    let read = session.get("describe_actions", names);
    let read: Value = serde_json::from_str(&read).unwrap();
    let axis = &read[0]["settings"]["axis"];
    assert_eq!(axis["choices"], json!(["X", "Y", "Z"]));
    assert_eq!(axis["default"], "X");
    assert!(axis["about"].as_str().unwrap().contains("coordinate"));
    let names = json!({ "actions": [{ "action": "no.such" }] });
    session.refused("describe_actions", names);
}

/// An action without objects is for what the last one selected.
#[test]
fn actions_go_one_after_the_other_and_are_undone_as_one() {
    let mut session = Session::new();
    let count = session.window.state().world().entity_count();
    let actions = json!([
        { "action": "scene.add_entity", "settings": { "name": "House" } },
        { "action": "scene.add_entity", "settings": { "name": "Door", "parent": "$1" } },
        { "action": "scene.duplicate" },
        { "action": "scene.rename", "settings": { "name": "Window" } },
        { "action": "scene.set_parent", "settings": { "objects": ["$2"] } },
    ]);
    let run = json!({ "label": "Une maison", "actions": actions });
    let done = session.get("run_actions", run);
    assert_eq!(done.lines().count(), 5, "{done}");
    let world = session.window.state().world();
    assert_eq!(world.entity_count(), count + 3);
    let [house, door, other] = ["House", "Door", "Window"].map(|name| find(world, name));
    assert!(
        done.contains(&format!("scene.add_entity: done {house:?}")),
        "{done}"
    );
    assert!(world.get::<ChildOf>(door).is_none());
    assert_eq!(world.get::<ChildOf>(other).unwrap().0, house);

    undo(&mut session.window);
    assert_eq!(session.window.state().world().entity_count(), count);
}

#[test]
fn an_action_that_fails_takes_back_those_before() {
    let mut session = Session::new();
    let count = session.window.state().world().entity_count();
    let lamp = find(session.window.state().world(), "Lamp");
    session.window.state_mut().selection().select(lamp);
    session.window.run_steps(2);
    for (action, settings, expected) in [
        (
            "scene.delete",
            json!({ "objects": ["999v1"] }),
            "n'est plus là",
        ),
        (
            "scene.delete",
            json!({ "object": "$1" }),
            "no field `object`",
        ),
        ("scene.delete", json!({ "objects": ["$2"] }), "no action 2"),
        (
            "scene.set_parent",
            json!({ "objects": ["$1"], "parent": "$1" }),
            "sous lui-même",
        ),
        (
            "asset.add",
            json!({ "path": "nowhere.txt" }),
            "ne peut pas devenir",
        ),
        ("scene.align", json!({ "axis": "W" }), "W"),
        ("no.such", json!({}), "no.such"),
    ] {
        let actions = json!([
            { "action": "scene.add_entity" },
            { "action": action, "settings": settings },
        ]);
        let run = json!({ "label": "Essai", "actions": actions });
        let why = session.refused("run_actions", run);
        assert!(
            why.contains("action 2") && why.contains(expected),
            "{action}: {why}"
        );
        assert!(why.contains("Nothing was changed"), "{why}");
        assert_eq!(session.window.state().world().entity_count(), count);
        assert_eq!(session.window.state_mut().selection().main(), Some(lamp));
    }
    let described = session.get("describe_editor", json!({}));
    assert!(described.contains("\"has unsaved changes\": false"));
}

#[test]
fn an_ai_places_objects_and_changes_their_components() {
    let mut session = Session::new();
    let object = session.window.state().world();
    let object = find(object, "Lamp");
    let place = |session: &Session| {
        *session
            .window
            .state()
            .world()
            .get::<Transform>(object)
            .unwrap()
    };
    let before = place(&session);
    let objects = json!([format!("{object:?}")]);
    let values = json!([{ "scale": [1.0, 2.0, 3.0] }]);
    let set = json!({ "objects": objects, "component": "scene.transform", "values": values });
    let actions = json!([
        { "action": "scene.select", "settings": { "objects": objects } },
        { "action": "scene.move", "settings": { "by": [0.0, 1.0, 0.0] } },
        { "action": "component.set", "settings": set },
        { "action": "scene.scale", "settings": { "by": [2.0, 1.0, 1.0] } },
    ]);
    session.get(
        "run_actions",
        json!({ "label": "Plus haut", "actions": actions }),
    );
    let after = place(&session);
    assert_eq!(after.scale, Vec3::new(2.0, 2.0, 3.0));
    assert_eq!(after.rotation, before.rotation);
    assert!((after.translation - before.translation - Vec3::Y).length() < 1e-4);

    let set = json!({ "component": "no.such", "values": [{}] });
    let actions = json!([{ "action": "component.set", "settings": set }]);
    let why = session.refused("run_actions", json!({ "label": "Non", "actions": actions }));
    assert!(why.contains("no.such"), "{why}");
    undo(&mut session.window);
    assert_eq!(place(&session), before);
}

/// Any object of the scene that shows a mesh.
///
/// # Arguments
///
/// * `window` - The window.
pub fn object_with_mesh(window: &Window) -> Entity {
    let meshes = window.state().world().query::<(Entity, &MeshInstance)>();
    meshes.iter().next().expect("the scene has a mesh").0
}

#[test]
fn an_ai_makes_a_skeleton_and_attaches_a_mesh() {
    let mut session = Session::new();
    let bone = |parent, y| {
        let settings = json!({ "parent": parent, "place": [0.0, y, 0.0], "name": "Leg" });
        json!({ "action": "rig.add_bone", "settings": settings })
    };
    let object = object_with_mesh(&session.window);
    let attach = json!({ "objects": [format!("{object:?}")], "bone": "$1" });
    let actions = json!([
        bone(json!(null), 0.0),
        bone(json!("$1"), 1.0),
        { "action": "rig.attach", "settings": attach },
    ]);
    session.get(
        "run_actions",
        json!({ "label": "Un os", "actions": actions }),
    );
    let world = session.window.state().world();
    let [first, second] = ["Leg", "Leg 2"].map(|name| find(world, name));
    assert_eq!(world.get::<ChildOf>(second).unwrap().0, first);
    assert_eq!(world.get::<Binding>(object).unwrap().bones.len(), 2);

    let twice = json!([{ "action": "rig.keep_pose", "settings": { "objects": ["$2"] } }]);
    session.refused("run_actions", json!({ "label": "Non", "actions": twice }));
    undo(&mut session.window);
    assert!(
        session
            .window
            .state()
            .world()
            .get::<Binding>(object)
            .is_none()
    );
}

/// Every plugin of the project must say what its actions and their settings are for.
#[test]
fn every_action_is_described() {
    let mut session = Session::new();
    let all = session.get("search_actions", json!({}));
    let ids = all
        .split([',', '\n'])
        .filter_map(|id| id.split_whitespace().next());
    let names: Vec<_> = ids.map(|id| json!({ "action": id })).collect();
    assert!(names.len() >= 10, "{all}");
    let read = session.get("describe_actions", json!({ "actions": names }));
    let read: Vec<Value> = serde_json::from_str(&read).unwrap();
    let mut kinds = Vec::new();
    for action in read {
        let id = &action["action"];
        assert!(action["about"] != "", "{id} says nothing");
        let of_action = action["kinds"].as_object().into_iter().flatten();
        kinds.extend(of_action.map(|(kind, _)| json!({ "action": id, "kind": kind })));
        for (name, setting) in action["settings"].as_object().unwrap() {
            assert!(
                setting["about"].is_string(),
                "{id} says nothing of `{name}`"
            );
        }
    }
    let read = session.get("describe_actions", json!({ "actions": kinds }));
    let read: Vec<Value> = serde_json::from_str(&read).unwrap();
    let silent = read.iter().flat_map(|action| {
        let kind = &action["kind"];
        let settings = kind["settings"].as_object().unwrap().iter();
        let silent = settings.filter(|(_, setting)| !setting["about"].is_string());
        let silent = silent.map(move |(name, _)| format!("{}.{name}", kind["kind"]));
        silent.chain((kind["about"] == "").then(|| kind["kind"].to_string()))
    });
    let silent: Vec<_> = silent.collect();
    assert!(silent.is_empty(), "nothing is said of {silent:#?}");
    let refused = read.iter().flat_map(|action| {
        let settings = action["kind"]["settings"].as_object().unwrap().iter();
        let refused = settings.filter(|(_, setting)| !is_in_limits(setting));
        refused.map(|(name, _)| format!("{}.{name}", action["kind"]["kind"]))
    });
    let refused: Vec<_> = refused.collect();
    assert!(refused.is_empty(), "out of their own limits: {refused:#?}");
}

/// Whether the usual value of a setting is one that the user could give.
///
/// # Arguments
///
/// * `setting` - What an AI reads of it.
fn is_in_limits(setting: &Value) -> bool {
    let limit = |index: usize| setting["limits"][index].as_f64();
    setting["default"].as_f64().is_none_or(|usual| {
        limit(0).is_none_or(|low| usual >= low) && limit(1).is_none_or(|high| usual <= high)
    })
}

/// Runs actions together, and returns what they answered.
///
/// # Arguments
///
/// * `session` - The AI.
/// * `actions` - Each one with its settings.
pub fn run(session: &mut Session, actions: Value) -> String {
    let settings = json!({ "label": "Essai", "actions": actions });
    session.get("run_actions", settings)
}

#[test]
fn an_ai_animates_an_object() {
    let mut session = Session::new();
    let lamp = find(session.window.state().world(), "Lamp");
    let height = json!({ "component": "scene.transform", "property": "translation", "channel": 1 });
    let curve = json!({ "object": format!("{lamp:?}"), "curve": height });
    let with = |more: Value| {
        let mut curve = curve.clone();
        curve["keys"] = more;
        json!([curve])
    };
    let keys = json!([
        { "frame": 1.0, "value": 0.0, "interpolation": "linear" },
        { "frame": 11.0, "value": 2.0 },
    ]);
    run(
        &mut session,
        json!([
            { "action": "animation.set_keys", "settings": { "curves": with(keys) } },
            { "action": "animation.move_keys", "settings": {
                "keys": with(json!([1])), "frames": 10.0, "value": 1.0, "is_copy": true,
            } },
            { "action": "animation.add_curve_modifier", "settings": {
                "curves": [curve], "kind": "cycles",
            } },
            { "action": "animation.set_length", "settings": { "end": 48 } },
        ]),
    );
    let world = session.window.state().world();
    let curves = world.get::<Curves>(lamp).unwrap().clone();
    let points = curves.0[0].keys.iter().map(|key| (key.frame, key.value));
    let points: Vec<_> = points.collect();
    assert_eq!(points, [(1.0, 0.0), (11.0, 2.0), (21.0, 3.0)]);
    assert_eq!(curves.0[0].keys[2].interpolation, "linear");
    assert_eq!(curves.0[0].modifiers.len(), 1);

    let wrong = json!([{ "action": "animation.change_curve_modifier", "settings": {
        "curves": [curve], "modifier": 0, "settings": { "nothing": 1.0 },
    } }]);
    let wrong = json!({ "label": "Non", "actions": wrong });
    let why = session.refused("run_actions", wrong);
    assert!(why.contains("after"), "{why}");
    let wrong = json!([{ "action": "animation.set_keys", "settings": {
        "curves": [{ "curve": height, "keys": [] }],
    } }]);
    let why = session.refused("run_actions", json!({ "label": "Non", "actions": wrong }));
    assert!(why.contains("Il manque `curves[0].object`"), "{why}");
    undo(&mut session.window);
    assert!(session.window.state().world().get::<Curves>(lamp).is_none());
}

#[test]
fn an_ai_makes_and_changes_a_material() {
    let mut session = Session::new();
    let object = {
        let objects = session.window.state().world();
        let objects = objects.query::<(Entity, &MeshInstance)>();
        objects.iter().next().expect("the model has objects").0
    };
    let name = |session: &Session| {
        let world = session.window.state().world();
        world.get::<MeshInstance>(object).unwrap().material.clone()
    };
    let old = name(&session);
    let slot = "material.color";
    let actions = json!([
        { "action": "material.make_editable", "settings": { "object": format!("{object:?}") } },
        { "action": "material.change", "settings": { "material": "$1.answer", "metallic": 1.0 } },
        { "action": "material.create_image", "settings": {
            "material": "$1.answer", "slot": slot, "size": 16,
        } },
        { "action": "material.change_image", "settings": { "image": "$3.answer", "is_smooth": false } },
    ]);
    run(&mut session, actions);
    let path = name(&session);
    assert!(path.starts_with("materials/"), "{path}");
    let material = {
        let assets = session.window.state().world().resource::<Assets>().unwrap();
        let material = assets.get::<Material>(&path).unwrap().clone();
        let image = material.images.color.as_ref().unwrap();
        let image = assets.get::<Image>(image).unwrap();
        assert_eq!(image.size(), [16, 16]);
        assert_eq!(image.filter, Filter::Pixelated);
        material
    };
    assert_eq!(material.metallic, 1.0);

    let wrong = json!([{ "action": "material.set_image", "settings": {
        "material": path, "slot": "no.such",
    } }]);
    let wrong = json!({ "label": "Non", "actions": wrong });
    let why = session.refused("run_actions", wrong);
    assert!(why.contains("material.normal"), "{why}");
    undo(&mut session.window);
    assert_eq!(name(&session), old);
}

/// A copy of a material that is not there would be white, and every object would get it.
#[test]
fn a_material_that_is_not_read_is_not_copied() {
    let mut session = Session::new();
    let material = "models/missing.gltf#material/Wood";
    let object = MeshInstance {
        mesh: String::new(),
        material: material.to_owned(),
    };
    let object = session.window.state_mut().world_mut().spawn(object);
    let object = object.unwrap();
    session.window.run_steps(2);
    let copy = json!([{
        "action": "material.make_editable", "settings": { "object": format!("{object:?}") },
    }]);
    let why = session.refused("run_actions", json!({ "label": "Non", "actions": copy }));
    assert!(why.contains("n’est pas lu"), "{why}");
    let world = session.window.state().world();
    let now = world.get::<MeshInstance>(object).unwrap().material.clone();
    assert_eq!(now, material);
}

#[test]
fn an_ai_writes_the_protocol_of_a_network_game() {
    let mut session = Session::new();
    let made = run(
        &mut session,
        json!([
            { "action": "network.create" },
            { "action": "network.write_script", "settings": { "text": "function (" } },
            { "action": "network.read_script" },
        ]),
    );
    assert!(made.contains("network/game.lua"), "{made}");
    assert!(made.contains("\"problem\":\"1: "), "{made}");
    assert!(made.contains("\"text\":\"function (\""), "{made}");
    let changed = json!([{ "action": "network.write_script", "settings": {
        "text": "", "expected": "something else",
    } }]);
    let changed = json!({ "label": "Non", "actions": changed });
    let why = session.refused("run_actions", changed);
    assert!(why.contains("autre programme"), "{why}");
    undo(&mut session.window);
    let none = json!([{ "action": "network.read_script" }]);
    session.refused("run_actions", json!({ "label": "Lire", "actions": none }));
}

#[test]
fn an_ai_paints_an_object() {
    let mut session = Session::new();
    let object = object_with_mesh(&session.window);
    let object = json!(format!("{object:?}"));
    let line = |more: Value| {
        let mut settings = json!({ "object": object, "color": [1, 0, 0], "radius": 3 });
        let all = settings.as_object_mut().unwrap();
        all.extend(more.as_object().unwrap().clone());
        json!({ "action": "paint.stroke", "settings": settings })
    };
    let texture = json!({ "object": object, "slot": "material.color", "size": 32 });
    let made = run(
        &mut session,
        json!([
            { "action": "paint.create_texture", "settings": texture },
            line(json!({ "points": [[4, 16], [28, 16]] })),
        ]),
    );
    let name = made.split_once(" \"").map(|(_, rest)| rest);
    let name = name.and_then(|rest| rest.split('"').next());
    let name = name.unwrap_or_else(|| panic!("{made}")).to_owned();
    let color = |session: &Session, x: usize, y: usize| {
        let assets = session.window.state().world().resource::<Assets>().unwrap();
        let image = assets.get::<Image>(&name).unwrap();
        image.pixels()[(y * 32 + x) * 4 + 1]
    };
    let before = color(&session, 16, 2);
    assert!(color(&session, 16, 16) < before);

    let nowhere = json!([line(json!({ "points": [[500, 500]] }))]);
    let nowhere = json!({ "label": "Non", "actions": nowhere });
    let why = session.refused("run_actions", nowhere);
    assert!(why.contains("ne touche rien"), "{why}");
    let wrong = json!([line(json!({ "points": [[4, 4]], "brush": "no.such" }))]);
    let why = session.refused("run_actions", json!({ "label": "Non", "actions": wrong }));
    assert!(why.contains("n’existe pas"), "{why}");
}

#[test]
fn an_ai_paints_the_weights_of_a_bone() {
    let mut session = Session::new();
    let object = object_with_mesh(&session.window);
    let name = json!(format!("{object:?}"));
    let bone = |y| {
        let settings = json!({ "place": [0.0, y, 0.0], "name": "Leg" });
        json!({ "action": "rig.add_bone", "settings": settings })
    };
    let paint = |bone: &str, points: Value| {
        let settings = json!({ "object": name, "bone": bone, "points": points });
        json!({ "action": "rig.paint_weights", "settings": settings })
    };
    let alone = json!({ "label": "Non", "actions": [paint("Leg", json!([]))] });
    session.refused("run_actions", alone);
    let attach = json!({ "objects": [name], "bone": "$1" });
    let actions = json!([
        bone(0.0),
        { "action": "rig.attach", "settings": attach },
        { "action": "rig.paint_weights", "settings": {
            "object": name, "bone": "Leg", "weight": 0.25, "keeps_sum": false,
        } },
    ]);
    run(&mut session, actions);
    let world = session.window.state().world();
    let mesh = world.get::<EditableMesh>(object).unwrap().path.clone();
    let assets = world.resource::<Assets>().unwrap();
    let mesh = &assets.get::<StoredMesh>(&mesh).unwrap().0;
    assert_eq!(mesh.weights().groups(), ["Leg"]);
    let count = mesh.positions().len() as u32;
    assert!((0..count).all(|vertex| (mesh.weights().value(vertex, 0) - 0.25).abs() < 1e-3));
    drop(assets);

    let far = paint("Leg", json!([[900.0, 0.0, 0.0]]));
    let why = session.refused("run_actions", json!({ "label": "Non", "actions": [far] }));
    assert!(why.contains("ne touche rien"), "{why}");
    let wrong = paint("Arm", json!([]));
    let why = session.refused("run_actions", json!({ "label": "Non", "actions": [wrong] }));
    assert!(why.contains("Leg"), "{why}");
}

#[test]
fn an_ai_waits_for_the_user_to_end_a_gesture() {
    let mut session = Session::new();
    let press = |pressed| Event::PointerButton {
        pos: session_middle(),
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    session.window.event(Event::PointerMoved(session_middle()));
    session.window.event(press(true));
    let create = json!({ "label": "Non", "changes": [{ "do": "create" }] });
    for (name, arguments) in [
        ("save_scene", json!({ "path": "scenes/new.scene" })),
        ("control_game", json!({ "action": "start" })),
        ("use_menu", json!({ "item": "save_scene" })),
        ("change_scene", create),
        (
            "write_file",
            json!({ "path": "scenes/new.scene", "content": "" }),
        ),
        ("select_objects", json!({ "objects": [] })),
    ] {
        let why = session.refused(name, arguments);
        assert!(why.contains("middle of a change"), "{name}: {why}");
    }
    session.window.event(press(false));
    session.get("control_game", json!({ "action": "start" }));
}

/// A place of the window where nothing happens when the user presses there.
fn session_middle() -> Pos2 {
    pos2(2.0, 2.0)
}

#[test]
fn a_game_does_not_start_behind_a_dialog() {
    let mut session = Session::new();
    session.get("use_menu", json!({ "item": "save_scene_as" }));
    let why = session.refused("control_game", json!({ "action": "start" }));
    assert!(why.contains("dialog"), "{why}");
}

#[test]
fn a_component_without_a_value_stays_as_it_is() {
    let mut session = Session::new();
    let lamp = find(session.window.state().world(), "Lamp");
    let old = light_of(&session.window, lamp);
    let same = json!([{ "do": "set", "object": format!("{lamp:?}"), "component": "light.point" }]);
    session.get("change_scene", json!({ "label": "Rien", "changes": same }));
    assert_eq!(light_of(&session.window, lamp), old);
}

#[test]
fn what_an_ai_changes_is_recorded_as_keys() {
    let (window, lamp) = open_animation();
    let mut session = Session::of(Copy::new(), window);
    click(&mut session.window, "Enregistrer les changements en clés");
    let place = json!({ "translation": [9.0, 0.0, 0.0] });
    let settings = json!({
        "do": "set", "object": format!("{lamp:?}"), "component": "scene.transform", "value": place,
    });
    let settings = json!({ "label": "Déplacer", "changes": [settings] });
    session.get("change_scene", settings);
    assert_eq!(frames(&session.window, lamp, "translation", 0).len(), 1);
    undo(&mut session.window);
    assert!(frames(&session.window, lamp, "translation", 0).is_empty());
}

/// The editor never waits for an operation in the same frame, so the test also checks
/// actions that take several frames.
#[test]
fn an_ai_models_a_mesh() {
    let mut session = Session::new();
    session.window.state_mut().set_patience(Duration::ZERO);
    let facing_up = json!({ "object": "$1", "parts": "Faces", "facing": [0, 1, 0] });
    let extrude = json!({
        "object": "$1", "kind": "mesh.extrude", "settings": { "offset": [0, 0.5, 0] },
    });
    let made = run(
        &mut session,
        json!([
            { "action": "mesh.add", "settings": { "kind": "mesh.add_cube", "name": "Tower" } },
            { "action": "mesh.select", "settings": facing_up },
            { "action": "mesh.operate", "settings": extrude },
            { "action": "mesh.read", "settings": { "object": "$1" } },
            { "action": "modifier.add", "settings": {
                "object": "$1", "kind": "modifier.subdivision",
            } },
        ]),
    );
    assert!(made.contains("\"faces\":10"), "{made}");
    let world = session.window.state().world();
    let tower = find(world, "Tower");
    assert_eq!(world.sources::<ChildOf>(tower).len(), 1);
    let tower_modifier = world.sources::<ChildOf>(tower)[0];

    let old = json!({ "object": format!("{tower:?}"), "elements": [0], "version": "0" });
    let old = json!([{ "action": "mesh.select", "settings": old }]);
    let why = session.refused("run_actions", json!({ "label": "Non", "actions": old }));
    assert!(why.contains("relisez"), "{why}");
    let again = json!({ "settings": { "offset": [0, 2.0, 0] } });
    let modifier_id = format!("{tower_modifier:?}");
    let modifier = json!({ "modifier": modifier_id, "settings": { "levels": 2 } });
    let changed = run(
        &mut session,
        json!([
            { "action": "modifier.set", "settings": modifier },
            { "action": "mesh.change_last", "settings": again },
            { "action": "mesh.read", "settings": { "object": format!("{tower:?}") } },
            { "action": "modifier.apply", "settings": { "modifier": modifier_id } },
        ]),
    );
    assert!(changed.contains("2.5"), "{changed}");
    let world = session.window.state().world();
    assert!(!world.is_alive(tower_modifier) && world.is_alive(tower));
    undo(&mut session.window);
    undo(&mut session.window);
    let world = session.window.state().world();
    assert!(!world.is_alive(tower));
}

/// The scene has no change that is not saved, so the one that the user opens would replace it
/// without asking.
#[test]
fn a_scene_does_not_change_behind_a_dialog() {
    let mut session = Session::new();
    let count = session.window.state().world().entity_count();
    session.get("use_menu", json!({ "item": "open_scene" }));
    let create = json!({ "label": "Non", "changes": [{ "do": "create" }] });
    let why = session.refused("change_scene", create.clone());
    assert!(why.contains("dialog"), "{why}");
    assert_eq!(session.window.state().world().entity_count(), count);
    press(&mut session.window, Modifiers::NONE, Key::Escape);
    session.get("change_scene", create);
}

#[test]
fn an_ai_saves_the_text_being_written_too() {
    let mut session = Session::new();
    session.refused("use_menu", json!({ "item": "save_scene" }));
    click(&mut session.window, "Lamp");
    write(&mut session.window, "Nom", "Moon");
    session.get("use_menu", json!({ "item": "save_scene" }));
    assert!(session.project.read("start.scene").contains("Moon"));
    no_problem(&session);
}

/// Checks that the user reads nothing but who is connected.
///
/// # Arguments
///
/// * `session` - The AI.
fn no_problem(session: &Session) {
    let mut messages = session.window.state().messages().iter();
    assert!(messages.all(|message| message.source == "AI"));
}
