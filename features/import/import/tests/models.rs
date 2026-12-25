use bevy_reflect::Reflect;
use engine::{Engine, PluginState};
use engine_api::ecs::{ChildOf, Component, Entity};
use engine_api::{Assets, LogicPlugin, LogicRegistrar, Manifest};
use glam::Vec3;
use import_types::{
    ImportError, ImportReport, ImportReports, ImportedComponent, ImportedLight, ImportedModel,
    ImportedNode, Importer, Importers, Model, ModelPart, ModelSpawned, SourceFile,
};
use light_types::{LightMask, PointLight};
use scene_types::{GlobalTransform, Layer, Mesh, MeshInstance, Name, Transform};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Reads files that do not exist: a parent with two meshes, and a child.
#[derive(Default)]
struct FakePlugin {
    reads: Arc<AtomicU32>,
    /// Held while files must not be read to the end.
    door: Arc<Mutex<()>>,
    /// What to read instead of the usual objects.
    nodes: Nodes,
}

type Nodes = Arc<Mutex<Option<Vec<ImportedNode>>>>;

impl LogicPlugin for FakePlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("test.fake", "1.0.0").depends_on("import")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        let (reads, door) = (self.reads.clone(), self.door.clone());
        let nodes = self.nodes.clone();
        let importer = FakeImporter {
            reads,
            reads_by_path: Mutex::default(),
            door,
            nodes,
        };
        registrar.provide::<Importers>(Box::new(importer));
    }
}

struct FakeImporter {
    reads: Arc<AtomicU32>,
    /// Several files are read at the same time, in any order.
    reads_by_path: Mutex<BTreeMap<String, u32>>,
    door: Arc<Mutex<()>>,
    nodes: Nodes,
}

impl FakeImporter {
    /// Counts one more reading of a file. Returns how many there were before.
    ///
    /// # Arguments
    ///
    /// * `path` - The file.
    fn count(&self, path: &str) -> u32 {
        let mut reads = self.reads_by_path.lock().unwrap();
        let count = reads.entry(path.to_owned()).or_default();
        *count += 1;
        *count - 1
    }
}

impl Importer for FakeImporter {
    fn extensions(&self) -> &[&str] {
        &["fake"]
    }

    fn import(&self, file: &SourceFile) -> Result<ImportedModel, ImportError> {
        self.reads.fetch_add(1, Relaxed);
        let before = self.count(file.path());
        drop(self.door.lock().unwrap());
        if file.path() == "broken.fake" {
            return Err(ImportError::new("it is broken"));
        }
        if file.path() == "panic.fake" {
            panic!("it broke");
        }
        let mut model = ImportedModel::new(file.path());
        let mesh = MeshInstance {
            mesh: model.name("cube"),
            material: String::new(),
        };
        model.meshes = vec![(mesh.mesh.clone(), Mesh::cuboid(Vec3::ONE))];
        model.nodes = vec![
            ImportedNode {
                name: "Body".into(),
                transform: Transform::at(Vec3::X),
                meshes: vec![mesh.clone(), mesh.clone()],
                ..ImportedNode::default()
            },
            ImportedNode {
                name: "Wheel".into(),
                parent: Some(0),
                transform: Transform::at(Vec3::Y),
                meshes: vec![mesh],
                ..ImportedNode::default()
            },
        ];
        if let Some(nodes) = &*self.nodes.lock().unwrap() {
            model.nodes = nodes.clone();
        }
        model.warn("no color");
        if before > 0 {
            model.warn(format!("read again {before}"));
        }
        Ok(model)
    }
}

fn engine() -> (Engine, Arc<AtomicU32>) {
    let fake = FakePlugin::default();
    let reads = fake.reads.clone();
    (engine_with(fake), reads)
}

/// An engine with everything that models need.
///
/// # Arguments
///
/// * `fake` - The plugin that reads their files.
fn engine_with(fake: FakePlugin) -> Engine {
    let mut engine = Engine::default();
    let plugins = vec![
        (scene::ENGINE_PLUGIN.create)(),
        (light::ENGINE_PLUGIN.create)(),
        (import::ENGINE_PLUGIN.create)(),
        Box::new(fake),
    ];
    engine.install(plugins).expect("the plugins start");
    engine
}

/// Runs frames until every file is read. None of them may fail.
///
/// # Arguments
///
/// * `engine` - The engine.
fn update(engine: &mut Engine) {
    let failures = engine.settle();
    assert!(failures.is_empty(), "{failures:?}");
}

/// Adds a model.
///
/// # Arguments
///
/// * `engine` - The engine.
/// * `path` - Path of its file.
fn spawn(engine: &mut Engine, path: &str) -> Entity {
    let model = Model { path: path.into() };
    engine.world_mut().spawn(model).unwrap()
}

/// The entities that have a name.
///
/// # Arguments
///
/// * `engine` - The engine.
/// * `name` - The name.
fn find(engine: &Engine, name: &str) -> Vec<Entity> {
    let names = engine.world().query::<(Entity, &Name)>();
    let found = names.iter().filter(|(_, it)| it.0 == name);
    found.map(|(entity, _)| entity).collect()
}

/// The body has two meshes, each in its own part.
#[test]
fn a_model_gets_its_nodes_as_children() {
    let (mut engine, _) = engine();
    let root = spawn(&mut engine, "car.fake");
    update(&mut engine);
    let world = engine.world();
    let [body] = find(&engine, "Body")[..] else {
        panic!("there is one body");
    };
    let [wheel] = find(&engine, "Wheel")[..] else {
        panic!("there is one wheel");
    };
    assert_eq!(world.get::<ChildOf>(body).unwrap().0, root);
    assert_eq!(world.get::<ChildOf>(wheel).unwrap().0, body);
    let place = world.get::<GlobalTransform>(wheel).unwrap();
    assert_eq!(place.position(), Vec3::new(1.0, 1.0, 0.0));
    assert!(!world.has::<MeshInstance>(body));
    assert_eq!(world.sources::<ChildOf>(body).len(), 3);
    let mesh = world.get::<MeshInstance>(wheel).unwrap().mesh.clone();
    assert_eq!(mesh, "car.fake#cube");
    let assets = world.resource::<Assets>().unwrap();
    assert!(assets.get::<Mesh>(&mesh).is_some());
}

#[test]
fn a_file_is_read_once_and_children_are_created_once() {
    let (mut engine, reads) = engine();
    spawn(&mut engine, "car.fake");
    spawn(&mut engine, "car.fake");
    update(&mut engine);
    spawn(&mut engine, "car.fake");
    update(&mut engine);
    update(&mut engine);
    assert_eq!(reads.load(Relaxed), 1);
    assert_eq!(find(&engine, "Wheel").len(), 3);
}

/// The engine loses its assets, as if their types had been built again.
#[test]
fn a_reload_reads_assets_again_and_keeps_children() {
    let (mut engine, reads) = engine();
    spawn(&mut engine, "car.fake");
    update(&mut engine);
    engine.world_mut().insert_resource(Assets::default());
    let plugin = (import::ENGINE_PLUGIN.create)();
    let replaced = engine.replace(&["import"], vec![plugin]);
    replaced.expect("it starts again");
    update(&mut engine);
    assert_eq!(reads.load(Relaxed), 2);
    assert_eq!(find(&engine, "Wheel").len(), 1);
    let assets = engine.world().resource::<Assets>().unwrap();
    assert!(assets.get::<Mesh>("car.fake#cube").is_some());
}

#[test]
fn a_new_importer_reads_the_files_again() {
    let (mut engine, reads) = engine();
    assert!(engine.uninstall("test.fake"));
    spawn(&mut engine, "car.fake");
    update(&mut engine);
    assert!(find(&engine, "Wheel").is_empty());
    let install = |engine: &mut Engine| {
        let reads = reads.clone();
        let installed = engine.install(vec![Box::new(FakePlugin {
            reads,
            ..FakePlugin::default()
        })]);
        installed.expect("it starts");
        update(engine);
    };
    install(&mut engine);
    assert_eq!(find(&engine, "Wheel").len(), 1);
    assert!(engine.uninstall("test.fake"));
    install(&mut engine);
    assert_eq!(reads.load(Relaxed), 2);
    assert_eq!(find(&engine, "Wheel").len(), 1);
}

#[test]
fn the_masks_of_lights_are_read() {
    let folder = tempfile::tempdir().unwrap();
    let write = |name: &str, color: [u8; 4]| {
        let image = image::RgbaImage::from_pixel(3, 2, image::Rgba(color));
        image.save(folder.path().join(name)).unwrap();
    };
    write("glass.png", [255, 0, 0, 255]);
    std::fs::write(folder.path().join("text.png"), "not an image").unwrap();
    let (mut engine, _) = engine();
    let change = |engine: &Engine, change: &dyn Fn(&mut Assets)| {
        change(&mut engine.world().resource_mut::<Assets>().unwrap());
    };
    change(&engine, &|assets| assets.folder = folder.path().to_owned());
    for path in ["", "glass.png", "glass.png", "text.png"] {
        let light = PointLight {
            mask: path.to_owned(),
            ..PointLight::default()
        };
        engine.world_mut().spawn(light).unwrap();
    }
    update(&mut engine);
    let color = |engine: &Engine| {
        let assets = engine.world().resource::<Assets>().unwrap();
        let mask = assets.get::<LightMask>("glass.png").unwrap();
        mask.levels().next().unwrap()[..4].to_vec()
    };
    assert_eq!(color(&engine), [255, 0, 0, 255]);
    let reports = engine
        .world()
        .resource::<ImportReports>()
        .unwrap()
        .0
        .clone();
    assert_eq!(reports.len(), 2);
    assert_eq!(reports["glass.png"], ImportReport::Imported(Vec::new()));
    assert!(matches!(reports["text.png"], ImportReport::Failed(_)));

    write("glass.png", [0, 0, 255, 255]);
    change(&engine, &Assets::files_changed);
    update(&mut engine);
    assert_eq!(color(&engine), [0, 0, 255, 255]);

    std::fs::remove_file(folder.path().join("glass.png")).unwrap();
    change(&engine, &Assets::files_changed);
    update(&mut engine);
    let assets = engine.world().resource::<Assets>().unwrap();
    assert!(assets.get::<LightMask>("glass.png").is_none());
}

#[test]
fn a_file_that_cannot_be_read_is_reported_and_can_be_tried_again() {
    let (mut engine, reads) = engine();
    for path in ["car.fake", "broken.fake", "text.txt"] {
        spawn(&mut engine, path);
    }
    update(&mut engine);
    update(&mut engine);
    assert_eq!(reads.load(Relaxed), 2);
    let reports = engine.world().resource_mut::<ImportReports>();
    let mut reports = reports.unwrap();
    assert_eq!(
        reports.0["car.fake"],
        ImportReport::Imported(vec!["no color".into()])
    );
    assert_eq!(
        reports.0["broken.fake"],
        ImportReport::Failed(ImportError::new("it is broken"))
    );
    let ImportReport::Failed(error) = &reports.0["text.txt"] else {
        panic!("nothing reads it");
    };
    let error = error.to_string();
    assert!(error.contains(".txt"), "{error}");
    reports.0.remove("broken.fake");
    drop(reports);
    update(&mut engine);
    assert_eq!(reads.load(Relaxed), 3);
}

#[test]
fn children_follow_the_model() {
    let (mut engine, _) = engine();
    let root = spawn(&mut engine, "");
    let set = |engine: &mut Engine, path: &str| {
        let model = Model { path: path.into() };
        engine.world_mut().insert(root, model).unwrap();
        update(engine);
    };
    update(&mut engine);
    let reports = |engine: &Engine| engine.world().resource::<ImportReports>().unwrap().0.len();
    assert_eq!(reports(&engine), 0);
    let count = engine.world().entity_count();

    set(&mut engine, "car.fake");
    let old = find(&engine, "Body");
    assert_eq!(old.len(), 1);
    set(&mut engine, "bus.fake");
    let new = find(&engine, "Body");
    assert_eq!(new.len(), 1);
    assert_ne!(old, new);
    set(&mut engine, "broken.fake");
    assert_eq!(engine.world().entity_count(), count);

    set(&mut engine, "car.fake");
    engine.world_mut().remove::<Model>(root);
    update(&mut engine);
    assert_eq!(engine.world().entity_count(), count);
    assert!(engine.world().is_alive(root));
}

#[test]
fn a_child_moved_out_of_its_model_stays() {
    let (mut engine, _) = engine();
    let root = spawn(&mut engine, "car.fake");
    update(&mut engine);
    let body = find(&engine, "Body")[0];
    let world = engine.world_mut();
    world.remove::<ChildOf>(body);
    world.insert(root, ChildOf(body)).unwrap();
    let path = "bus.fake".into();
    world.insert(root, Model { path }).unwrap();
    update(&mut engine);
    assert!(engine.world().is_alive(root));
    assert!(engine.world().is_alive(body));
    assert_eq!(find(&engine, "Body").len(), 2);
}

#[test]
fn a_model_whose_mark_is_disabled_is_not_filled_again() {
    let (mut engine, _) = engine();
    let root = spawn(&mut engine, "car.fake");
    update(&mut engine);
    let count = engine.world().entity_count();
    let world = engine.world_mut();
    assert!(world.set_enabled::<ModelSpawned>(root, false));
    update(&mut engine);
    update(&mut engine);
    assert_eq!(engine.world().entity_count(), count);
}

/// What the user made of the children of the model stays.
#[test]
fn a_model_is_read_again_when_files_change() {
    let (mut engine, reads) = engine();
    spawn(&mut engine, "car.fake");
    spawn(&mut engine, "broken.fake");
    update(&mut engine);
    update(&mut engine);
    assert_eq!(reads.load(Relaxed), 2);
    let assets = engine.world().resource_mut::<Assets>();
    assets.unwrap().files_changed();
    update(&mut engine);
    assert_eq!(reads.load(Relaxed), 4);
    assert_eq!(find(&engine, "Body").len(), 1);
}

/// The file changes while it is read, so what comes from this first reading is already
/// old.
#[test]
fn frames_go_on_while_a_file_is_read() {
    let fake = FakePlugin::default();
    let (reads, door) = (fake.reads.clone(), fake.door.clone());
    let mut engine = engine_with(fake);
    spawn(&mut engine, "car.fake");
    let closed = door.lock().unwrap();
    let report = |engine: &Engine| {
        let reports = engine.world().resource::<ImportReports>().unwrap();
        reports.0["car.fake"].clone()
    };
    for _ in 0..3 {
        assert!(engine.update(Duration::ZERO).is_empty());
        assert_eq!(report(&engine), ImportReport::Reading);
        assert!(find(&engine, "Body").is_empty());
    }
    while reads.load(Relaxed) == 0 {
        std::thread::yield_now();
    }
    let assets = engine.world().resource_mut::<Assets>();
    assets.unwrap().files_changed();
    assert!(engine.update(Duration::ZERO).is_empty());
    drop(closed);
    update(&mut engine);
    assert_eq!(reads.load(Relaxed), 2);
    let ImportReport::Imported(warnings) = report(&engine) else {
        panic!("it is read");
    };
    assert!(warnings.contains(&"read again 1".to_owned()));
    assert_eq!(find(&engine, "Body").len(), 1);
}

#[test]
fn a_plugin_that_was_replaced_cannot_stop_the_new_one() {
    let fake = FakePlugin::default();
    let (reads, door) = (fake.reads.clone(), fake.door.clone());
    let mut engine = engine_with(fake);
    let root = spawn(&mut engine, "panic.fake");
    let closed = door.lock().unwrap();
    assert!(engine.update(Duration::ZERO).is_empty());
    while reads.load(Relaxed) == 0 {
        std::thread::yield_now();
    }
    engine.world_mut().despawn(root);
    spawn(&mut engine, "car.fake");
    let replaced = engine.replace(&["test.fake"], vec![Box::new(FakePlugin::default())]);
    replaced.expect("it starts");
    drop(closed);
    update(&mut engine);
    let mut plugins = engine.plugins();
    assert!(plugins.all(|plugin| matches!(plugin.state, PluginState::Active)));
    assert_eq!(find(&engine, "Body").len(), 1);
}

/// A node of a file.
///
/// # Arguments
///
/// * `name` - The name.
/// * `parent` - Place of its parent in the list.
/// * `x` - Where it is along X.
fn node(name: &str, parent: Option<usize>, x: f32) -> ImportedNode {
    ImportedNode {
        name: name.into(),
        parent,
        transform: Transform::at(Vec3::X * x),
        ..ImportedNode::default()
    }
}

/// A model whose file can be changed.
struct Changing {
    engine: Engine,
    nodes: Nodes,
}

impl Changing {
    /// A model whose file will change.
    ///
    /// # Arguments
    ///
    /// * `nodes` - What is in the file.
    fn new(nodes: Vec<ImportedNode>) -> Self {
        let fake = FakePlugin::default();
        let shared = fake.nodes.clone();
        let mut engine = engine_with(fake);
        spawn(&mut engine, "car.fake");
        let mut changing = Self {
            engine,
            nodes: shared,
        };
        changing.change(nodes);
        changing
    }

    /// Changes the file, and waits until the model follows it.
    ///
    /// # Arguments
    ///
    /// * `nodes` - What is in the file.
    fn change(&mut self, nodes: Vec<ImportedNode>) {
        *self.nodes.lock().unwrap() = Some(nodes);
        let assets = self.engine.world().resource_mut::<Assets>();
        assets.unwrap().files_changed();
        update(&mut self.engine);
        update(&mut self.engine);
    }

    /// The only entity that has a name.
    ///
    /// # Arguments
    ///
    /// * `name` - The name.
    fn one(&self, name: &str) -> Entity {
        let [entity] = find(&self.engine, name)[..] else {
            panic!("there is one {name}");
        };
        entity
    }

    /// How many entities have a name.
    ///
    /// # Arguments
    ///
    /// * `name` - The name.
    fn count(&self, name: &str) -> usize {
        find(&self.engine, name).len()
    }

    /// Where an entity is along X.
    ///
    /// # Arguments
    ///
    /// * `name` - The name.
    fn x(&self, name: &str) -> f32 {
        let transform = self.engine.world().get::<Transform>(self.one(name));
        transform.unwrap().translation.x
    }

    /// Gives a component to an entity.
    ///
    /// # Arguments
    ///
    /// * `name` - The name.
    /// * `component` - The component.
    fn put(&mut self, name: &str, component: impl Component) {
        let entity = self.one(name);
        self.engine.world_mut().insert(entity, component).unwrap();
    }
}

#[test]
fn the_objects_of_a_model_follow_its_file() {
    let old = vec![
        node("Body", None, 1.0),
        node("Wheel", Some(0), 2.0),
        node("Horn", Some(0), 3.0),
        node("Bolt", Some(2), 0.0),
    ];
    let mut model = Changing::new(old);
    let (body, wheel) = (model.one("Body"), model.one("Wheel"));
    let mut lit = node("Wheel", Some(0), 5.0);
    let light = PointLight::default();
    lit.light = Some(ImportedLight::Point(light));
    model.change(vec![
        node("Body", None, 1.0),
        node("Door", Some(0), 4.0),
        node("Handle", Some(1), 0.0),
        lit,
        node("Roof", None, 0.0),
    ]);
    assert_eq!((model.one("Body"), model.one("Wheel")), (body, wheel));
    assert_eq!((model.x("Wheel"), model.x("Door")), (5.0, 4.0));
    assert_eq!((model.count("Horn"), model.count("Bolt")), (0, 0));
    let parent = |name| model.engine.world().get::<ChildOf>(model.one(name));
    assert_eq!(parent("Door").unwrap().0, body);
    assert_eq!(parent("Handle").unwrap().0, model.one("Door"));
    assert_eq!(parent("Roof").unwrap().0, parent("Body").unwrap().0);
    assert!(model.engine.world().has::<PointLight>(wheel));

    model.change(vec![node("Wheel", None, 0.0)]);
    assert_eq!((model.count("Body"), model.count("Roof")), (0, 0));
    assert_ne!(model.one("Wheel"), wheel);
}

/// What the user changed belongs to them afterwards, so the file does not get it back.
#[test]
fn what_was_changed_in_a_model_stays() {
    let old = vec![
        node("Moved", None, 1.0),
        node("Deleted", None, 1.0),
        node("Lit", None, 1.0),
        node("Full", None, 1.0),
        node("Same", None, 1.0),
    ];
    let mut model = Changing::new(old);
    model.put("Moved", Transform::at(Vec3::X * 9.0));
    model.put("Lit", PointLight::default());
    let (full, deleted) = (model.one("Full"), model.one("Deleted"));
    let world = model.engine.world_mut();
    world.despawn(deleted);
    world.spawn((Name("Mine".into()), ChildOf(full))).unwrap();
    model.change(vec![
        node("Moved", None, 2.0),
        node("Deleted", None, 2.0),
        node("Screw", Some(1), 2.0),
    ]);
    assert_eq!(model.x("Moved"), 9.0);
    let count = |name| model.count(name);
    assert_eq!((count("Deleted"), count("Screw"), count("Same")), (0, 0, 0));
    assert_eq!((count("Lit"), count("Full"), count("Mine")), (1, 1, 1));

    model.change(vec![node("Moved", None, 3.0), node("Lit", None, 3.0)]);
    assert_eq!((model.count("Lit"), model.x("Moved")), (2, 9.0));
}

#[test]
fn objects_with_the_same_name_are_told_apart() {
    let mut model = Changing::new(vec![node("A", None, 1.0), node("A", None, 2.0)]);
    model.change(vec![node("A", None, 3.0), node("A", None, 4.0)]);
    let world = model.engine.world();
    let place = |entity| world.get::<Transform>(entity).unwrap().translation.x;
    let places: Vec<_> = find(&model.engine, "A").into_iter().map(place).collect();
    assert_eq!(places, [3.0, 4.0]);
}

/// A scene can be saved, then opened after its file changed.
#[test]
fn a_model_from_a_saved_scene_still_follows_its_file() {
    let mut model = Changing::new(vec![node("Body", None, 0.1)]);
    let body = model.one("Body");
    let world = model.engine.world_mut();
    for id in world.lasting_ids(body) {
        let value = world.value(body, id).unwrap().unwrap();
        let value = serde_json::from_str(&value.to_string()).unwrap();
        if id != ChildOf::ID {
            world.insert_value(body, id, value).unwrap();
        }
    }
    model.change(vec![node("Body", None, 0.7)]);
    assert_eq!(model.x("Body"), 0.7);
}

#[test]
fn what_was_moved_disabled_or_copied_stays() {
    let old = ["Base", "Moved", "Dark", "Copied"];
    let old = old.map(|name| node(name, None, 1.0));
    let mut lit = old.to_vec();
    lit[2].light = Some(ImportedLight::Point(PointLight::default()));
    let mut model = Changing::new(lit);
    let base = model.one("Base");
    model.put("Moved", ChildOf(base));
    let (dark, copied) = (model.one("Dark"), model.one("Copied"));
    let world = model.engine.world_mut();
    assert!(world.set_enabled::<PointLight>(dark, false));
    let copy = world.spawn(()).unwrap();
    for id in world.lasting_ids(copied) {
        let value = world.value(copied, id).unwrap().unwrap();
        world.insert_value(copy, id, value).unwrap();
    }
    model.change(vec![node("Base", None, 1.0)]);
    assert_eq!((model.count("Moved"), model.count("Dark")), (1, 1));
    assert_eq!(model.one("Copied"), copy);
}

#[test]
fn an_object_given_to_another_model_does_not_follow_it() {
    let mut model = Changing::new(vec![node("Wheel", None, 1.0)]);
    let wheel = model.one("Wheel");
    let other = spawn(&mut model.engine, "bus.fake");
    let world = model.engine.world_mut();
    world.insert(wheel, ChildOf(other)).unwrap();
    model.change(vec![node("Wheel", None, 2.0)]);
    let place = |it| {
        model
            .engine
            .world()
            .get::<Transform>(it)
            .unwrap()
            .translation
            .x
    };
    assert_eq!(place(wheel), 1.0);
    assert_eq!(model.count("Wheel"), 2);
    model.change(Vec::new());
    assert_eq!(model.one("Wheel"), wheel);
}

/// As the history of the editor does.
#[test]
fn an_object_follows_again_once_its_change_is_undone() {
    let mut model = Changing::new(vec![node("Body", None, 1.0)]);
    let body = model.one("Body");
    model.put("Body", Transform::at(Vec3::X * 9.0));
    model.change(vec![node("Body", None, 2.0)]);
    model.put("Body", Transform::at(Vec3::X));
    model.change(vec![node("Body", None, 3.0)]);
    assert_eq!((model.one("Body"), model.x("Body")), (body, 3.0));
}

#[test]
fn what_stays_after_another_file_is_chosen_does_not_follow_it() {
    let mut model = Changing::new(vec![node("Body", None, 1.0), node("Wheel", Some(0), 1.0)]);
    let (body, wheel) = (model.one("Body"), model.one("Wheel"));
    let world = model.engine.world_mut();
    let root = world.get::<ChildOf>(body).unwrap().0;
    world.insert(wheel, ChildOf(root)).unwrap();
    let path = "bus.fake".into();
    world.insert(root, Model { path }).unwrap();
    update(&mut model.engine);
    update(&mut model.engine);
    assert!(!model.engine.world().is_alive(body));
    assert!(!model.engine.world().has::<ModelPart>(wheel));
    assert_eq!(model.count("Wheel"), 2);
}

/// What the user changed stays.
#[test]
fn what_only_the_importer_knows_follows_the_file_too() {
    let on = |layer: &str| {
        let mut node = node("Wheel", None, 0.0);
        let layer = Layer(layer.to_owned());
        node.components = vec![ImportedComponent::new(layer)];
        node
    };
    let layer = |model: &Changing| {
        let layer = model.engine.world().get::<Layer>(model.one("Wheel"));
        layer.map(|it| it.0.clone())
    };
    let mut model = Changing::new(vec![on("a")]);
    assert_eq!(layer(&model).as_deref(), Some("a"));
    model.change(vec![on("b")]);
    assert_eq!(layer(&model).as_deref(), Some("b"));
    model.change(vec![node("Wheel", None, 0.0)]);
    assert_eq!(layer(&model), None);
    model.change(vec![on("a")]);
    model.put("Wheel", Layer("mine".to_owned()));
    model.change(vec![on("b")]);
    assert_eq!(layer(&model).as_deref(), Some("mine"));
    model.change(vec![node("Body", None, 0.0)]);
    assert_eq!(model.count("Wheel"), 1);
}

#[test]
fn each_part_of_a_mesh_gets_what_goes_with_it() {
    let mut body = node("Body", None, 0.0);
    body.meshes = vec![MeshInstance::default(); 2];
    body.mesh_components = vec![ImportedComponent::new(Layer("a".to_owned()))];
    let model = Changing::new(vec![body]);
    let has = |name| model.engine.world().has::<Layer>(model.one(name));
    assert!(has("Part 1") && has("Part 2") && !has("Body"));
}

/// No plugin declares it.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "test.unknown")]
struct Unknown;

#[test]
fn an_object_goes_without_what_no_plugin_declares() {
    let mut wheel = node("Wheel", None, 0.0);
    wheel.components = vec![ImportedComponent::new(Unknown)];
    let model = Changing::new(vec![wheel]);
    assert!(!model.engine.world().has::<Unknown>(model.one("Wheel")));
}
