//! The actions of every plugin, in an order that nobody chose. Each one can be undone and done again.

use crate::assistant::{Session, text};
use crate::window::{redo, undo};
use edit_mesh_types::{EditMesh, EditableMesh, StoredMesh};
use engine_api::Assets;
use engine_api::ecs::Entity;
use glam::Vec3;
use mesh_testing::chance;
use scene_types::{Name, Transform};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

/// How many scenes there are, each one with other actions.
const SCENES: u64 = 3;
/// How many actions are tried in a scene.
const ACTIONS: usize = 80;
/// Those that do something else than change the scene, or that take the keys of the window.
const LEFT_OUT: [&str; 6] = [
    "animation.play",
    "asset.open",
    "network.control_games",
    "network.start_games",
    "network.write_script",
    "rig.place_bone",
];
/// The settings that an action is of no use without.
const NEEDED: [&str; 6] = [
    "brush", "command", "modifier", "object", "objects", "points",
];

/// Numbers that look like chance, and that are the same each time.
struct Dice(u64);

impl Dice {
    /// A number below another one.
    ///
    /// # Arguments
    ///
    /// * `count` - The other one.
    fn below(&mut self, count: usize) -> usize {
        chance(&mut self.0, count)
    }

    /// One of several things. `None` if there is none.
    ///
    /// # Arguments
    ///
    /// * `all` - The things.
    fn one_of<T: Clone>(&mut self, all: &[T]) -> Option<T> {
        (!all.is_empty()).then(|| all[self.below(all.len())].clone())
    }

    /// A number that a setting can have.
    ///
    /// # Arguments
    ///
    /// * `limits` - The lowest one and the highest one, if it has some.
    fn number(&mut self, limits: &Value) -> f64 {
        let [low, high] = [0, 1].map(|index| limits[index].as_f64());
        let number = [-1.0, 0.0, 0.3, 1.0, 2.0, 7.0][self.below(6)];
        let number = low.map_or(number, |low| f64::max(low, number));
        high.map_or(number, |high| f64::min(high, number))
    }

    /// A point close to one of the objects.
    ///
    /// # Arguments
    ///
    /// * `scene` - What is in the scene.
    fn point(&mut self, scene: &Scene) -> Vec3 {
        let [x, y, z] = [0; 3].map(|_| self.below(21) as f32 / 10.0 - 1.0);
        self.one_of(&scene.places).unwrap_or_default() + Vec3::new(x, y, z)
    }

    /// A value for a setting. `None` to leave it out.
    ///
    /// # Arguments
    ///
    /// * `setting` - What an AI reads of it.
    /// * `scene` - What is in the scene.
    fn value(&mut self, setting: &Value, scene: &Scene) -> Option<Value> {
        if let Some(choices) = setting["choices"].as_array() {
            return self.one_of(choices);
        }
        let kind = setting["type"].as_str()?;
        let inside = kind.strip_prefix("Option<");
        let kind = inside.map_or(kind, |kind| &kind[..kind.len() - 1]);
        let value = match kind {
            "bool" => json!(self.below(2) == 0),
            "f32" => json!(self.number(&setting["limits"])),
            "u32" | "usize" | "i32" => json!(self.number(&setting["limits"]).ceil() as i64),
            "Vec3" => json!(self.point(scene) - self.one_of(&scene.places)?),
            "[bool; 3]" => json!([0; 3].map(|_| self.below(2) == 0)),
            "object id" => json!(self.one_of(&scene.objects)?),
            "Vec<object id>" => json!([self.one_of(&scene.objects)?, self.one_of(&scene.objects)?]),
            "Vec<Vec3>" => json!([0; 4].map(|_| self.point(scene))),
            "String" => json!(self.one_of(&named(setting))?),
            _ => return None,
        };
        Some(value)
    }

    /// The settings of an action.
    ///
    /// # Arguments
    ///
    /// * `settings` - What an AI reads of them.
    /// * `scene` - What is in the scene.
    fn settings(&mut self, settings: &Value, scene: &Scene) -> Map<String, Value> {
        let mut chosen = Map::new();
        for (name, setting) in settings.as_object().into_iter().flatten() {
            let is_chosen = NEEDED.contains(&name.as_str()) || self.below(3) == 0;
            let value = is_chosen.then(|| self.value(setting, scene)).flatten();
            let value = value.filter(|_| !name.contains('.'));
            chosen.extend(value.map(|value| (name.clone(), value)));
        }
        chosen
    }
}

/// The names that an explanation gives for a setting, such as the brushes of a tool.
///
/// # Arguments
///
/// * `setting` - What an AI reads of it.
fn named(setting: &Value) -> Vec<String> {
    let about = setting["about"].as_str().unwrap_or_default();
    let names = about.split('`').skip(1).step_by(2);
    names.map(str::to_owned).collect()
}

/// What can be seen of a scene, to know if it is the same as before.
#[derive(Clone, PartialEq)]
struct Scene {
    objects: Vec<String>,
    places: Vec<Vec3>,
    /// What each object has, but for the meshes that the modifiers compute a little later.
    components: Vec<String>,
    meshes: BTreeMap<String, Arc<EditMesh>>,
}

impl Scene {
    /// Looks at the scene of an editor.
    ///
    /// # Arguments
    ///
    /// * `session` - The editor.
    fn of(session: &mut Session) -> Self {
        let (objects, places): (Vec<_>, Vec<_>) = placed(session).into_iter().unzip();
        let meshes = meshes(session);
        let read = objects.chunks(20).map(|objects| {
            let read = session.get("read_objects", json!({ "objects": objects }));
            serde_json::from_str::<Map<String, Value>>(&read).unwrap()
        });
        let components = read.flatten().map(|(object, mut components)| {
            let all = components.as_object_mut().unwrap();
            all.remove("scene.drawn_meshes");
            format!("{object}: {components}")
        });
        let mut components: Vec<_> = components.collect();
        components.sort();
        Self {
            objects,
            places,
            components,
            meshes,
        }
    }

    /// What is not the same in another scene. `None` if all is.
    ///
    /// # Arguments
    ///
    /// * `other` - The other scene.
    fn change(&self, other: &Self) -> Option<String> {
        let mut components = self.components.iter().zip(&other.components);
        let changed = components.find(|(one, other)| one != other);
        let changed = changed.map(|(one, other)| format!("{one}\nbecomes {other}"));
        let is_same = |(object, mesh): (&String, &Arc<EditMesh>)| {
            other
                .meshes
                .get(object)
                .is_some_and(|other| **other == **mesh)
        };
        match self.components.len() == other.components.len() {
            true if self.meshes.iter().all(is_same) => changed,
            true => Some("a mesh changes".to_owned()),
            false => Some("some objects come or go".to_owned()),
        }
    }
}

/// The objects, each one with its place.
///
/// # Arguments
///
/// * `session` - The editor.
fn placed(session: &Session) -> Vec<(String, Vec3)> {
    let world = session.window.state().world();
    let placed = world.query::<(Entity, &Transform)>();
    let placed = placed.iter();
    let placed = placed.map(|(object, place)| (format!("{object:?}"), place.translation));
    placed.collect()
}

/// The meshes that can be edited, by object.
///
/// # Arguments
///
/// * `session` - The editor.
fn meshes(session: &Session) -> BTreeMap<String, Arc<EditMesh>> {
    let world = session.window.state().world();
    let assets = world.resource::<Assets>().unwrap();
    let edited = world.query::<(Entity, &EditableMesh)>();
    let edited = edited.iter().filter_map(|(object, mesh)| {
        let stored = assets.get::<StoredMesh>(&mesh.path)?;
        Some((format!("{object:?}"), stored.0.clone()))
    });
    edited.collect()
}

/// Puts a mesh in the scene.
///
/// # Arguments
///
/// * `session` - The editor.
/// * `name` - What to call it.
/// * `mesh` - The mesh.
/// * `place` - Where it is.
fn put(session: &mut Session, name: &str, mesh: EditMesh, place: Transform) {
    let path = format!("meshes/{name}.mesh");
    let world = session.window.state_mut().world_mut();
    let mut assets = world.resource_mut::<Assets>().unwrap();
    assets.insert(&path, StoredMesh(Arc::new(mesh)));
    drop(assets);
    let object = (EditableMesh { path }, place, Name(name.to_owned()));
    world.spawn(object).unwrap();
    session.window.run_steps(2);
}

/// What an AI reads of every action, then of each kind of thing that some of them can do.
///
/// # Arguments
///
/// * `session` - The editor.
fn described(session: &mut Session) -> [Vec<Value>; 2] {
    let all = session.get("search_actions", json!({}));
    let ids = all.split([',', '\n']);
    let ids = ids.filter_map(|id| id.split_whitespace().next());
    let names: Vec<_> = ids.map(|id| json!({ "action": id })).collect();
    let mut read = |names: Vec<Value>| -> Vec<Value> {
        let read = session.get("describe_actions", json!({ "actions": names }));
        serde_json::from_str(&read).unwrap()
    };
    let mut actions = read(names);
    let kinds = actions.iter().flat_map(|action| {
        let kinds = action["kinds"].as_object().into_iter().flatten();
        kinds.map(|(kind, _)| json!({ "action": action["action"], "kind": kind }))
    });
    let kinds = read(kinds.collect());
    let is_left_out = |action: &Value| LEFT_OUT.iter().any(|id| action["action"] == *id);
    actions.retain(|action| !is_left_out(action) && !action["kinds"].is_object());
    [actions, kinds]
}

/// Tries an action, then undoes it and does it again. Returns the scene after it.
///
/// # Arguments
///
/// * `session` - The editor.
/// * `action` - The action with its settings.
/// * `before` - The scene before it.
fn attempt(session: &mut Session, action: &Value, before: Scene) -> Scene {
    let asked = session.begin(
        "run_actions",
        json!({ "label": "Essai", "actions": [action] }),
    );
    let reply = session.finish(asked);
    session.window.run_steps(1);
    let after = Scene::of(session);
    let change = before.change(&after);
    if reply.is_error {
        let why = text(&reply);
        assert_eq!(change, None, "{action} fails but changes the scene: {why}");
        assert!(!why.contains("panicked"), "{action}: {why}");
        return before;
    }
    if change.is_none() {
        return after;
    }
    undo(&mut session.window);
    let undone = Scene::of(session);
    assert_eq!(before.change(&undone), None, "{action} is not undone");
    redo(&mut session.window);
    let again = Scene::of(session);
    assert_eq!(after.change(&again), None, "{action} is not done again");
    again
}

#[test]
fn any_action_can_be_undone_and_done_again() {
    for number in 0..SCENES {
        let mut dice = Dice(number << 32);
        let mut session = Session::new();
        let mirrored = Transform {
            scale: Vec3::new(-1.0, 1.5, 0.7),
            ..Transform::at(Vec3::new(8.0, 0.0, 0.0))
        };
        put(
            &mut session,
            "Ball",
            mesh_testing::ball(6),
            Transform::default(),
        );
        put(&mut session, "Mirrored", mesh_testing::cube(), mirrored);
        put(
            &mut session,
            "Open",
            mesh_testing::grid(3),
            Transform::at(Vec3::Y * 8.0),
        );
        let actions = described(&mut session);
        let mut scene = Scene::of(&mut session);
        for _ in 0..ACTIONS {
            let has_kind = dice.below(4) == 0;
            let action = dice.one_of(&actions[usize::from(has_kind)]).unwrap();
            let mut settings = dice.settings(&action["settings"], &scene);
            if let Some(kind) = action["kind"].as_object() {
                let inside = dice.settings(&kind["settings"], &scene);
                settings.insert("kind".to_owned(), kind["kind"].clone());
                settings.insert("settings".to_owned(), inside.into());
            }
            let action = json!({ "action": action["action"], "settings": settings });
            scene = attempt(&mut session, &action, scene);
        }
    }
}

/// An AI can leave out what an object does not need to be told.
#[test]
fn an_object_is_placed_without_saying_how_it_turns() {
    let mut session = Session::new();
    let scene = Scene::of(&mut session);
    let place =
        json!({ "object": scene.objects[1], "transform": { "translation": [1.0, 2.0, 3.0] } });
    let action = json!({ "action": "scene.place", "settings": { "places": [place] } });
    let after = attempt(&mut session, &action, scene);
    assert_eq!(after.places[1], Vec3::new(1.0, 2.0, 3.0));
}
