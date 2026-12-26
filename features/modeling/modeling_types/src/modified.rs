use crate::{ModifierStep, Recipe, StackedModifier};
use edit_mesh_types::{EditMesh, EditableMesh, ReplaceMesh, StoredMesh};
use engine_api::ecs::{ChildOf, Entity, Resource, World};
use engine_api::{Assets, Batch, Command, CommandError, Despawn, Extensions};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// What came out of the modifiers of each object that has a mesh to edit. It follows changes
/// with a little delay, since it is computed in the background.
#[derive(Resource, Debug, Default)]
#[resource(id = "modeling.modified")]
pub struct ModifiedMeshes(pub HashMap<Entity, Arc<Modified>>);

#[derive(Clone, Debug, Default)]
pub struct Modified {
    /// What the mesh was computed from.
    pub recipe: Recipe,
    /// The mesh that is drawn.
    pub mesh: Arc<EditMesh>,
    /// For each mesh that the renderer gets, by name, the vertex of `mesh` that each of its
    /// vertices comes from.
    pub sources: BTreeMap<String, Arc<[u32]>>,
    /// For the same meshes, a corner of `mesh` that each vertex is drawn for. Empty unless the user sculpts it.
    pub corners: BTreeMap<String, Arc<[u32]>>,
    /// For the same meshes, the face of `mesh` that each triangle comes from. Empty unless the user sculpts it.
    pub faces: BTreeMap<String, Arc<[u32]>>,
    /// Why some of the modifiers were skipped.
    pub errors: BTreeMap<Entity, String>,
}

/// The modifiers of an object, the first one to apply first.
///
/// # Arguments
///
/// * `world` - The world.
/// * `object` - The object.
pub fn modifiers_of(world: &World, object: Entity) -> Vec<Entity> {
    let children = world.sources::<ChildOf>(object).iter();
    let modifiers = children.filter_map(|child| {
        let order = world.get::<StackedModifier>(*child)?.order;
        Some((order, *child))
    });
    let mut modifiers: Vec<_> = modifiers.collect();
    modifiers.sort_unstable();
    modifiers.into_iter().map(|(_, entity)| entity).collect()
}

/// Makes the result of a modifier the mesh that is edited, and removes the modifier. The others
/// stay, so the object only looks the same when it was the first one.
pub struct ApplyModifier(pub Entity);

impl Command for ApplyModifier {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let path = path_to_change(world, self.0)?;
        let mesh = result(world, self.0, &path)?;
        let changes: Vec<Box<dyn Command>> = vec![
            Box::new(ReplaceMesh::new(path, mesh)),
            Box::new(Despawn(self.0)),
        ];
        Box::new(Batch(changes)).apply(world)
    }

    fn targets(&self) -> Vec<Entity> {
        vec![self.0]
    }
}

/// The path of the mesh that has a modifier, if no other object uses the same one.
///
/// # Arguments
///
/// * `world` - The world.
/// * `modifier` - The modifier.
fn path_to_change(world: &World, modifier: Entity) -> Result<String, CommandError> {
    let object = object_of(world, modifier)?;
    let mesh = world.get::<EditableMesh>(object);
    let path = mesh.ok_or_else(|| CommandError::new("the object has no mesh to edit"))?;
    let path = path.path.clone();
    let users = world.query::<&EditableMesh>();
    match users.iter().filter(|user| user.path == path).count() {
        1 => Ok(path),
        _ => Err(CommandError::new("other objects use the same mesh")),
    }
}

/// The object that has a modifier.
///
/// # Arguments
///
/// * `world` - The world.
/// * `modifier` - The modifier.
fn object_of(world: &World, modifier: Entity) -> Result<Entity, CommandError> {
    let parent = world.get::<ChildOf>(modifier).map(|parent| parent.0);
    parent.ok_or_else(|| CommandError::new("the modifier has no object"))
}

/// What a modifier makes of a mesh. The others are not applied.
///
/// # Arguments
///
/// * `world` - The world.
/// * `modifier` - The modifier.
/// * `path` - The path of the mesh.
fn result(world: &World, modifier: Entity, path: &str) -> Result<EditMesh, CommandError> {
    let object = object_of(world, modifier)?;
    let assets = world.resource::<Assets>();
    let mesh = assets.and_then(|assets| Some(assets.get::<StoredMesh>(path)?.0.clone()));
    let mesh = mesh.ok_or_else(|| CommandError::new("the mesh is not read yet"))?;
    let extensions = world.resource::<Extensions>();
    let extensions = extensions.ok_or_else(|| CommandError::new("there are no plugins"))?;
    let step = ModifierStep::read(world, &extensions, object, modifier)
        .ok_or_else(|| CommandError::new("the modifier is disabled"))?;
    let result = step.apply(&mesh, &mesh);
    result.map_err(|error| CommandError::new(error.to_string()))
}
