use edit_mesh_types::{EditMesh, EditableMesh, FILE_EXTENSION, ReplaceMesh, StoredMesh, Weights};
use engine_api::ecs::{Entity, Query, World};
use engine_api::{Assets, Batch, Command, CommandError, Extensions, RemoveComponent, SetComponent};
use scene_types::{Mesh, MeshInstance, Name};

/// Where new meshes are saved, in the folder of the assets.
const FOLDER: &str = "meshes";

engine_api::extension_point! {
    /// What knows the groups of the vertices of meshes that come from a file, such as those that
    /// follow bones.
    pub WeightSources("modeling.weight_sources"): dyn WeightSource
}

pub trait WeightSource: Send + Sync {
    /// The weights of each vertex of a mesh, or `None` if it knows nothing about it.
    ///
    /// # Arguments
    ///
    /// * `world` - where to look
    /// * `object` - what draws the mesh
    /// * `mesh` - the asset of the mesh
    fn weights(&self, world: &World, object: Entity, mesh: &str) -> Option<Weights>;
}

/// Gives an object its own mesh, that the user can change, instead of the one of a model. Changes
/// nothing if it has one.
pub struct MakeEditable(pub Entity);

impl Command for MakeEditable {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        if world.get::<EditableMesh>(self.0).is_some() {
            return Ok(Box::new(Batch(Vec::new())));
        }
        let mesh = read(world, self.0)?;
        let name = world.get::<Name>(self.0).map(|name| name.0.clone());
        let assets = world.resource::<Assets>();
        let path = free_path(assets.as_deref(), &name.unwrap_or_default(), &[]);
        drop(assets);
        let changes: Vec<Box<dyn Command>> = vec![
            Box::new(ReplaceMesh::new(&path, mesh)),
            Box::new(RemoveComponent::new::<MeshInstance>(self.0)),
            Box::new(SetComponent::new(self.0, &EditableMesh { path })),
        ];
        Box::new(Batch(changes)).apply(world)
    }

    fn targets(&self) -> Vec<Entity> {
        vec![self.0]
    }
}

/// Whether several objects draw a mesh, and change with it.
///
/// # Arguments
///
/// * `objects` - all of them
/// * `path` - the one of the mesh
pub fn is_shared(objects: &Query<&EditableMesh>, path: &str) -> bool {
    objects.iter().filter(|user| user.path == path).count() > 1
}

/// Gives objects a copy of their mesh, that nothing else changes. Those whose mesh is not read
/// stay as they are.
pub struct OwnMeshes(pub Vec<Entity>);

impl Command for OwnMeshes {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let mut taken: Vec<String> = Vec::new();
        let mut changes: Vec<Box<dyn Command>> = Vec::new();
        for object in self.0 {
            let assets = world.resource::<Assets>();
            let old = world.get::<EditableMesh>(object);
            let stored = old.zip(assets.as_deref()).and_then(|(old, assets)| {
                let mesh = assets.get::<StoredMesh>(&old.path)?;
                Some(mesh.0.clone())
            });
            let Some(mesh) = stored else {
                continue;
            };
            let name = world.get::<Name>(object).map(|name| name.0.clone());
            let path = free_path(assets.as_deref(), &name.unwrap_or_default(), &taken);
            taken.push(path.clone());
            changes.push(Box::new(ReplaceMesh {
                path: path.clone(),
                mesh: Some(mesh),
            }));
            changes.push(Box::new(SetComponent::new(object, &EditableMesh { path })));
        }
        Box::new(Batch(changes)).apply(world)
    }

    fn targets(&self) -> Vec<Entity> {
        self.0.clone()
    }
}

/// The mesh that an object draws, ready to edit.
///
/// # Arguments
///
/// * `world` - where to look
/// * `object` - what draws it
///
/// # Errors
///
/// If it draws nothing, or if its mesh is not read yet.
fn read(world: &World, object: Entity) -> Result<EditMesh, CommandError> {
    let unknown = || CommandError::new("the object has no mesh");
    let instance = world.get::<MeshInstance>(object).ok_or_else(unknown)?;
    let assets = world.resource::<Assets>().ok_or_else(unknown)?;
    let mesh = assets.get::<Mesh>(&instance.mesh).ok_or_else(unknown)?;
    let mut result = match weights(world, object, &instance.mesh) {
        Some(weights) => EditMesh::from_weighted_triangles(mesh, &weights)
            .map_err(|error| CommandError::new(error.to_string()))?,
        None => EditMesh::from_triangles(mesh),
    };
    if !instance.material.is_empty() {
        result.set_materials(vec![instance.material.clone()]);
    }
    Ok(result)
}

/// What the first plugin that knows a mesh says.
///
/// # Arguments
///
/// * `world` - where the plugins are
/// * `object` - what draws the mesh
/// * `mesh` - the asset of the mesh
fn weights(world: &World, object: Entity, mesh: &str) -> Option<Weights> {
    let extensions = world.resource::<Extensions>()?;
    let mut sources = extensions.get::<WeightSources>();
    sources.find_map(|source| source.call(|it| it.weights(world, object, mesh))?)
}

/// A path that no mesh has, on the disk or in memory.
///
/// # Arguments
///
/// * `assets` - those of the world
/// * `name` - what the user calls it
/// * `taken` - the paths that were just given
pub fn free_path(assets: Option<&Assets>, name: &str, taken: &[String]) -> String {
    let is_known = |assets: &Assets, path: &str| {
        assets.folder.join(path).exists() || assets.get::<StoredMesh>(path).is_some()
    };
    first_free(name, |path| {
        !taken.iter().any(|it| it == path) && !assets.is_some_and(|it| is_known(it, path))
    })
}

/// Names of files leave out what some disks refuse.
///
/// # Arguments
///
/// * `name` - what the user calls it
/// * `is_free` - whether nothing has a path
fn first_free(name: &str, is_free: impl Fn(&str) -> bool) -> String {
    let allowed = |it: char| it.is_alphanumeric() || matches!(it, ' ' | '-' | '_');
    let name: String = name.chars().filter(|it| allowed(*it)).collect();
    let name = match name.trim() {
        "" => "mesh",
        name => name,
    };
    let first = format!("{FOLDER}/{name}.{FILE_EXTENSION}");
    let others = (2..).map(|number| format!("{FOLDER}/{name} {number}.{FILE_EXTENSION}"));
    let mut paths = std::iter::once(first).chain(others);
    paths.find(|path| is_free(path)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_file_never_replaces_another_one() {
        let taken = ["meshes/Cube.mesh", "meshes/Cube 2.mesh"];
        let path = |name| first_free(name, |path| !taken.contains(&path));
        assert_eq!(path("Cube"), "meshes/Cube 3.mesh");
        assert_eq!(path("Tête/../a:b"), "meshes/Têteab.mesh");
        assert_eq!(path("?"), "meshes/mesh.mesh");
    }
}
