//! The files of materials and of their images.

use asset_editor_types::AssetKind;
use editor_api::ui_kit::Icon;
use editor_api::{SavedFile, SavesFiles, WorldView};
use engine_api::Assets;
use engine_api::ecs::World;
use material_types::{EXTENSION, MaterialFiles};

/// Saves those that the user changed.
pub struct SavedMaterials;

impl SavesFiles for SavedMaterials {
    fn files(&self, world: WorldView) -> Result<Vec<SavedFile>, String> {
        let resources = (
            world.resource::<MaterialFiles>(),
            world.resource::<Assets>(),
        );
        let (Some(files), Some(assets)) = resources else {
            return Ok(Vec::new());
        };
        let changed = files.changed(&assets)?.into_iter();
        let changed = changed.map(|(path, content)| SavedFile { path, content });
        Ok(changed.collect())
    }

    fn saved(&self, world: &mut World, written: &[SavedFile]) {
        let resources = (
            world.resource_mut::<MaterialFiles>(),
            world.resource::<Assets>(),
        );
        if let (Some(mut files), Some(assets)) = resources {
            let written = written.iter().map(|file| (&*file.path, &*file.content));
            files.mark_saved(&assets, written);
        }
    }

    fn forget_changes(&self, world: &mut World) {
        let resources = (
            world.resource_mut::<MaterialFiles>(),
            world.resource_mut::<Assets>(),
        );
        if let (Some(mut files), Some(mut assets)) = resources {
            files.forget_changes(&mut assets);
        }
    }
}

/// Materials, among the files of the project.
pub struct MaterialKind;

impl MaterialKind {
    pub const ID: &str = "material.file";
}

impl AssetKind for MaterialKind {
    fn id(&self) -> &'static str {
        Self::ID
    }

    fn label(&self) -> &'static str {
        "Materials"
    }

    fn icon(&self) -> Icon {
        Icon::Material
    }

    fn extensions(&self, _: WorldView) -> Vec<String> {
        vec![EXTENSION.to_owned()]
    }
}
