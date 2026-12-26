use crate::needed::NeededFiles;
use edit_mesh_types::{Domain, EditMesh, EditableMesh, StoredMesh, names};
use engine_api::ecs::{Changed, ChildOf, Component, Entity, Moment, Resource, World, catch_panic};
use engine_api::{Assets, Extensions, Task, Tasks};
use modeling_types::{
    Description, MeshInEdit, MeshInSculpt, Modified, ModifiedMeshes, ModifierStep, Modifiers,
    ReadyFile, ReadyKey, ReadyMesh, Recipe, SculptLook, Sculpture, StackedModifier, StepResult,
    describe, ready_path, steps_of,
};
use scene_types::{DrawnMeshes, GlobalTransform, Mesh, MeshInstance};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

/// What is drawn for the meshes that can be edited.
#[derive(Resource, Default)]
#[resource(id = "modeling.shapes")]
pub(crate) struct Shapes {
    /// By the start of the name of their assets. Objects without a modifier share the one of
    /// their mesh, to be drawn together.
    shapes: HashMap<String, Shape>,
    /// The modifiers of each object that has some.
    steps: HashMap<Entity, Arc<Vec<ModifierStep>>>,
    /// The shape that each object shows now, until the one it should have is ready.
    shown: HashMap<Entity, String>,
    seen: Moment,
    /// See [`Extensions::revision`].
    kinds: u64,
    /// Whether the last update changed [`ModifiedMeshes`].
    has_new_meshes: bool,
    needed: NeededFiles,
    sculpted: Sculpted,
    /// What was computed ahead of time, when a game runs.
    ready: Option<Ready>,
}

/// The object that the user sculpts.
#[derive(Default)]
struct Sculpted {
    object: Option<Entity>,
    /// How many times in a row nobody said so.
    misses: u32,
}

impl Sculpted {
    /// Looks at what is sculpted now. The editor takes back what a tool shows before each change, so the object stays
    /// for a moment.
    ///
    /// # Arguments
    ///
    /// * `world` - The one with the object.
    fn follow(&mut self, world: &World) {
        const PATIENCE: u32 = 2;
        let object = world.resource::<MeshInSculpt>().and_then(|it| it.object);
        self.misses = match object {
            Some(_) => 0,
            None => self.misses.saturating_add(1),
        };
        if object.is_some() || self.misses > PATIENCE {
            self.object = object;
        }
    }
}

/// See [`Assets::scene`].
struct Ready {
    scene: PathBuf,
    file: Arc<ReadyFile>,
}

/// A recipe and how it is shown.
#[derive(Clone, Default)]
struct Stack {
    recipe: Recipe,
    purpose: Purpose,
}

/// What a mesh is shown for.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Purpose {
    /// To look at the object.
    #[default]
    Look,
    /// To edit it. What the user hid is not drawn.
    Edit,
    /// The same without most of its modifiers, and its vertices are about to move.
    Sculpt,
}

#[derive(Default)]
struct Shape {
    wanted: Stack,
    /// `None` until something was computed.
    done: Option<Arc<Done>>,
    running: Option<Task<Done>>,
    /// Whether the meshes of the renderer are not those that were computed anymore.
    is_stale: bool,
}

/// A stack once its modifiers are applied.
struct Done {
    stack: Stack,
    /// What came out of its modifiers. Empty when the mesh was ready ahead of time.
    results: Vec<StepResult>,
    /// Until they are given to the renderer.
    meshes: Vec<Mesh>,
    /// One for each of these meshes.
    instances: Vec<MeshInstance>,
    modified: Arc<Modified>,
}

/// Computes in the background what changed, and shows what is ready.
///
/// # Arguments
///
/// * `world` - The one with the objects.
pub(crate) fn follow(world: &mut World) {
    let Some(mut shapes) = world
        .resource_mut::<Shapes>()
        .map(|mut it| std::mem::take(&mut *it))
    else {
        return;
    };
    shapes.find_ready(world);
    shapes.sculpted.follow(world);
    shapes.update(world);
    if shapes.has_new_meshes && shapes.uses(ModifierStep::follows_meshes) {
        shapes.update(world);
    }
    if let Some(mut place) = world.resource_mut::<Shapes>() {
        *place = shapes;
    }
}

impl Shapes {
    /// Looks at what changed, starts to compute it, and shows what is ready.
    ///
    /// # Arguments
    ///
    /// * `world` - The one with the objects.
    fn update(&mut self, world: &mut World) {
        let has_new_files = self.needed.take(world);
        self.read_steps(world, has_new_files);
        let steps = self.steps.values().flat_map(|steps| steps.iter());
        let files = steps.flat_map(|step| step.files().iter().map(String::as_str));
        self.needed.read(world, &files.collect());
        let objects = self.objects(world);
        self.compute(world);
        self.has_new_meshes = self.show(world, &objects);
    }

    /// Reads the modifiers again if something they depend on changed.
    ///
    /// # Arguments
    ///
    /// * `world` - The one with the objects.
    /// * `has_new_files` - Whether a file that a modifier needs was just read.
    fn read_steps(&mut self, world: &World, has_new_files: bool) {
        let Some(extensions) = world.resource::<Extensions>() else {
            return;
        };
        let since = self.seen;
        let kinds = extensions.revision::<Modifiers>();
        let mut items = extensions.get::<Modifiers>();
        let is_changed = has_new_files
            || kinds != self.kinds
            || is_changed::<StackedModifier>(world, since)
            || is_changed::<ChildOf>(world, since)
            || is_changed::<EditableMesh>(world, since)
            || items.any(|kind| kind.call(|kind| kind.changed(world, since)) == Some(true))
            || self.has_new_meshes && self.uses(ModifierStep::follows_meshes)
            || self.uses(ModifierStep::follows_objects)
                && is_changed::<GlobalTransform>(world, since);
        if !is_changed {
            return;
        }
        self.seen = world.moment();
        self.kinds = kinds;
        let objects = world.query::<(Entity, &EditableMesh)>();
        let steps = objects.iter().filter_map(|(object, _)| {
            let steps = steps_of(world, &extensions, object);
            (!steps.is_empty()).then(|| (object, Arc::new(steps)))
        });
        self.steps = steps.collect();
    }

    /// Whether some modifier needs something.
    ///
    /// # Arguments
    ///
    /// * `needs` - Whether a modifier needs it.
    fn uses(&self, needs: impl Fn(&ModifierStep) -> bool) -> bool {
        let mut steps = self.steps.values().flat_map(|steps| steps.iter());
        steps.any(needs)
    }

    /// The objects whose mesh is read, with the name of their shape. It also says what the
    /// shapes have to be, and forgets those of nobody.
    ///
    /// # Arguments
    ///
    /// * `world` - The one with the objects.
    fn objects(&mut self, world: &World) -> Vec<(Entity, String)> {
        let sculpted = self.sculpted.object;
        let to_sculpt = sculpted.and_then(|object| Recipe::to_sculpt(world, object));
        let to_sculpt = to_sculpt.filter(|recipe| !recipe.steps.is_empty());
        let to_sculpt = to_sculpt.map(|recipe| recipe.steps);
        let Some(mut assets) = world.resource_mut::<Assets>() else {
            return Vec::new();
        };
        let edited = world.resource::<MeshInEdit>();
        let edited = edited.and_then(|edited| edited.0.clone());
        let sculpted_path = sculpted.and_then(|object| world.get::<EditableMesh>(object));
        let sculpted_path = sculpted_path.map(|mesh| mesh.path.clone());
        let has_own_shape = to_sculpt.is_some();
        let purpose = |object: Entity, path: &String, has_steps: bool| {
            let is_sculpted = sculpted_path.as_ref() == Some(path);
            match path {
                _ if has_own_shape && sculpted == Some(object) => Purpose::Sculpt,
                _ if has_own_shape && is_sculpted => Purpose::Edit,
                _ if is_sculpted && !has_steps => Purpose::Sculpt,
                _ if is_sculpted || edited.as_ref() == Some(path) => Purpose::Edit,
                _ => Purpose::Look,
            }
        };
        let mut before = std::mem::take(&mut self.shapes);
        let mut objects = Vec::new();
        for (object, mesh) in world.query::<(Entity, &EditableMesh)>().iter() {
            let Some(source) = assets.get::<StoredMesh>(&mesh.path) else {
                continue;
            };
            let steps = match sculpted == Some(object) {
                true => to_sculpt.clone(),
                false => self.steps.get(&object).cloned(),
            };
            let name = match steps {
                None => mesh.path.clone(),
                Some(_) => format!("{}@{object:?}", mesh.path),
            };
            let shape = self.shapes.entry(name.clone());
            let shape = shape.or_insert_with(|| before.remove(&name).unwrap_or_default());
            let purpose = purpose(object, &mesh.path, steps.is_some());
            shape.wanted = Stack {
                recipe: Recipe {
                    source: source.0.clone(),
                    steps: steps.unwrap_or_default(),
                },
                purpose,
            };
            objects.push((object, name));
        }
        for (object, name) in &objects {
            let is_ready = self.shapes[name].done.is_some();
            let shown = self.shown.get(object).filter(|_| !is_ready);
            if let Some((shown, shape)) = shown.and_then(|shown| before.remove_entry(shown)) {
                self.shapes.insert(shown, shape);
            }
        }
        let gone = before.into_values().filter_map(|shape| shape.done);
        gone.for_each(|done| done.forget(&mut assets, &[]));
        objects
    }

    /// Follows the scene that a game runs.
    ///
    /// # Arguments
    ///
    /// * `world` - The one of the game or of the editor.
    fn find_ready(&mut self, world: &World) {
        let Some(assets) = world.resource::<Assets>() else {
            return;
        };
        if self.ready.as_ref().map(|ready| &ready.scene) == assets.scene.as_ref() {
            return;
        }
        self.ready = assets.scene.clone().map(|scene| {
            let path = assets.folder.join(ready_path(&scene));
            let file = Arc::new(ReadyFile::new(path));
            Ready { scene, file }
        });
    }

    /// Takes the results that are ready, and starts to compute what is out of date.
    ///
    /// # Arguments
    ///
    /// * `world` - The one with the objects.
    fn compute(&mut self, world: &World) {
        let resources = (world.resource_mut::<Assets>(), world.resource::<Tasks>());
        let (Some(mut assets), Some(tasks)) = resources else {
            return;
        };
        let mut sculpted = world.resource_mut::<MeshInSculpt>();
        let mut unknown = SculptLook::Unknown;
        let mut known = Vec::new();
        let look = sculpted.as_mut().map_or(&mut unknown, |it| {
            if self.sculpted.object.is_none() {
                it.look = SculptLook::Unknown;
            }
            &mut it.look
        });
        for (name, shape) in &mut self.shapes {
            if shape.wanted.purpose == Purpose::Sculpt && !shape.follow_sculpture(look) {
                continue;
            }
            let result = shape.running.as_ref().and_then(Task::take);
            shape.running = shape.running.take().filter(|_| result.is_none());
            if let Some(Ok(done)) = result {
                if done.stack.purpose == Purpose::Sculpt {
                    let sculpture = done.sculpture();
                    let is_right = done.modified.errors.is_empty();
                    known.extend(is_right.then(|| sculpture.clone()));
                    *look = SculptLook::Mesh(sculpture);
                }
                shape.replace(done, &mut assets);
            }
            let waits = shape.wanted.recipe.waits_for_files();
            if shape.running.is_none() && !waits && !shape.is_up_to_date() {
                let (name, wanted) = (name.clone(), shape.wanted.clone());
                let before = shape.done.clone();
                let ready = self.ready.as_ref();
                let ready = ready.filter(|_| wanted.purpose == Purpose::Look);
                let ready = ready.map(|ready| ready.file.clone());
                let ready = ready.and_then(|file| Some((file, describe(world, &wanted.recipe)?)));
                let compute = move || match read_ready(ready, &wanted.recipe) {
                    Some(ready) => Done::from_ready(&name, wanted, ready),
                    None => Done::new(&name, wanted, before.as_deref()),
                };
                shape.running = Some(tasks.start(compute));
            }
        }
        if let Some(sculpted) = &mut sculpted {
            known.iter().for_each(|it| sculpted.remember(it));
        }
    }

    /// Gives to each object what is drawn for it. Returns whether the mesh of some object is
    /// another one.
    ///
    /// # Arguments
    ///
    /// * `world` - The one with the objects.
    /// * `objects` - Each object, with the name of the shape that it should have.
    fn show(&mut self, world: &mut World, objects: &[(Entity, String)]) -> bool {
        let mut modified = HashMap::new();
        let mut before = std::mem::take(&mut self.shown);
        for (object, name) in objects {
            let old = before.remove(object);
            let is_ready = self.shapes[name].done.is_some();
            let Some(name) = is_ready.then(|| name.clone()).or(old) else {
                continue;
            };
            let done = self.shapes.get(&name).and_then(|shape| shape.done.as_ref());
            let Some(done) = done else {
                continue;
            };
            self.shown.insert(*object, name);
            let drawn = world.get::<DrawnMeshes>(*object);
            let is_shown = drawn.is_some_and(|drawn| drawn.0 == done.instances);
            if !is_shown {
                _ = world.insert(*object, DrawnMeshes(done.instances.clone()));
            }
            modified.insert(*object, done.modified.clone());
        }
        let Some(mut place) = world.resource_mut::<ModifiedMeshes>() else {
            return false;
        };
        let is_same = |(object, new): (&Entity, &Arc<Modified>)| {
            let old = place.0.get(object);
            old.is_some_and(|old| Arc::ptr_eq(&old.mesh, &new.mesh))
        };
        let has_new = place.0.len() != modified.len() || !modified.iter().all(is_same);
        let before = std::mem::replace(&mut place.0, modified);
        drop(place);
        let with_mesh: HashSet<_> = objects.iter().map(|(object, _)| *object).collect();
        for object in before.into_keys() {
            if !with_mesh.contains(&object) {
                _ = world.remove::<DrawnMeshes>(object);
            }
        }
        has_new
    }
}

impl Shape {
    fn is_up_to_date(&self) -> bool {
        let done = self.done.as_ref();
        !self.is_stale && done.is_some_and(|done| done.stack.looks_like(&self.wanted))
    }

    /// Keeps what is drawn if it was moved to look like the mesh to show, instead of computing it again. Returns
    /// whether something else may change what is drawn.
    ///
    /// # Arguments
    ///
    /// * `look` - What the renderer has. It is unknown until this shape was computed to be sculpted.
    fn follow_sculpture(&mut self, look: &mut SculptLook) -> bool {
        let drawn = match look {
            SculptLook::Moving => return false,
            SculptLook::Mesh(drawn) => drawn,
            SculptLook::Unknown => {
                self.is_stale = true;
                return true;
            }
        };
        self.is_stale = false;
        let is_sculpted = |done: &&Arc<Done>| done.stack.purpose == Purpose::Sculpt;
        let Some(done) = self.done.as_ref().filter(is_sculpted) else {
            *look = SculptLook::Unknown;
            return true;
        };
        if !Arc::ptr_eq(&done.modified.mesh, &drawn.mesh) {
            self.done = Some(Arc::new(done.moved_to(drawn)));
        }
        if self.is_up_to_date() {
            self.running = None;
        }
        true
    }

    /// Gives the new meshes to the renderer, and takes back those that are not used anymore.
    ///
    /// # Arguments
    ///
    /// * `done` - The new result.
    /// * `assets` - Where the renderer finds the meshes.
    fn replace(&mut self, mut done: Done, assets: &mut Assets) {
        for (instance, mesh) in done.instances.iter().zip(done.meshes.drain(..)) {
            assets.insert(instance.mesh.as_str(), mesh);
        }
        if let Some(before) = self.done.take() {
            before.forget(assets, &done.instances);
        }
        self.done = Some(Arc::new(done));
        self.is_stale = false;
    }
}

impl Stack {
    /// Whether it gives the same image. Choosing vertices does not change it, but a mesh that is sculpted has to be
    /// the very same one.
    ///
    /// # Arguments
    ///
    /// * `other` - The one to compare with.
    fn looks_like(&self, other: &Self) -> bool {
        let has_same_source = Arc::ptr_eq(&self.recipe.source, &other.recipe.source);
        let is_sculpted = [self, other].map(|it| it.purpose == Purpose::Sculpt);
        is_sculpted[0] == is_sculpted[1]
            && (has_same_source || !is_sculpted[0])
            && self.recipe.looks_like(&other.recipe)
            && self.has_same_hidden(other, has_same_source)
    }

    /// Whether the same faces are hidden.
    ///
    /// # Arguments
    ///
    /// * `other` - The one to compare with.
    /// * `has_same_source` - Whether both edit the same mesh.
    fn has_same_hidden(&self, other: &Self, has_same_source: bool) -> bool {
        self.purpose == other.purpose && (has_same_source || self.purpose == Purpose::Look)
            || hidden_faces(&self.recipe.source, self.purpose)
                == hidden_faces(&other.recipe.source, other.purpose)
    }
}

/// The faces that are not drawn. `None` if all of them are.
///
/// # Arguments
///
/// * `mesh` - The one to draw.
/// * `purpose` - What it is shown for.
fn hidden_faces(mesh: &EditMesh, purpose: Purpose) -> Option<&[bool]> {
    let hidden = mesh.values::<bool>(Domain::Face, names::HIDDEN);
    hidden.filter(|hidden| purpose != Purpose::Look && hidden.contains(&true))
}

/// Looks for a mesh that was computed ahead of time.
///
/// # Arguments
///
/// * `ready` - The file of the scene, and the description of the modifiers.
/// * `recipe` - What the mesh has to come from.
fn read_ready(ready: Option<(Arc<ReadyFile>, Description)>, recipe: &Recipe) -> Option<ReadyMesh> {
    let (file, steps) = ready.filter(|(file, _)| !file.is_empty())?;
    let key = ReadyKey::new(&recipe.source).with_steps(&steps);
    file.read(key, &recipe.source)
}

impl Done {
    /// Applies the modifiers, then makes the triangles.
    ///
    /// # Arguments
    ///
    /// * `name` - The start of the name of the meshes.
    /// * `stack` - What to compute.
    /// * `before` - The last result, to keep what did not change.
    fn new(name: &str, stack: Stack, before: Option<&Self>) -> Self {
        let before = before.map(|before| (&before.stack.recipe, &before.results[..]));
        let results = stack.recipe.run(before);
        let mesh = stack.recipe.last(&results).clone();
        let hidden = hidden_faces(&mesh, stack.purpose);
        let is_drawn = |face: u32| hidden.is_none_or(|hidden| !hidden[face as usize]);
        let parts = catch_panic(|| match stack.purpose {
            Purpose::Sculpt => mesh.parts_to_move(is_drawn),
            _ => mesh.parts_of(is_drawn),
        });
        let parts = parts.unwrap_or_default();
        Self::finish(name, stack, results, ReadyMesh { mesh, parts })
    }

    /// Takes a mesh that is already computed.
    ///
    /// # Arguments
    ///
    /// * `name` - The start of the name of the meshes.
    /// * `stack` - What it was computed from.
    /// * `ready` - The result.
    fn from_ready(name: &str, stack: Stack, ready: ReadyMesh) -> Self {
        Self::finish(name, stack, Vec::new(), ready)
    }

    /// Names what goes to the renderer. A mesh that cannot be drawn has no parts, and counts as
    /// done so that it is not tried again at each frame.
    ///
    /// # Arguments
    ///
    /// * `name` - The start of the name of the meshes.
    /// * `stack` - What they were computed from.
    /// * `results` - What came out of each modifier, if they were applied here.
    /// * `ready` - The final mesh and its triangles.
    fn finish(name: &str, stack: Stack, results: Vec<StepResult>, ready: ReadyMesh) -> Self {
        let errors = stack.recipe.steps.iter().zip(&results);
        let errors = errors.filter_map(|(step, result)| {
            let error = result.as_ref().err()?;
            Some((step.modifier, error.clone()))
        });
        let mut modified = Modified {
            recipe: stack.recipe.clone(),
            errors: errors.collect(),
            mesh: ready.mesh,
            sources: BTreeMap::new(),
            corners: BTreeMap::new(),
            faces: BTreeMap::new(),
        };
        let mut instances = Vec::with_capacity(ready.parts.len());
        let mut meshes = Vec::with_capacity(ready.parts.len());
        for part in ready.parts {
            let name = format!("{name}#{}", part.material);
            let material = modified.mesh.materials().get(part.material);
            modified.sources.insert(name.clone(), part.vertices.into());
            if !part.corners.is_empty() {
                let corners = part.corners.into();
                modified.corners.insert(name.clone(), corners);
                modified.faces.insert(name.clone(), part.faces.into());
            }
            meshes.push(part.mesh);
            instances.push(MeshInstance {
                mesh: name,
                material: material.cloned().unwrap_or_default(),
            });
        }
        Self {
            stack,
            results,
            meshes,
            instances,
            modified: Arc::new(modified),
        }
    }

    /// What it is for the user who sculpts it.
    fn sculpture(&self) -> Sculpture {
        Sculpture {
            recipe: self.stack.recipe.clone(),
            mesh: self.modified.mesh.clone(),
        }
    }

    /// The same meshes of the renderer once their vertices moved.
    ///
    /// # Arguments
    ///
    /// * `sculpture` - What they look like.
    fn moved_to(&self, sculpture: &Sculpture) -> Self {
        let Sculpture { recipe, mesh } = sculpture.clone();
        let modified = Modified {
            recipe: recipe.clone(),
            mesh,
            ..Modified::clone(&self.modified)
        };
        Self {
            stack: Stack {
                recipe,
                purpose: Purpose::Sculpt,
            },
            results: Vec::new(),
            meshes: Vec::new(),
            instances: self.instances.clone(),
            modified: Arc::new(modified),
        }
    }

    /// Removes its meshes from memory, except those that are still used.
    ///
    /// # Arguments
    ///
    /// * `assets` - Where the meshes are.
    /// * `used` - What is drawn now.
    fn forget(&self, assets: &mut Assets, used: &[MeshInstance]) {
        for instance in &self.instances {
            if !used.iter().any(|it| it.mesh == instance.mesh) {
                assets.remove::<Mesh>(&instance.mesh);
            }
        }
    }
}

/// Whether some entity got, changed or lost this component.
///
/// # Arguments
///
/// * `world` - The one with the objects.
/// * `since` - When it was looked at before.
fn is_changed<T: Component>(world: &World, since: Moment) -> bool {
    let changed = world.query_since::<(Entity, Changed<T>)>(since);
    changed.iter().next().is_some() || world.lost_since::<T>(since)
}
