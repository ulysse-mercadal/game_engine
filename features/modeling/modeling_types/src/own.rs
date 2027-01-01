use edit_mesh_types::{EditMesh, EditableMesh, FILE_EXTENSION, ReplaceMesh, StoredMesh, Weights};
use engine_api::ecs::{Entity, Query, World};
use engine_api::{Assets, Batch, Command, CommandError, Extensions, RemoveComponent, SetComponent};
use scene_types::{Mesh, MeshInstance, Name};
use std::collections::BTreeSet;
use std::sync::Arc;

/// Where new meshes are saved, in the folder of the assets.
const FOLDER: &str = "meshes";
/// Bytes of the name of a new file. Disks refuse more than 255, with the number and the extension.
const LONGEST_NAME: usize = 200;
/// What Windows keeps for devices, whatever the extension.
const DEVICES: [&str; 4] = ["CON", "PRN", "AUX", "NUL"];
/// The same, with a digit from 1 to 9 after them.
const NUMBERED_DEVICES: [&str; 2] = ["COM", "LPT"];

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
    /// * `world` - Where to look.
    /// * `object` - What draws the mesh.
    /// * `mesh` - The asset of the mesh.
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
/// * `objects` - All of them.
/// * `path` - The one of the mesh.
pub fn is_shared(objects: &Query<&EditableMesh>, path: &str) -> bool {
    objects.iter().filter(|user| user.path == path).count() > 1
}

/// Gives objects a copy of their mesh, that nothing else changes. Those whose mesh is not read
/// stay as they are.
pub struct OwnMeshes(pub Vec<Entity>);

impl Command for OwnMeshes {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let assets = world.resource::<Assets>();
        let meshes = self.0.into_iter().filter_map(|object| {
            let old = world.get::<EditableMesh>(object)?;
            let mesh = assets.as_deref()?.get::<StoredMesh>(&old.path)?;
            Some((object, mesh.0.clone()))
        });
        let meshes = meshes.collect();
        drop(assets);
        Box::new(GiveMeshes(meshes)).apply(world)
    }

    fn targets(&self) -> Vec<Entity> {
        self.0.clone()
    }
}

/// Gives objects a mesh each, that nothing else changes, instead of the one they have.
pub struct GiveMeshes(pub Vec<(Entity, Arc<EditMesh>)>);

impl Command for GiveMeshes {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let mut taken: Vec<String> = Vec::new();
        let mut changes: Vec<Box<dyn Command>> = Vec::new();
        for (object, mesh) in self.0 {
            let assets = world.resource::<Assets>();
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
        self.0.iter().map(|(object, _)| *object).collect()
    }
}

/// The mesh that an object draws, ready to edit.
///
/// # Arguments
///
/// * `world` - Where to look.
/// * `object` - What draws it.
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
/// * `world` - Where the plugins are.
/// * `object` - What draws the mesh.
/// * `mesh` - The asset of the mesh.
fn weights(world: &World, object: Entity, mesh: &str) -> Option<Weights> {
    let extensions = world.resource::<Extensions>()?;
    let mut sources = extensions.get::<WeightSources>();
    sources.find_map(|source| source.call(|it| it.weights(world, object, mesh))?)
}

/// A path that no mesh has, on the disk or in memory, even with other capitals.
///
/// # Arguments
///
/// * `assets` - Those of the world.
/// * `name` - What the user calls it.
/// * `taken` - The paths that were just given.
pub fn free_path(assets: Option<&Assets>, name: &str, taken: &[String]) -> String {
    let is_free = free(assets, taken);
    let path = paths(name).find(|path| is_free(path));
    path.unwrap_or_default()
}

/// The same for several meshes, that get different paths.
///
/// # Arguments
///
/// * `assets` - Those of the world.
/// * `name` - What the user calls them.
/// * `count` - How many there are.
pub fn free_paths(assets: Option<&Assets>, name: &str, count: usize) -> Vec<String> {
    let is_free = free(assets, &[]);
    let paths = paths(name).filter(|path| is_free(path));
    paths.take(count).collect()
}

/// Tells whether no mesh has a path.
///
/// # Arguments
///
/// * `assets` - Those of the world.
/// * `taken` - The paths that were just given.
fn free(assets: Option<&Assets>, taken: &[String]) -> impl Fn(&str) -> bool {
    let known = assets.map(|assets| assets.names::<StoredMesh>());
    let known = known.into_iter().flatten();
    let known = known.chain(taken.iter().map(String::as_str));
    let known = known.map(str::to_lowercase);
    let known: BTreeSet<_> = known.chain(on_disk(assets)).collect();
    move |path| {
        let is_on_disk = assets.is_some_and(|it| it.folder.join(path).exists());
        !known.contains(&path.to_lowercase()) && !is_on_disk
    }
}

/// The paths of the files that are with the meshes, in lowercase.
///
/// # Arguments
///
/// * `assets` - Those of the world.
fn on_disk(assets: Option<&Assets>) -> impl Iterator<Item = String> + use<> {
    let files = assets.and_then(|it| it.folder.join(FOLDER).read_dir().ok());
    let files = files.into_iter().flatten().flatten();
    files.map(|file| format!("{FOLDER}/{}", file.file_name().display()).to_lowercase())
}

/// Whether Windows refuses files with a name, because it is the one of a device.
///
/// # Arguments
///
/// * `name` - The name, without extension.
fn is_device(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    let is_numbered = |device: &str| {
        let number = name.strip_prefix(device);
        number.is_some_and(|it| matches!(it.as_bytes(), [b'1'..=b'9']))
    };
    DEVICES.contains(&name.as_str()) || NUMBERED_DEVICES.into_iter().any(is_numbered)
}

/// The paths that a mesh can have, the best one first. They leave out what some disks refuse.
///
/// # Arguments
///
/// * `name` - What the user calls it.
fn paths(name: &str) -> impl Iterator<Item = String> + use<> {
    let allowed = |it: char| it.is_alphanumeric() || matches!(it, ' ' | '-' | '_');
    let name: String = name.chars().filter(|it| allowed(*it)).collect();
    let name = name.trim();
    let name = match name[..name.floor_char_boundary(LONGEST_NAME)].trim_end() {
        "" => "mesh".to_owned(),
        name => name.to_owned(),
    };
    let first = (!is_device(&name)).then(|| format!("{FOLDER}/{name}.{FILE_EXTENSION}"));
    let others = (2..).map(move |number| format!("{FOLDER}/{name} {number}.{FILE_EXTENSION}"));
    first.into_iter().chain(others)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_file_never_replaces_another_one() {
        let taken = ["meshes/Cube.mesh", "meshes/Cube 2.mesh"];
        let path = |name| paths(name).find(|path| !taken.contains(&path.as_str()));
        let path = |name| path(name).unwrap();
        assert_eq!(path("Cube"), "meshes/Cube 3.mesh");
        assert_eq!(path("Tête/../a:b"), "meshes/Têteab.mesh");
        assert_eq!(path("?"), "meshes/mesh.mesh");
    }

    /// Some disks do not tell `Cube` from `cube`, and refuse names of more than 255 bytes.
    #[test]
    fn a_new_name_works_on_every_disk() {
        let folder = tempfile::tempdir().unwrap();
        let mut assets = Assets::default();
        assets.folder = folder.path().to_owned();
        assets.insert("meshes/Cube.mesh", StoredMesh::default());
        let path = free_path(Some(&assets), "cube", &[]);
        assert_eq!(path, "meshes/cube 2.mesh");
        let taken = ["meshes/Ball.mesh".to_owned()];
        assert_eq!(free_path(None, "ball", &taken), "meshes/ball 2.mesh");
        let path = free_path(Some(&assets), &"é".repeat(300), &[]);
        std::fs::create_dir(folder.path().join(FOLDER)).unwrap();
        std::fs::write(folder.path().join(path), "").unwrap();
    }

    /// The mesh of another scene is on the disk, but not in memory.
    #[test]
    fn a_new_name_is_not_the_one_of_a_file_with_other_capitals() {
        let folder = tempfile::tempdir().unwrap();
        let mut assets = Assets::default();
        assets.folder = folder.path().to_owned();
        std::fs::create_dir(folder.path().join(FOLDER)).unwrap();
        std::fs::write(folder.path().join("meshes/Cube.mesh"), "").unwrap();
        let path = free_path(Some(&assets), "cube", &[]);
        assert_eq!(path, "meshes/cube 2.mesh");
        let paths = free_paths(Some(&assets), "cube", 2);
        assert_eq!(paths, ["meshes/cube 2.mesh", "meshes/cube 3.mesh"]);
    }

    #[test]
    fn a_new_name_is_not_the_one_of_a_device() {
        let first = |name| paths(name).next().unwrap();
        assert_eq!(first("Con"), "meshes/Con 2.mesh");
        assert_eq!(first("aux"), "meshes/aux 2.mesh");
        assert_eq!(first("COM1"), "meshes/COM1 2.mesh");
        assert_eq!(first("Cone"), "meshes/Cone.mesh");
        assert_eq!(first("COM10"), "meshes/COM10.mesh");
    }
}
