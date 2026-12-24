use engine::{Engine, PluginState};
use engine_api::ecs::{ChildOf, Entity};
use engine_api::{Assets, LogicPlugin, LogicRegistrar, Manifest};
use glam::Vec3;
use import_types::{
    ImportError, ImportReport, ImportReports, ImportedModel, ImportedNode, Importer, Importers,
    Model, ModelSpawned, SourceFile,
};
use light_types::{LightMask, PointLight};
use scene_types::{GlobalTransform, Mesh, MeshInstance, Name, Transform};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Reads files that do not exist: a parent with two meshes, and a child.
#[derive(Default)]
struct FakePlugin {
    reads: Arc<AtomicU32>,
    /// Held while files must not be read to the end.
    door: Arc<Mutex<()>>,
}

impl LogicPlugin for FakePlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("test.fake", "1.0.0").depends_on("import")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        let (reads, door) = (self.reads.clone(), self.door.clone());
        registrar.provide::<Importers>(Box::new(FakeImporter { reads, door }));
    }
}

struct FakeImporter {
    reads: Arc<AtomicU32>,
    door: Arc<Mutex<()>>,
}

impl Importer for FakeImporter {
    fn extensions(&self) -> &[&str] {
        &["fake"]
    }

    fn import(&self, file: &SourceFile) -> Result<ImportedModel, ImportError> {
        let read = self.reads.fetch_add(1, Relaxed);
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
        model.warn("no color");
        if read > 0 {
            model.warn(format!("read again {read}"));
        }
        Ok(model)
    }
}

fn engine() -> (Engine, Arc<AtomicU32>) {
    let fake = FakePlugin::default();
    let reads = fake.reads.clone();
    (engine_with(fake), reads)
}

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

fn update(engine: &mut Engine) {
    let failures = engine.settle();
    assert!(failures.is_empty(), "{failures:?}");
}

fn spawn(engine: &mut Engine, path: &str) -> Entity {
    let model = Model { path: path.into() };
    engine.world_mut().spawn(model).unwrap()
}

fn find(engine: &Engine, name: &str) -> Vec<Entity> {
    let names = engine.world().query::<(Entity, &Name)>();
    let found = names.iter().filter(|(_, it)| it.0 == name);
    found.map(|(entity, _)| entity).collect()
}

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
    // The body has two meshes, each in its own part.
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

#[test]
fn a_reload_reads_assets_again_and_keeps_children() {
    let (mut engine, reads) = engine();
    spawn(&mut engine, "car.fake");
    update(&mut engine);
    // As if the types of the assets had been built again.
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
    // What the user made of its children stays.
    assert_eq!(find(&engine, "Body").len(), 1);
}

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
    // What is being read is already old.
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
