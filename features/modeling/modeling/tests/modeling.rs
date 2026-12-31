use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, EditableMesh, ReplaceMesh, StoredMesh, names};
use engine::Engine;
use engine_api::ecs::{ChildOf, Component, Entity, World};
use engine_api::{Assets, Command, Despawn, LogicPlugin, LogicRegistrar, Manifest, Tasks};
use glam::Vec3;
use modeling_types::{
    ApplyModifier, Memory, MeshFile, MeshFiles, MeshInEdit, MeshInSculpt, Modified, ModifiedMeshes,
    Modifier, ModifierError, MoveDrawn, OwnMeshes, Places, ReadyKey, ReadyMeshes, Recipe,
    SculptLook, SculptObject, StackedModifier, describe, provide_modifier, ready_path,
};
use scene_types::{DrawnMeshes, Mesh, MeshChange, Transform};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Moves every vertex, then doubles their distance to the center.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "test.push")]
struct Push {
    offset: f32,
    /// Another object that says where to go.
    toward: Option<Entity>,
    /// How many times it was applied since something else than its settings changed.
    #[reflect(ignore)]
    count: Memory<Mutex<u32>>,
}

impl Modifier for Push {
    fn objects(&self) -> Vec<Entity> {
        self.toward.into_iter().collect()
    }

    fn remember(&self, before: &Self) {
        self.count.take_from(&before.count);
    }

    fn apply(&self, mesh: &EditMesh, places: &Places) -> Result<EditMesh, ModifierError> {
        *self.times().lock().unwrap() += 1;
        assert!(self.offset < 1000.0, "too far");
        if self.offset < 0.0 {
            return Err(ModifierError::new("it cannot go back"));
        }
        let toward = self.toward.and_then(|object| places.get(object));
        let toward = toward.map_or(0.0, |place| place.translation.x);
        let mut mesh = mesh.clone();
        for position in mesh.positions_mut() {
            position.x = (position.x + self.offset + toward) * 2.0;
        }
        Ok(mesh)
    }
}

impl Push {
    /// See `count`.
    fn times(&self) -> Arc<Mutex<u32>> {
        self.count.get_or(|_| true, Mutex::default)
    }
}

/// Takes the mesh of another object.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "test.take")]
struct Take(Option<Entity>);

impl Modifier for Take {
    fn objects(&self) -> Vec<Entity> {
        self.0.into_iter().collect()
    }

    fn meshes(&self) -> Vec<Entity> {
        self.objects()
    }

    fn apply(&self, _: &EditMesh, places: &Places) -> Result<EditMesh, ModifierError> {
        let mesh = self.0.and_then(|object| places.mesh(object));
        let mesh = mesh.ok_or_else(|| ModifierError::new("there is no mesh"))?;
        Ok((**mesh).clone())
    }
}

/// Moves every vertex as far as a file says.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "test.read")]
struct Read(String);

impl Modifier for Read {
    fn files(&self) -> Vec<String> {
        vec![self.0.clone()]
    }

    fn apply(&self, mesh: &EditMesh, places: &Places) -> Result<EditMesh, ModifierError> {
        let distance = places.file(&self.0)?.len() as f32;
        let mut mesh = mesh.clone();
        let vertices = mesh.positions_mut().iter_mut();
        vertices.for_each(|position| position.x += distance);
        Ok(mesh)
    }
}

struct PushPlugin;

impl LogicPlugin for PushPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("push", "1.0.0").depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<Push>(registrar);
        provide_modifier::<Take>(registrar);
        provide_modifier::<Read>(registrar);
    }
}

const PATH: &str = "triangle.mesh";

struct Fixture {
    engine: Engine,
    folder: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        write(folder.path(), &triangle(0.0));
        let mut engine = Engine::default();
        let entries = [&scene::ENGINE_PLUGIN, &modeling::ENGINE_PLUGIN];
        let mut plugins: Vec<_> = entries.iter().map(|entry| (entry.create)()).collect();
        plugins.push(Box::new(PushPlugin));
        engine.install(plugins).unwrap();
        let mut assets = engine.world().resource_mut::<Assets>().unwrap();
        assets.folder = folder.path().to_owned();
        drop(assets);
        Self { engine, folder }
    }

    fn world(&mut self) -> &mut World {
        self.engine.world_mut()
    }

    /// Lets everything that is done in the background end.
    fn update(&mut self) {
        for _ in 0..4 {
            let failures = self.engine.update(Duration::ZERO);
            assert!(failures.is_empty(), "{failures:?}");
            self.engine.world().resource::<Tasks>().unwrap().wait();
        }
    }

    fn object(&mut self) -> Entity {
        let path = PATH.to_owned();
        let object = (EditableMesh { path }, Transform::default());
        self.world().spawn(object).unwrap()
    }

    /// Adds a modifier that moves the mesh along X.
    ///
    /// # Arguments
    ///
    /// * `object` - The object that gets it.
    /// * `order` - Its place among the modifiers.
    /// * `offset` - How far it moves the mesh.
    fn push(&mut self, object: Entity, order: i32, offset: f32) -> Entity {
        let push = Push {
            count: Memory::default(),
            offset,
            toward: None,
        };
        let modifier = (ChildOf(object), StackedModifier { order }, push);
        self.world().spawn(modifier).unwrap()
    }

    /// What the modifiers made of the mesh of an object.
    ///
    /// # Arguments
    ///
    /// * `object` - The object.
    fn modified(&self, object: Entity) -> Arc<Modified> {
        let modified = self.engine.world().resource::<ModifiedMeshes>().unwrap();
        modified.0[&object].clone()
    }

    /// Where the first vertex is along X once the modifiers are applied.
    ///
    /// # Arguments
    ///
    /// * `object` - The object.
    fn x(&self, object: Entity) -> f32 {
        self.modified(object).mesh.position(0).x
    }

    /// The paths of the meshes that are drawn for an object.
    ///
    /// # Arguments
    ///
    /// * `object` - The object.
    fn drawn(&self, object: Entity) -> Vec<String> {
        let drawn = self.engine.world().get::<DrawnMeshes>(object).unwrap();
        drawn.0.iter().map(|it| it.mesh.clone()).collect()
    }

    fn stored(&self) -> Arc<EditMesh> {
        let assets = self.engine.world().resource::<Assets>().unwrap();
        assets.get::<StoredMesh>(PATH).unwrap().0.clone()
    }

    fn changed(&self) -> usize {
        let world = self.engine.world();
        let files = world.resource::<MeshFiles>().unwrap();
        let assets = world.resource::<Assets>().unwrap();
        files.changed(&assets, &world.query()).len()
    }
}

/// Writes a mesh in the file that the tests use.
///
/// # Arguments
///
/// * `folder` - The folder of the file.
/// * `mesh` - The mesh.
fn write(folder: &Path, mesh: &EditMesh) {
    std::fs::write(folder.join(PATH), mesh.to_bytes()).unwrap();
}

/// A mesh with a single triangle.
///
/// # Arguments
///
/// * `x` - Where it starts along X.
fn triangle(x: f32) -> EditMesh {
    let positions = [Vec3::ZERO, Vec3::X, Vec3::Y].map(|it| it + Vec3::X * x);
    EditMesh::new(positions.to_vec(), &[vec![0, 1, 2]], &[]).unwrap()
}

#[test]
fn a_file_is_read_and_drawn() {
    let mut it = Fixture::new();
    let objects = [it.object(), it.object()];
    it.update();
    let drawn = it.drawn(objects[0]);
    assert_eq!(drawn.len(), 1);
    assert_eq!(drawn, it.drawn(objects[1]), "the same mesh is sent once");
    assert_eq!(it.modified(objects[0]).sources[&drawn[0]][..], [0, 1, 2]);
    let assets = it.engine.world().resource::<Assets>().unwrap();
    assert_eq!(assets.get::<Mesh>(&drawn[0]).unwrap().vertices().len(), 3);
    drop(assets);
    assert_eq!(it.changed(), 0);

    for object in objects {
        it.world().remove::<EditableMesh>(object);
    }
    it.update();
    assert!(it.engine.world().get::<DrawnMeshes>(objects[0]).is_none());
    let assets = it.engine.world().resource::<Assets>().unwrap();
    assert!(assets.get::<Mesh>(&drawn[0]).is_none());
}

#[test]
fn removing_an_object_keeps_the_others_drawn() {
    let mut it = Fixture::new();
    let objects = [(); 4].map(|_| it.object());
    it.update();
    let undo = Box::new(Despawn(objects[0])).apply(it.world()).unwrap();
    let is_drawn = |it: &Fixture, object: Entity| {
        let drawn = it.engine.world().get::<DrawnMeshes>(object);
        drawn.is_some_and(|drawn| drawn.0.len() == 1)
    };
    it.update();
    it.update();
    assert!(objects[1..].iter().all(|object| is_drawn(&it, *object)));
    undo.apply(it.world()).unwrap();
    it.update();
    assert!(objects.iter().all(|object| is_drawn(&it, *object)));
}

#[test]
fn a_file_that_is_missing_can_come_later() {
    let mut it = Fixture::new();
    let content = std::fs::read(it.folder.path().join(PATH)).unwrap();
    std::fs::remove_file(it.folder.path().join(PATH)).unwrap();
    let object = it.object();
    it.update();
    let files = it.engine.world().resource::<MeshFiles>().unwrap();
    assert!(matches!(files.0[PATH], MeshFile::Failed(_)));
    drop(files);
    std::fs::write(it.folder.path().join(PATH), content).unwrap();
    it.world().resource_mut::<Assets>().unwrap().files_changed();
    it.update();
    assert_eq!(it.x(object), 0.0);
}

#[test]
fn a_file_that_changes_is_read_again_unless_it_was_edited() {
    let mut it = Fixture::new();
    let object = it.object();
    it.update();
    write(it.folder.path(), &triangle(1.0));
    it.world().resource_mut::<Assets>().unwrap().files_changed();
    it.update();
    assert_eq!(it.x(object), 1.0);
    assert_eq!(it.changed(), 0);

    let edit = ReplaceMesh::new(PATH, triangle(5.0));
    let undo = Box::new(edit).apply(it.world()).unwrap();
    assert_eq!(it.changed(), 1);
    write(it.folder.path(), &triangle(2.0));
    it.world().resource_mut::<Assets>().unwrap().files_changed();
    it.update();
    assert_eq!(it.x(object), 5.0);
    undo.apply(it.world()).unwrap();
    it.update();
    assert_eq!(it.x(object), 1.0);
}

/// Such as when the user deletes an object, then undoes it.
#[test]
fn a_file_that_changes_while_no_object_has_it_is_read_again() {
    let mut it = Fixture::new();
    let object = it.object();
    it.update();
    it.world().despawn(object);
    it.update();
    write(it.folder.path(), &triangle(1.0));
    it.world().resource_mut::<Assets>().unwrap().files_changed();
    it.update();
    let object = it.object();
    it.update();
    assert_eq!(it.x(object), 1.0);
    assert_eq!(it.changed(), 0);
}

#[test]
fn a_file_that_did_not_change_is_still_the_one_that_was_edited() {
    let mut it = Fixture::new();
    let object = it.object();
    it.update();
    let edit = ReplaceMesh::new(PATH, triangle(5.0));
    let undo = Box::new(edit).apply(it.world()).unwrap();
    it.world().resource_mut::<Assets>().unwrap().files_changed();
    it.update();
    assert_eq!(it.changed(), 1);
    undo.apply(it.world()).unwrap();
    assert_eq!(it.changed(), 0);
    write(it.folder.path(), &triangle(2.0));
    it.world().resource_mut::<Assets>().unwrap().files_changed();
    it.update();
    assert_eq!(it.x(object), 2.0);
}

#[test]
fn undoing_an_edit_leaves_nothing_to_save() {
    let mut it = Fixture::new();
    it.object();
    it.update();
    let edit = ReplaceMesh::new(PATH, triangle(5.0));
    let undo = Box::new(edit).apply(it.world()).unwrap();
    assert_eq!(it.changed(), 1);
    undo.apply(it.world()).unwrap();
    assert_eq!(it.changed(), 0);

    let edit = ReplaceMesh::new(PATH, triangle(5.0));
    Box::new(edit).apply(it.world()).unwrap();
    write(it.folder.path(), &it.stored());
    it.world().resource_mut::<Assets>().unwrap().files_changed();
    it.update();
    assert_eq!(it.changed(), 0);
}

#[test]
fn modifiers_are_applied_in_order() {
    let mut it = Fixture::new();
    let object = it.object();
    let other = it.object();
    let first = it.push(object, 0, 1.0);
    let last = it.push(object, 1, 3.0);
    it.update();
    assert_eq!(it.x(object), (1.0 * 2.0 + 3.0) * 2.0);
    assert_eq!(it.x(other), 0.0, "it shares the mesh, not the modifiers");
    assert_eq!(it.stored().position(0).x, 0.0);

    it.world().get_mut::<StackedModifier>(first).unwrap().order = 2;
    it.update();
    assert_eq!(it.x(object), (3.0 * 2.0 + 1.0) * 2.0);

    it.world().get_mut::<Push>(last).unwrap().offset = 0.0;
    it.update();
    assert_eq!(it.x(object), 2.0);

    it.world().set_enabled::<Push>(first, false);
    it.update();
    assert_eq!(it.x(object), 0.0);

    it.world().set_enabled::<Push>(first, true);
    it.update();
    assert_eq!(it.x(object), 2.0);

    it.world().despawn(first);
    it.world().despawn(last);
    it.update();
    assert_eq!(it.drawn(object), it.drawn(other));
}

#[test]
fn an_object_stays_drawn_while_its_first_modifier_is_applied() {
    let mut it = Fixture::new();
    let object = it.object();
    it.update();
    let modifier = it.push(object, 0, 1.0);
    for _ in 0..4 {
        _ = it.engine.update(Duration::ZERO);
        let drawn = it.drawn(object);
        let assets = it.engine.world().resource::<Assets>().unwrap();
        assert!(assets.get::<Mesh>(&drawn[0]).is_some());
        drop(assets);
        it.engine.world().resource::<Tasks>().unwrap().wait();
    }
    assert_eq!(it.x(object), 2.0);
    it.world().despawn(modifier);
    _ = it.engine.update(Duration::ZERO);
    let assets = it.engine.world().resource::<Assets>().unwrap();
    assert!(assets.get::<Mesh>(&it.drawn(object)[0]).is_some());
}

#[test]
fn a_modifier_that_cannot_be_applied_is_skipped() {
    let mut it = Fixture::new();
    let object = it.object();
    it.push(object, 0, 1.0);
    let wrong = it.push(object, 1, -1.0);
    it.push(object, 2, 1.0);
    it.update();
    assert_eq!(it.x(object), (2.0 + 1.0) * 2.0);
    let modified = it.modified(object);
    assert_eq!(modified.errors.len(), 1);
    assert_eq!(modified.errors[&wrong], "it cannot go back");
}

#[test]
fn a_modifier_follows_other_objects() {
    let mut it = Fixture::new();
    let object = it.object();
    let target = it.world().spawn(Transform::at(Vec3::X)).unwrap();
    let modifier = it.push(object, 0, 0.0);
    it.world().get_mut::<Push>(modifier).unwrap().toward = Some(target);
    it.update();
    assert_eq!(it.x(object), 2.0);
    *it.world().get_mut::<Transform>(target).unwrap() = Transform::at(Vec3::X * 4.0);
    it.update();
    assert_eq!(it.x(object), 8.0);
}

#[test]
fn choosing_vertices_computes_nothing() {
    let mut it = Fixture::new();
    let object = it.object();
    it.push(object, 0, 1.0);
    it.update();
    let before = it.modified(object).mesh.clone();
    let mut mesh = (*it.stored()).clone();
    let selected = mesh.values_mut::<bool>(
        edit_mesh_types::Domain::Vertex,
        edit_mesh_types::names::SELECTED,
    );
    selected[0] = true;
    Box::new(ReplaceMesh::new(PATH, mesh))
        .apply(it.world())
        .unwrap();
    it.update();
    assert!(Arc::ptr_eq(&before, &it.modified(object).mesh));
}

#[test]
fn a_modifier_can_be_applied_for_good() {
    let mut it = Fixture::new();
    let object = it.object();
    let modifier = it.push(object, 0, 1.0);
    let other = it.object();
    it.update();
    let apply = || Box::new(ApplyModifier(modifier));
    assert!(apply().apply(it.world()).is_err(), "another object uses it");

    it.world().despawn(other);
    let undo = apply().apply(it.world()).unwrap();
    assert!(!it.world().is_alive(modifier));
    assert_eq!(it.stored().position(0).x, 2.0);
    it.update();
    assert_eq!(it.x(object), 2.0);

    undo.apply(it.world()).unwrap();
    it.update();
    assert!(it.world().is_alive(modifier));
    assert_eq!(it.stored().position(0).x, 0.0);
    assert_eq!(it.x(object), 2.0);
}

#[test]
fn a_modifier_that_panics_is_stopped_alone() {
    let mut it = Fixture::new();
    let object = it.object();
    it.push(object, 0, 5000.0);
    for _ in 0..6 {
        _ = it.engine.update(Duration::ZERO);
        it.engine.world().resource::<Tasks>().unwrap().wait();
    }
    assert_eq!(it.x(object), 0.0, "the mesh stays");
    assert!(it.modified(object).errors.is_empty(), "it is gone");
}

#[test]
fn hidden_faces_are_only_left_out_while_the_mesh_is_edited() {
    let mut it = Fixture::new();
    let object = it.object();
    it.update();
    let mut mesh = triangle(0.0);
    mesh.values_mut::<bool>(Domain::Face, names::HIDDEN)[0] = true;
    let hide = ReplaceMesh::new(PATH, mesh);
    Box::new(hide).apply(it.world()).unwrap();
    it.update();
    assert_eq!(it.drawn(object).len(), 1);
    let edited = MeshInEdit(Some(PATH.to_owned()));
    let undo = Box::new(edited).apply(it.world()).unwrap();
    it.update();
    assert!(it.drawn(object).is_empty());
    undo.apply(it.world()).unwrap();
    it.update();
    assert_eq!(it.drawn(object).len(), 1);
}

#[test]
fn a_sculpted_mesh_has_no_modifiers() {
    let mut it = Fixture::new();
    let object = it.object();
    it.push(object, 0, 5.0);
    it.update();
    let pushed = it.x(object);
    let sculpt = SculptObject(Some(object));
    let undo = Box::new(sculpt).apply(it.world()).unwrap();
    it.update();
    assert_eq!(it.x(object), 0.0);
    undo.apply(it.world()).unwrap();
    it.update();
    assert_eq!(it.x(object), pushed);
}

/// Something is sculpted, with what a tool does to it.
struct Sculpture {
    it: Fixture,
    object: Entity,
    name: String,
}

impl Sculpture {
    /// The triangle is ready to be sculpted.
    fn new() -> Self {
        let mut it = Fixture::new();
        let object = it.object();
        let sculpt = SculptObject(Some(object));
        Box::new(sculpt).apply(it.world()).unwrap();
        it.update();
        let name = it.drawn(object).remove(0);
        Self { it, object, name }
    }

    /// Moves what is drawn.
    ///
    /// # Arguments
    ///
    /// * `x` - Where the triangle goes.
    /// * `look` - What it is then.
    fn draw(&mut self, x: f32, look: SculptLook) -> Box<dyn Command> {
        let parts = triangle(x).parts_to_move(|_| true);
        let moves = (0..).zip(parts[0].mesh.vertices()).map(|(index, vertex)| {
            let look = [vertex.position, vertex.normal].map(Vec3::from);
            (index, look)
        });
        let meshes = vec![(self.name.clone(), MeshChange::Moves(moves.collect()))];
        let moved = Box::new(MoveDrawn { meshes, look });
        moved.apply(self.it.world()).unwrap()
    }

    /// Makes another mesh the one of the file. Returns what comes back to the old one.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The new one.
    fn store(&mut self, mesh: &Arc<EditMesh>) -> Box<dyn Command> {
        let replace = ReplaceMesh {
            path: PATH.to_owned(),
            mesh: Some(mesh.clone()),
        };
        Box::new(replace).apply(self.it.world()).unwrap()
    }

    /// Does a whole stroke, that moves the triangle. Returns what comes back to the old mesh.
    ///
    /// # Arguments
    ///
    /// * `x` - Where it goes.
    fn stroke(&mut self, x: f32) -> (Arc<EditMesh>, Box<dyn Command>) {
        let result = Arc::new(triangle(x));
        let drawn = modeling_types::Sculpture::default().with(result.clone());
        self.draw(x, SculptLook::Mesh(drawn.unwrap()));
        let undo = self.store(&result);
        (result, undo)
    }

    /// The origin of the mesh of the renderer, and where its first vertex is along X.
    fn seen(&self) -> (u64, f32) {
        let assets = self.it.engine.world().resource::<Assets>().unwrap();
        let mesh = assets.get::<Mesh>(&self.name).unwrap();
        let x = mesh.vertices()[0].position[0];
        (assets.origin::<Mesh>(&self.name).unwrap(), x)
    }

    /// Looks at the scene once, without waiting for what is computed.
    fn frame(&mut self) {
        _ = self.it.engine.update(Duration::ZERO);
    }
}

/// The editor takes back what a tool shows at each frame, then the tool shows it again.
#[test]
fn what_is_drawn_stays_known_when_the_sculpture_is_taken_back_and_shown_again() {
    let mut it = Sculpture::new();
    let (first, _) = it.seen();
    it.stroke(3.0);
    for _ in 0..3 {
        for object in [None, Some(it.object)] {
            let shown = Box::new(SculptObject(object));
            shown.apply(it.it.world()).unwrap();
        }
        it.it.update();
    }
    assert_eq!(it.seen(), (first, 3.0));
    Box::new(SculptObject(None)).apply(it.it.world()).unwrap();
    it.it.update();
    assert_ne!(it.seen().0, first);
}

/// The mesh of the renderer is not made again, or its origin would change.
#[test]
fn what_is_drawn_can_move_with_a_sculpted_mesh() {
    let mut it = Sculpture::new();
    let (first, _) = it.seen();
    let (result, undo) = it.stroke(3.0);
    it.it.update();
    assert_eq!(it.seen(), (first, 3.0));
    assert!(Arc::ptr_eq(&it.it.modified(it.object).mesh, &result));
    undo.apply(it.it.world()).unwrap();
    it.it.update();
    let (last, x) = it.seen();
    assert!(last != first && x == 0.0);
}

#[test]
fn undoing_another_change_after_a_stroke_draws_the_stroke_again() {
    let mut it = Sculpture::new();
    it.stroke(3.0);
    it.it.update();
    let undo = it.store(&Arc::new(triangle(7.0)));
    it.it.update();
    assert_eq!(it.seen().1, 7.0);
    undo.apply(it.it.world()).unwrap();
    it.it.update();
    assert_eq!(it.seen().1, 3.0);
}

#[test]
fn undoing_then_redoing_at_once_changes_nothing() {
    let mut it = Sculpture::new();
    let (_, undo) = it.stroke(3.0);
    it.it.update();
    let redo = undo.apply(it.it.world()).unwrap();
    it.frame();
    redo.apply(it.it.world()).unwrap();
    it.it.update();
    assert_eq!(it.seen().1, 3.0);
}

#[test]
fn nothing_else_is_drawn_during_a_stroke() {
    let mut it = Sculpture::new();
    let (_, undo) = it.stroke(3.0);
    it.it.update();
    undo.apply(it.it.world()).unwrap();
    it.frame();
    it.draw(5.0, SculptLook::Moving);
    it.it.update();
    assert_eq!(it.seen().1, 5.0);
    it.draw(5.0, SculptLook::Unknown);
    it.it.update();
    assert_eq!(it.seen().1, 0.0);
}

#[test]
fn a_move_that_cannot_be_done_makes_the_mesh_again() {
    let mut it = Sculpture::new();
    it.name = "nothing".to_owned();
    let (result, _) = it.stroke(3.0);
    it.it.update();
    it.name = it.it.drawn(it.object).remove(0);
    assert_eq!(it.seen().1, 3.0);
    assert!(Arc::ptr_eq(&it.it.modified(it.object).mesh, &result));
}

/// The new file has the very same mesh, but it is drawn with another mesh of the renderer.
#[test]
fn what_is_drawn_is_unknown_until_another_file_is_drawn() {
    let mut it = Sculpture::new();
    let object = it.object;
    let undo = Box::new(OwnMeshes(vec![object])).apply(it.it.world());
    undo.unwrap();
    it.frame();
    let look = |it: &Sculpture| {
        let world = it.it.engine.world();
        world.resource::<MeshInSculpt>().unwrap().look.clone()
    };
    assert!(matches!(look(&it), SculptLook::Unknown));
    it.it.update();
    assert_ne!(it.it.drawn(object), [it.name.clone()]);
    assert!(matches!(look(&it), SculptLook::Mesh(_)));
}

/// Both objects have the same file, and the modifier of the other one does not reach what is sculpted.
#[test]
fn an_object_with_the_same_mesh_and_a_modifier_follows_a_stroke() {
    let mut it = Sculpture::new();
    let twin = it.it.object();
    it.it.push(twin, 0, 5.0);
    it.it.update();
    let pushed = it.it.x(twin);
    let (origin, _) = it.seen();
    for _ in 0..3 {
        it.it.update();
        assert_eq!(it.seen(), (origin, 0.0));
        assert_eq!(it.it.x(it.object), 0.0);
    }
    let (result, _) = it.stroke(3.0);
    it.it.update();
    assert_eq!(it.seen(), (origin, 3.0));
    assert!(Arc::ptr_eq(&it.it.modified(it.object).mesh, &result));
    assert_eq!(it.it.x(twin), pushed + 2.0 * 3.0);
}

/// An object pushed toward another one, that is 1 away.
///
/// # Arguments
///
/// * `it` - Where to add them.
fn pushed(it: &mut Fixture) -> (Entity, Entity) {
    let object = it.object();
    let target = it.world().spawn(Transform::at(Vec3::X)).unwrap();
    let modifier = it.push(object, 0, 0.0);
    it.world().get_mut::<Push>(modifier).unwrap().toward = Some(target);
    (object, target)
}

/// A game whose scene has a triangle that no modifier gives, as if it had been computed from
/// what `editor` shows. Its entities do not have the same numbers.
///
/// # Arguments
///
/// * `editor` - Where the object is.
/// * `object` - The one whose mesh is computed.
fn game(editor: &Fixture, object: Entity) -> Fixture {
    let world = editor.engine.world();
    let recipe = Recipe::read(world, object).unwrap();
    let key = ReadyKey::new(&recipe.source).with_steps(&describe(world, &recipe).unwrap());
    let mut ready = ReadyMeshes::default();
    ready.insert(key, &recipe.source, &triangle(42.0));
    let mut game = Fixture::new();
    let scene = Path::new("test.scene");
    let path = game.folder.path().join(ready_path(scene));
    std::fs::write(path, ready.to_bytes()).unwrap();
    let mut assets = game.world().resource_mut::<Assets>().unwrap();
    assets.scene = Some(scene.to_owned());
    drop(assets);
    for _ in 0..3 {
        game.world().spawn(Transform::default()).unwrap();
    }
    game
}

#[test]
fn a_game_reads_what_was_computed_ahead_of_time() {
    let mut editor = Fixture::new();
    let (object, _) = pushed(&mut editor);
    editor.update();
    assert_eq!(editor.x(object), 2.0);
    let mut game = game(&editor, object);
    let (object, target) = pushed(&mut game);
    game.update();
    assert_eq!(game.x(object), 42.0);
    assert_eq!(game.drawn(object).len(), 1);

    *game.world().get_mut::<Transform>(target).unwrap() = Transform::at(Vec3::X * 4.0);
    game.update();
    assert_eq!(game.x(object), 8.0, "it was not computed for that place");
}

#[test]
fn a_game_computes_what_was_changed_since() {
    let mut editor = Fixture::new();
    let (object, _) = pushed(&mut editor);
    editor.update();
    let mut game = game(&editor, object);
    write(game.folder.path(), &triangle(1.0));
    let (object, _) = pushed(&mut game);
    game.update();
    assert_eq!(game.x(object), 4.0);
}

/// Gives an object the mesh of another one. Returns the modifier.
///
/// # Arguments
///
/// * `it` - Where the objects are.
/// * `object` - The one that gets the mesh.
/// * `other` - The one that has it.
fn take(it: &mut Fixture, object: Entity, other: Entity) -> Entity {
    let modifier = (
        ChildOf(object),
        StackedModifier { order: 0 },
        Take(Some(other)),
    );
    it.world().spawn(modifier).unwrap()
}

#[test]
fn a_modifier_follows_the_mesh_of_another_object() {
    let mut it = Fixture::new();
    let [object, other] = [it.object(), it.object()];
    let push = it.push(other, 0, 1.0);
    take(&mut it, object, other);
    it.update();
    assert_eq!(it.x(object), 2.0);
    it.world().get_mut::<Push>(push).unwrap().offset = 3.0;
    let failures = it.engine.settle();
    assert!(failures.is_empty(), "{failures:?}");
    assert_eq!(it.x(object), 6.0);
}

#[test]
fn objects_that_need_each_other_are_refused() {
    let mut it = Fixture::new();
    let objects = [(); 3].map(|_| it.object());
    let modifiers = [(0, 1), (1, 2), (2, 0)].map(|(object, other)| {
        let modifier = take(&mut it, objects[object], objects[other]);
        (objects[object], modifier)
    });
    it.update();
    for (object, modifier) in modifiers {
        assert_eq!(it.modified(object).errors[&modifier], "there is no mesh");
    }
}

/// Starts to read the file again, without using what it has yet.
///
/// # Arguments
///
/// * `it` - The game that has the file.
fn start_reading(it: &mut Fixture) {
    it.world().resource_mut::<Assets>().unwrap().files_changed();
    it.engine.update(Duration::ZERO);
    it.engine.world().resource::<Tasks>().unwrap().wait();
}

#[test]
fn what_is_saved_while_the_file_is_read_stays() {
    let mut it = Fixture::new();
    let object = it.object();
    it.update();
    write(it.folder.path(), &triangle(1.0));
    start_reading(&mut it);
    let edit = ReplaceMesh::new(PATH, triangle(5.0));
    Box::new(edit).apply(it.world()).unwrap();
    let mesh = it.stored();
    write(it.folder.path(), &mesh);
    let mut files = it.world().resource_mut::<MeshFiles>().unwrap();
    files.saved(PATH, mesh);
    drop(files);
    it.update();
    assert_eq!(it.x(object), 5.0);
    assert_eq!(it.changed(), 0);
}

#[test]
fn a_file_that_changes_while_it_is_read_is_read_again() {
    let mut it = Fixture::new();
    let object = it.object();
    it.update();
    write(it.folder.path(), &triangle(1.0));
    start_reading(&mut it);
    write(it.folder.path(), &triangle(2.0));
    it.world().resource_mut::<Assets>().unwrap().files_changed();
    it.update();
    assert_eq!(it.x(object), 2.0);
}

/// The mesh in memory is all that is left of a file that is gone, so it can be saved again.
#[test]
fn a_file_that_comes_back_is_followed_again() {
    let mut it = Fixture::new();
    let object = it.object();
    it.update();
    std::fs::remove_file(it.folder.path().join(PATH)).unwrap();
    it.world().resource_mut::<Assets>().unwrap().files_changed();
    it.update();
    assert_eq!(it.changed(), 1);
    write(it.folder.path(), &triangle(3.0));
    it.world().resource_mut::<Assets>().unwrap().files_changed();
    it.update();
    assert_eq!(it.x(object), 3.0);
    assert_eq!(it.changed(), 0);
}

/// A file with it could not be opened again.
#[test]
fn a_modifier_cannot_put_vertices_infinitely_far() {
    let mut it = Fixture::new();
    let object = it.object();
    it.push(object, 0, 999.0);
    let mut assets = it.world().resource_mut::<Assets>().unwrap();
    let far = Arc::new(triangle(f32::MAX));
    assets.insert(PATH, StoredMesh(far.clone()));
    drop(assets);
    it.update();
    let modified = it.modified(object);
    assert!(modified.mesh.positions().iter().all(|it| it.is_finite()));
    assert_eq!(modified.errors.len(), 1);
}

#[test]
fn a_modifier_remembers_its_work_when_its_settings_change() {
    let mut it = Fixture::new();
    let object = it.object();
    let modifier = it.push(object, 0, 1.0);
    it.update();
    let times = it.world().get::<Push>(modifier).unwrap().times();
    assert_eq!(*times.lock().unwrap(), 1);
    let other = Push {
        offset: 3.0,
        ..Push::default()
    };
    it.world().insert(modifier, other).unwrap();
    it.update();
    assert_eq!(it.x(object), 6.0);
    assert_eq!(*times.lock().unwrap(), 2);
}

/// The new version may give another mesh from the same settings.
#[test]
fn a_modifier_is_applied_again_when_its_plugin_is_reloaded() {
    let mut it = Fixture::new();
    let object = it.object();
    let modifier = it.push(object, 0, 1.0);
    it.update();
    let before = it.modified(object).mesh.clone();
    let times = it.world().get::<Push>(modifier).unwrap().times();
    it.engine.install(vec![Box::new(PushPlugin)]).unwrap();
    it.update();
    assert!(!Arc::ptr_eq(&it.modified(object).mesh, &before));
    assert_eq!(it.x(object), 2.0);

    let applied = *times.lock().unwrap();
    it.update();
    assert_eq!(*times.lock().unwrap(), applied, "once is enough");
}

#[test]
fn a_modifier_follows_the_files_that_it_needs() {
    let mut it = Fixture::new();
    let object = it.object();
    let modifier = (
        Read("size.txt".to_owned()),
        StackedModifier::default(),
        ChildOf(object),
    );
    let modifier = it.world().spawn(modifier).unwrap();
    it.update();
    assert_eq!(it.x(object), 0.0);
    assert!(it.modified(object).errors[&modifier].contains("size.txt"));
    for length in [3, 5] {
        std::fs::write(it.folder.path().join("size.txt"), vec![0; length]).unwrap();
        it.world().resource_mut::<Assets>().unwrap().files_changed();
        it.update();
        assert_eq!(it.x(object), length as f32);
        assert!(it.modified(object).errors.is_empty());
    }
    let key = |it: &Fixture| {
        let recipe = Recipe::read(it.engine.world(), object).unwrap();
        let steps = describe(it.engine.world(), &recipe).unwrap();
        ReadyKey::new(&recipe.source).with_steps(&steps)
    };
    let before = key(&it);
    std::fs::write(it.folder.path().join("size.txt"), [1; 5]).unwrap();
    it.world().resource_mut::<Assets>().unwrap().files_changed();
    it.update();
    assert_ne!(key(&it), before);
}
