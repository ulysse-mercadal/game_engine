use crate::stack::{Stack, StepResult, hidden_faces, last, run};
use edit_mesh_types::{EditableMesh, StoredMesh};
use engine_api::ecs::{Changed, ChildOf, Component, Entity, Moment, Resource, World, catch_panic};
use engine_api::{Assets, Extensions, Task, Tasks};
use modeling_types::{
    MeshInEdit, Modified, ModifiedMeshes, ModifierStep, Modifiers, StackedModifier, modifiers_of,
};
use scene_types::{DrawnMeshes, GlobalTransform, Mesh, MeshInstance};
use std::collections::{BTreeMap, HashMap, HashSet};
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
}

#[derive(Default)]
struct Shape {
    wanted: Stack,
    /// `None` until something was computed.
    done: Option<Arc<Done>>,
    running: Option<Task<Done>>,
}

/// A stack once its modifiers are applied.
struct Done {
    result: (Stack, Vec<StepResult>),
    /// Until they are given to the renderer.
    meshes: Vec<Mesh>,
    /// One for each of these meshes.
    instances: Vec<MeshInstance>,
    modified: Arc<Modified>,
}

/// Computes in the background what changed, and shows what is ready.
pub(crate) fn follow(world: &mut World) {
    let Some(mut shapes) = world
        .resource_mut::<Shapes>()
        .map(|mut it| std::mem::take(&mut *it))
    else {
        return;
    };
    shapes.read_steps(world);
    let objects = shapes.objects(world);
    shapes.compute(world);
    shapes.show(world, &objects);
    if let Some(mut place) = world.resource_mut::<Shapes>() {
        *place = shapes;
    }
}

impl Shapes {
    /// Reads the modifiers again if something they depend on changed.
    fn read_steps(&mut self, world: &World) {
        let Some(extensions) = world.resource::<Extensions>() else {
            return;
        };
        let since = self.seen;
        let kinds = extensions.revision::<Modifiers>();
        let mut items = extensions.get::<Modifiers>();
        let is_changed = kinds != self.kinds
            || is_changed::<StackedModifier>(world, since)
            || is_changed::<ChildOf>(world, since)
            || is_changed::<EditableMesh>(world, since)
            || items.any(|kind| kind.call(|kind| kind.changed(world, since)) == Some(true))
            || self.follows_objects() && is_changed::<GlobalTransform>(world, since);
        if !is_changed {
            return;
        }
        self.seen = world.moment();
        self.kinds = kinds;
        let objects = world.query::<(Entity, &EditableMesh)>();
        let steps = objects.iter().filter_map(|(object, _)| {
            let modifiers = modifiers_of(world, object).into_iter();
            let steps =
                modifiers.filter_map(|it| ModifierStep::read(world, &extensions, object, it));
            let steps: Vec<_> = steps.collect();
            (!steps.is_empty()).then(|| (object, Arc::new(steps)))
        });
        self.steps = steps.collect();
    }

    fn follows_objects(&self) -> bool {
        let mut steps = self.steps.values().flat_map(|steps| steps.iter());
        steps.any(ModifierStep::follows_objects)
    }

    /// The objects whose mesh is read, with the name of their shape. It also says what the
    /// shapes have to be, and forgets those of nobody.
    fn objects(&mut self, world: &World) -> Vec<(Entity, String)> {
        let Some(mut assets) = world.resource_mut::<Assets>() else {
            return Vec::new();
        };
        let edited = world.resource::<MeshInEdit>();
        let edited = edited.and_then(|edited| edited.0.clone());
        let mut before = std::mem::take(&mut self.shapes);
        let mut objects = Vec::new();
        for (object, mesh) in world.query::<(Entity, &EditableMesh)>().iter() {
            let Some(source) = assets.get::<StoredMesh>(&mesh.path) else {
                continue;
            };
            let steps = self.steps.get(&object).cloned();
            let name = match steps {
                None => mesh.path.clone(),
                Some(_) => format!("{}@{object:?}", mesh.path),
            };
            let shape = self.shapes.entry(name.clone());
            let shape = shape.or_insert_with(|| before.remove(&name).unwrap_or_default());
            shape.wanted = Stack {
                source: source.0.clone(),
                steps: steps.unwrap_or_default(),
                is_edited: edited.as_ref() == Some(&mesh.path),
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

    fn compute(&mut self, world: &World) {
        let resources = (world.resource_mut::<Assets>(), world.resource::<Tasks>());
        let (Some(mut assets), Some(tasks)) = resources else {
            return;
        };
        for (name, shape) in &mut self.shapes {
            if let Some(result) = shape.running.as_ref().and_then(Task::take) {
                shape.running = None;
                if let Ok(done) = result {
                    shape.finish(done, &mut assets);
                }
            }
            if shape.running.is_none() && !shape.is_up_to_date() {
                let (name, wanted) = (name.clone(), shape.wanted.clone());
                let before = shape.done.clone();
                let compute = move || Done::new(&name, wanted, before.as_deref());
                shape.running = Some(tasks.start(compute));
            }
        }
    }

    /// Gives to each object what is drawn for it.
    fn show(&mut self, world: &mut World, objects: &[(Entity, String)]) {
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
        let before = world.resource_mut::<ModifiedMeshes>();
        let before = before.map(|mut it| std::mem::replace(&mut it.0, modified));
        let with_mesh: HashSet<_> = objects.iter().map(|(object, _)| *object).collect();
        for object in before.into_iter().flat_map(HashMap::into_keys) {
            if !with_mesh.contains(&object) {
                _ = world.remove::<DrawnMeshes>(object);
            }
        }
    }
}

impl Shape {
    fn is_up_to_date(&self) -> bool {
        let done = self.done.as_ref();
        done.is_some_and(|done| done.result.0.looks_like(&self.wanted))
    }

    /// Gives the new meshes to the renderer, and takes back those that are not used anymore.
    fn finish(&mut self, mut done: Done, assets: &mut Assets) {
        for (instance, mesh) in done.instances.iter().zip(done.meshes.drain(..)) {
            assets.insert(instance.mesh.as_str(), mesh);
        }
        if let Some(before) = self.done.take() {
            before.forget(assets, &done.instances);
        }
        self.done = Some(Arc::new(done));
    }
}

impl Done {
    fn new(name: &str, stack: Stack, before: Option<&Self>) -> Self {
        let results = run(&stack, before.map(|before| &before.result));
        let mesh = last(&stack, &results).clone();
        let errors = stack.steps.iter().zip(&results);
        let errors = errors.filter_map(|(step, result)| {
            let error = result.as_ref().err()?;
            Some((step.modifier, error.clone()))
        });
        let errors = errors.collect();
        // A mesh that cannot be drawn must not be tried again at each frame.
        let hidden = hidden_faces(&mesh, stack.is_edited);
        let is_drawn = |face: u32| hidden.is_none_or(|hidden| !hidden[face as usize]);
        let parts = catch_panic(|| mesh.parts_of(is_drawn)).unwrap_or_default();
        let mut instances = Vec::with_capacity(parts.len());
        let mut meshes = Vec::with_capacity(parts.len());
        let mut sources = BTreeMap::new();
        for part in parts {
            let name = format!("{name}#{}", part.material);
            let material = mesh.materials().get(part.material);
            sources.insert(name.clone(), part.vertices);
            meshes.push(part.mesh);
            instances.push(MeshInstance {
                mesh: name,
                material: material.cloned().unwrap_or_default(),
            });
        }
        let modified = Modified {
            mesh,
            sources,
            errors,
        };
        Self {
            instances,
            meshes,
            modified: Arc::new(modified),
            result: (stack, results),
        }
    }

    /// Removes its meshes from memory, except those that are still used.
    fn forget(&self, assets: &mut Assets, used: &[MeshInstance]) {
        for instance in &self.instances {
            if !used.iter().any(|it| it.mesh == instance.mesh) {
                assets.remove::<Mesh>(&instance.mesh);
            }
        }
    }
}

/// Whether some entity got, changed or lost this component.
fn is_changed<T: Component>(world: &World, since: Moment) -> bool {
    let changed = world.query_since::<(Entity, Changed<T>)>(since);
    changed.iter().next().is_some() || world.lost_since::<T>(since)
}
