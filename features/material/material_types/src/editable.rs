//! Makes materials that the user can change, from nothing or from those of a model.

use crate::{
    EXTENSION, IMAGE_FOLDER, MATERIAL_FOLDER, PutImage, PutMaterial, image_paths, is_material_file,
};
use engine_api::ecs::{Entity, World};
use engine_api::{Assets, Batch, Command, CommandError};
use scene_types::{Image, Material, MaterialImages};
use std::collections::{BTreeMap, BTreeSet};

/// Bytes of the name of a new file. Disks refuse more than 255, with the number and the extension.
const LONGEST_NAME: usize = 200;

/// Whether the user can change this material: those of a model are read again with it.
///
/// # Arguments
///
/// * `material` - Its name.
pub fn is_editable(material: &str) -> bool {
    is_material_file(material)
}

/// A material to add to the project.
pub struct NewMaterial {
    pub path: String,
    pub material: Material,
    /// Adds it, with what it needs, and gives it to its objects.
    pub changes: Batch,
}

/// A change that leaves the selection as it is. The objects that share a material are not what the
/// user works on.
struct Unseen(Box<dyn Command>);

impl Command for Unseen {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        Ok(Box::new(Self(self.0.apply(world)?)))
    }

    fn bytes(&self) -> usize {
        self.0.bytes()
    }

    fn restores(&self) -> Option<Vec<(Entity, &str)>> {
        self.0.restores()
    }

    fn is_done(&self, world: &World) -> bool {
        self.0.is_done(world)
    }
}

/// Adds a copy of a material that is a file of the project, with its images. The name of the
/// material comes first in the name of its images, because models often give them a number alone.
///
/// # Arguments
///
/// * `assets` - The files of the project that are loaded.
/// * `material` - The name of the material to copy.
/// * `assign` - Gives the copy to what uses the material, from its path.
pub fn make_editable(
    assets: &Assets,
    material: &str,
    assign: impl FnOnce(&str) -> Vec<Box<dyn Command>>,
) -> NewMaterial {
    let path = free_path(assets, MATERIAL_FOLDER, short_name(material), EXTENSION);
    let mut copy = assets
        .get::<Material>(material)
        .cloned()
        .unwrap_or_default();
    let mut changes: Vec<Box<dyn Command>> = Vec::new();
    let names: Vec<_> = image_paths(&copy.images)
        .into_iter()
        .map(str::to_owned)
        .collect();
    let mut copies = BTreeMap::new();
    for name in names {
        let Some(image) = assets.get::<Image>(&name) else {
            continue;
        };
        let label = format!("{} {}", short_name(material), short_name(&name));
        let copy = free_path_among(assets, IMAGE_FOLDER, &label, "png", copies.values());
        changes.push(Box::new(PutImage {
            path: copy.clone(),
            image: Some(image.clone()),
        }));
        copies.insert(name, copy);
    }
    rename_images(&mut copy.images, &copies);
    changes.push(Box::new(PutMaterial {
        path: path.clone(),
        material: Some(copy.clone()),
    }));
    changes.push(Box::new(Unseen(Box::new(Batch(assign(&path))))));
    NewMaterial {
        path,
        material: copy,
        changes: Batch(changes),
    }
}

/// Adds a plain material that is a file of the project.
///
/// # Arguments
///
/// * `assets` - The files of the project that are loaded.
/// * `assign` - Gives it to what will use it, from its path.
pub fn new_material(
    assets: &Assets,
    assign: impl FnOnce(&str) -> Vec<Box<dyn Command>>,
) -> NewMaterial {
    let path = free_path(assets, MATERIAL_FOLDER, "Material", EXTENSION);
    let material = Material::default();
    let mut changes: Vec<Box<dyn Command>> = vec![Box::new(PutMaterial {
        path: path.clone(),
        material: Some(material.clone()),
    })];
    changes.extend(assign(&path));
    NewMaterial {
        path,
        material,
        changes: Batch(changes),
    }
}

/// An image that is missing keeps its name, so that the user is told about it.
///
/// # Arguments
///
/// * `images` - Those of the material. They are changed.
/// * `names` - The new name of each image.
fn rename_images(images: &mut MaterialImages, names: &BTreeMap<String, String>) {
    let all = [
        &mut images.color,
        &mut images.roughness_metallic,
        &mut images.normal,
        &mut images.occlusion,
        &mut images.emission,
    ];
    for name in all.into_iter().flatten() {
        if let Some(new) = names.get(name) {
            name.clone_from(new);
        }
    }
}

/// What comes last in the name of an asset, without the extension of a file.
///
/// # Arguments
///
/// * `name` - A path, or a part of a model.
fn short_name(name: &str) -> &str {
    let last = name.rsplit(['/', '#']).next().unwrap_or(name);
    last.rsplit_once('.').map_or(last, |(start, _)| start)
}

/// A path that no asset and no file has, even with other capitals. It looks like `name`.
///
/// # Arguments
///
/// * `assets` - The files of the project that are loaded.
/// * `folder` - Where the file will be, in the folder of the project.
/// * `name` - What it should look like.
/// * `extension` - Without the dot.
pub fn free_path(assets: &Assets, folder: &str, name: &str, extension: &str) -> String {
    free_path_among(assets, folder, name, extension, [])
}

/// The same, when other paths are taken too.
///
/// # Arguments
///
/// * `assets` - The files of the project that are loaded.
/// * `folder` - Where the file will be, in the folder of the project.
/// * `name` - What it should look like.
/// * `extension` - Without the dot.
/// * `taken` - The paths to avoid.
fn free_path_among<'a>(
    assets: &'a Assets,
    folder: &str,
    name: &str,
    extension: &str,
    taken: impl IntoIterator<Item = &'a String>,
) -> String {
    let name = file_name(name);
    let images = assets.names::<Image>().into_iter();
    let known = images.chain(assets.names::<Material>());
    let known = known.chain(taken.into_iter().map(String::as_str));
    let known: BTreeSet<_> = known.map(str::to_lowercase).collect();
    let is_free =
        |path: &String| !known.contains(&path.to_lowercase()) && !assets.folder.join(path).exists();
    let numbered = (2..).map(|number| format!("{folder}/{name} {number}.{extension}"));
    let mut paths = std::iter::once(format!("{folder}/{name}.{extension}")).chain(numbered);
    paths.find(is_free).expect("there is always another number")
}

/// A name without what a file cannot have in its own.
///
/// # Arguments
///
/// * `name` - Any text.
fn file_name(name: &str) -> String {
    let is_refused = |letter: char| letter.is_control() || r#"/\:*?"<>|."#.contains(letter);
    let name = name.replace(is_refused, "_");
    let name = name.trim();
    match name[..name.floor_char_boundary(LONGEST_NAME)].trim_end() {
        "" => "Untitled".to_owned(),
        name => name.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MaterialFiles;
    use engine_api::SetComponent;
    use engine_api::ecs::{Entity, World};
    use scene_types::MeshInstance;

    const WOOD: &str = "models/crate.gltf#material/Wood";

    /// A scene with an object that has a material.
    ///
    /// # Arguments
    ///
    /// * `folder` - The folder of the project.
    fn world(folder: &std::path::Path) -> (World, Entity) {
        let mut world = World::new();
        let mut assets = Assets::default();
        assets.folder = folder.to_owned();
        let image = Image::filled([1, 1], [7; 4]).unwrap();
        assets.insert("models/crate.gltf#image/planks", image.clone());
        assets.insert("models/crate.gltf#image/a/planks", image);
        let images = MaterialImages {
            color: Some("models/crate.gltf#image/planks".to_owned()),
            normal: Some("models/crate.gltf#image/a/planks".to_owned()),
            occlusion: Some("missing".to_owned()),
            ..MaterialImages::default()
        };
        let material = Material {
            roughness: 0.3,
            images,
            ..Material::default()
        };
        assets.insert(WOOD, material);
        world.insert_resource(assets);
        world.insert_resource(MaterialFiles::default());
        let object = MeshInstance {
            mesh: "mesh".to_owned(),
            material: WOOD.to_owned(),
        };
        let entity = world.spawn(object).unwrap();
        (world, entity)
    }

    /// Some disks do not tell `Wood` from `wood`, and refuse names of more than 255 bytes.
    #[test]
    fn a_new_name_works_on_every_disk() {
        let folder = tempfile::tempdir().unwrap();
        let mut assets = Assets::default();
        assets.folder = folder.path().to_owned();
        assets.insert("materials/Wood.material", Material::default());
        let path = free_path(&assets, MATERIAL_FOLDER, "wood", EXTENSION);
        assert_eq!(path, "materials/wood 2.material");
        let path = free_path(&assets, MATERIAL_FOLDER, &"é".repeat(300), EXTENSION);
        std::fs::create_dir(folder.path().join(MATERIAL_FOLDER)).unwrap();
        std::fs::write(folder.path().join(path), "").unwrap();
    }

    #[test]
    fn a_copy_of_a_material_has_its_own_files() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::create_dir(folder.path().join("materials")).unwrap();
        std::fs::write(folder.path().join("materials/Wood.material"), "").unwrap();
        let (mut world, entity) = world(folder.path());
        let assign = |path: &str| -> Vec<Box<dyn Command>> {
            let mut object = world.get::<MeshInstance>(entity).unwrap().clone();
            path.clone_into(&mut object.material);
            vec![Box::new(SetComponent::new(entity, &object))]
        };
        let new = make_editable(&world.resource::<Assets>().unwrap(), WOOD, assign);
        let (path, change) = (new.path, new.changes);
        assert_eq!(
            path, "materials/Wood 2.material",
            "the disk has the first name"
        );
        assert_eq!(change.targets(), []);
        let undo = Box::new(change).apply(&mut world).unwrap();
        assert_eq!(undo.targets(), []);
        assert_eq!(world.get::<MeshInstance>(entity).unwrap().material, path);
        {
            let assets = world.resource::<Assets>().unwrap();
            let copy = assets.get::<Material>(&path).unwrap();
            assert_eq!(copy.roughness, 0.3);
            let mut names = [&copy.images.color, &copy.images.normal].map(Option::as_deref);
            names.sort();
            assert_eq!(
                names,
                [
                    Some("textures/Wood planks 2.png"),
                    Some("textures/Wood planks.png")
                ]
            );
            assert_eq!(copy.images.occlusion.as_deref(), Some("missing"));
            assert!(assets.get::<Image>("textures/Wood planks 2.png").is_some());
        }
        undo.apply(&mut world).unwrap();
        assert_eq!(world.get::<MeshInstance>(entity).unwrap().material, WOOD);
        let files = world.resource::<MaterialFiles>().unwrap();
        assert_eq!(files.paths().count(), 0);
    }
}
