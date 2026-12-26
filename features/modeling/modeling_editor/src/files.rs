//! The files of the meshes, saved with the scene.

use asset_editor_types::{AssetKind, name_of};
use edit_mesh_types::{EditMesh, EditableMesh, FILE_EXTENSION, StoredMesh};
use editor_api::ui_kit::Icon;
use editor_api::{SavedFile, SavesFiles, WorldView};
use engine_api::ecs::{Entity, World};
use engine_api::{Assets, Spawn};
use modeling_types::{
    MeshFiles, ModifiedMeshes, ReadyKey, ReadyMeshes, Recipe, describe, ready_path,
};
use scene_types::Name;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

pub struct SavedMeshes;

impl SavesFiles for SavedMeshes {
    fn files(&self, world: WorldView) -> Result<Vec<SavedFile>, String> {
        let changed = changed(world).into_iter();
        let changed = changed.map(|(path, mesh)| SavedFile {
            content: mesh.to_bytes(),
            path,
        });
        Ok(changed.collect())
    }

    fn computed(&self, world: &World, scene: &Path) -> Result<Vec<SavedFile>, String> {
        let path = ready_path(scene);
        let assets = world.resource::<Assets>();
        let is_there = assets.is_some_and(|assets| assets.folder.join(&path).exists());
        let meshes = ready_meshes(world);
        if meshes.is_empty() && !is_there {
            return Ok(Vec::new());
        }
        Ok(vec![SavedFile {
            path: path.to_string_lossy().replace('\\', "/"),
            content: meshes.to_bytes(),
        }])
    }

    fn saved(&self, world: &mut World, _: &[SavedFile]) {
        let changed = changed(WorldView::new(world));
        if let Some(mut files) = world.resource_mut::<MeshFiles>() {
            for (path, mesh) in changed {
                files.saved(path, mesh);
            }
        }
    }

    fn lend(&self, world: WorldView, game: &mut World) {
        let Some(mut assets) = game.resource_mut::<Assets>() else {
            return;
        };
        for (path, mesh) in changed(world) {
            assets.insert(path, StoredMesh(mesh));
        }
    }

    /// They are read again.
    fn forget_changes(&self, world: &mut World) {
        let resources = (
            world.resource::<MeshFiles>(),
            world.resource_mut::<Assets>(),
        );
        let (Some(files), Some(mut assets)) = resources else {
            return;
        };
        for path in files.all_changed(&assets) {
            assets.remove::<StoredMesh>(&path);
        }
    }
}

/// The meshes of the scene that are not on the disk as they are, by path.
///
/// # Arguments
///
/// * `world` - The scene.
fn changed(world: WorldView) -> BTreeMap<String, Arc<EditMesh>> {
    let resources = (world.resource::<MeshFiles>(), world.resource::<Assets>());
    match resources {
        (Some(files), Some(assets)) => files.changed(&assets, &world.query()),
        _ => BTreeMap::new(),
    }
}

/// Every mesh of the scene once its modifiers are applied. Those that are on the screen are not
/// computed again, and those that wait for a file are left out.
///
/// # Arguments
///
/// * `world` - The scene.
fn ready_meshes(world: &World) -> ReadyMeshes {
    let mut meshes = ReadyMeshes::default();
    let mut sources = BTreeMap::new();
    let modified = world.resource::<ModifiedMeshes>();
    for (object, mesh) in world.query::<(Entity, &EditableMesh)>().iter() {
        let Some(recipe) = Recipe::read(world, object) else {
            continue;
        };
        if recipe.waits_for_files() {
            continue;
        }
        let Some(steps) = describe(world, &recipe) else {
            continue;
        };
        let source = sources.entry(&mesh.path);
        let source = source.or_insert_with(|| ReadyKey::new(&recipe.source));
        let key = source.with_steps(&steps);
        if meshes.has(key) {
            continue;
        }
        let shown = modified
            .as_ref()
            .and_then(|modified| modified.0.get(&object));
        let shown = shown.filter(|shown| shown.recipe.looks_like(&recipe));
        let result = match shown {
            Some(shown) => shown.mesh.clone(),
            None => recipe.last(&recipe.run(None)).clone(),
        };
        meshes.insert(key, &recipe.source, &result);
    }
    meshes
}

/// Meshes that can be edited, among the files of the project.
pub struct MeshKind;

impl MeshKind {
    pub const ID: &str = "modeling.mesh";
}

impl AssetKind for MeshKind {
    fn id(&self) -> &'static str {
        Self::ID
    }

    fn label(&self) -> &'static str {
        "Editable meshes"
    }

    fn icon(&self) -> Icon {
        Icon::Mesh
    }

    fn extensions(&self, _: WorldView) -> Vec<String> {
        vec![FILE_EXTENSION.to_owned()]
    }

    fn spawn(&self, path: &str) -> Option<Spawn> {
        let name = name_of(path);
        let name = name.rsplit_once('.').map_or(name, |(name, _)| name);
        let mesh = EditableMesh {
            path: path.to_owned(),
        };
        Some(Spawn::default().with(&Name(name.to_owned())).with(&mesh))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_are_forgotten_even_without_their_object() {
        let mut world = World::new();
        let mut files = MeshFiles::default();
        let mut assets = Assets::default();
        for path in ["same.mesh", "changed.mesh"] {
            let mesh = Arc::new(mesh_testing::cube());
            files.saved(path, mesh.clone());
            assets.insert(path, StoredMesh(mesh));
        }
        assets.insert("changed.mesh", StoredMesh(Arc::default()));
        world.insert_resource(files);
        world.insert_resource(assets);
        SavedMeshes.forget_changes(&mut world);
        let assets = world.resource::<Assets>().unwrap();
        assert!(assets.get::<StoredMesh>("same.mesh").is_some());
        assert!(assets.get::<StoredMesh>("changed.mesh").is_none());
    }
}
