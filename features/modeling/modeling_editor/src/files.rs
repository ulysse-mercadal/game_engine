//! The files of the meshes, saved with the scene.

use asset_editor_types::{AssetKind, name_of};
use edit_mesh_types::{EditMesh, EditableMesh, FILE_EXTENSION, StoredMesh};
use editor_api::ui_kit::Icon;
use editor_api::{SavedFile, SavesFiles, WorldView};
use engine_api::ecs::World;
use engine_api::{Assets, Spawn};
use modeling_types::MeshFiles;
use scene_types::Name;
use std::collections::BTreeMap;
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

    fn saved(&self, world: &mut World, _: &[SavedFile]) {
        let changed = changed(WorldView::new(world));
        if let Some(mut files) = world.resource_mut::<MeshFiles>() {
            for (path, mesh) in changed {
                files.saved(path, mesh);
            }
        }
    }

    /// They are read again.
    fn forget_changes(&self, world: &mut World) {
        let changed = changed(WorldView::new(world));
        if let Some(mut assets) = world.resource_mut::<Assets>() {
            for path in changed.keys() {
                assets.remove::<StoredMesh>(path);
            }
        }
    }
}

fn changed(world: WorldView) -> BTreeMap<String, Arc<EditMesh>> {
    let resources = (world.resource::<MeshFiles>(), world.resource::<Assets>());
    match resources {
        (Some(files), Some(assets)) => files.changed(&assets, &world.query()),
        _ => BTreeMap::new(),
    }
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
