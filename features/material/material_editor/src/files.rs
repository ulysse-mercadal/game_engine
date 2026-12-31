//! The files of materials and of their images.

use asset_editor_types::AssetKind;
use editor_api::ui_kit::Icon;
use editor_api::{SavedFile, SavesFiles, WorldView};
use engine_api::Assets;
use engine_api::ecs::World;
use material_types::{EXTENSION, MaterialFiles, image_paths};
use scene_types::{Image, Material};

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

    fn lend(&self, world: WorldView, game: &mut World) {
        let resources = (
            world.resource::<MaterialFiles>(),
            world.resource::<Assets>(),
            game.resource_mut::<MaterialFiles>(),
            game.resource_mut::<Assets>(),
        );
        let (Some(files), Some(assets), Some(mut game_files), Some(mut game_assets)) = resources
        else {
            return;
        };
        for path in files.paths().filter(|path| files.is_changed(&assets, path)) {
            if let Some(material) = assets.get::<Material>(path) {
                for image in image_paths(&material.images) {
                    game_files.set_use(image, files.use_of(&assets, image));
                }
                game_assets.insert(path, material.clone());
                game_files.add(path);
            }
            if let Some(image) = assets.get::<Image>(path) {
                game_assets.insert(path, image.clone());
                game_files.add(path);
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use material_types::ImageUse;
    use scene_types::{Filter, MaterialImages, Wrap};

    /// The game reads the image by itself, but not the material that says how it is used.
    #[test]
    fn a_game_uses_the_images_of_a_changed_material_as_the_editor_does() {
        const MATERIAL: &str = "materials/a.material";
        const IMAGE: &str = "textures/a.png";
        let usage = ImageUse {
            wrap: [Wrap::Clamp; 2],
            filter: Filter::Pixelated,
        };
        let mut image = Image::filled([1, 1], [7; 4]).unwrap();
        (image.wrap, image.filter) = (usage.wrap, usage.filter);
        let images = MaterialImages {
            color: Some(IMAGE.to_owned()),
            ..MaterialImages::default()
        };
        let material = Material {
            images,
            ..Material::default()
        };
        let mut assets = Assets::default();
        assets.insert(IMAGE, image);
        assets.insert(MATERIAL, material);
        let mut files = MaterialFiles::default();
        files.set_read(&assets, IMAGE, 1, None);
        files.add(MATERIAL);
        let mut world = World::new();
        world.insert_resource(assets);
        world.insert_resource(files);
        let mut game = World::new();
        game.insert_resource(Assets::default());
        game.insert_resource(MaterialFiles::default());

        SavedMaterials.lend(WorldView::new(&world), &mut game);
        let assets = game.resource::<Assets>().unwrap();
        assert!(assets.get::<Material>(MATERIAL).is_some());
        assert!(assets.get::<Image>(IMAGE).is_none(), "it did not change");
        let files = game.resource::<MaterialFiles>().unwrap();
        assert_eq!(files.use_of(&assets, IMAGE), usage);
    }
}
