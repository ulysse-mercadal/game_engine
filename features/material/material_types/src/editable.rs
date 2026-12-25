//! Makes materials that the user can change, from nothing or from those of a model.

use crate::{
    EXTENSION, IMAGE_FOLDER, MATERIAL_FOLDER, PutImage, PutMaterial, image_paths, is_material_file,
};
use engine_api::ecs::Entity;
use engine_api::{Assets, Batch, Command, SetComponent};
use scene_types::{Image, Material, MaterialImages, MeshInstance};
use std::collections::BTreeMap;

/// Whether the user can change this material: those of a model are read again with it.
pub fn is_editable(material: &str) -> bool {
    is_material_file(material)
}

/// The objects that have a material, among all of them.
pub fn users_of<'a>(
    objects: impl IntoIterator<Item = (Entity, &'a MeshInstance)>,
    material: &str,
) -> Vec<(Entity, MeshInstance)> {
    let objects = objects.into_iter();
    let users = objects.filter(|(_, object)| object.material == material);
    users.map(|(entity, it)| (entity, it.clone())).collect()
}

/// A material to add to the project.
pub struct NewMaterial {
    pub path: String,
    pub material: Material,
    /// Adds it, with what it needs, and gives it to its objects.
    pub changes: Batch,
}

/// Gives the objects a copy of their material that is a file of the project, with its images.
pub fn make_editable(
    assets: &Assets,
    users: &[(Entity, MeshInstance)],
    material: &str,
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
        // Models often give them a number alone.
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
    changes.extend(assign(users, &path));
    NewMaterial {
        path,
        material: copy,
        changes: Batch(changes),
    }
}

/// Gives a new material to an object.
pub fn new_material(assets: &Assets, object: Entity, instance: &MeshInstance) -> NewMaterial {
    let path = free_path(assets, MATERIAL_FOLDER, "Material", EXTENSION);
    let material = Material::default();
    let mut changes: Vec<Box<dyn Command>> = vec![Box::new(PutMaterial {
        path: path.clone(),
        material: Some(material.clone()),
    })];
    changes.extend(assign(&[(object, instance.clone())], &path));
    NewMaterial {
        path,
        material,
        changes: Batch(changes),
    }
}

fn assign(users: &[(Entity, MeshInstance)], material: &str) -> Vec<Box<dyn Command>> {
    let changes = users.iter().map(|(entity, instance)| -> Box<dyn Command> {
        let instance = MeshInstance {
            material: material.to_owned(),
            ..instance.clone()
        };
        Box::new(SetComponent::new(*entity, &instance))
    });
    changes.collect()
}

/// An image that is missing keeps its name, so that the user is told about it.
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
fn short_name(name: &str) -> &str {
    let last = name.rsplit(['/', '#']).next().unwrap_or(name);
    last.rsplit_once('.').map_or(last, |(start, _)| start)
}

/// A path that no asset and no file has. It looks like `name`.
pub fn free_path(assets: &Assets, folder: &str, name: &str, extension: &str) -> String {
    free_path_among(assets, folder, name, extension, [])
}

fn free_path_among<'a>(
    assets: &Assets,
    folder: &str,
    name: &str,
    extension: &str,
    taken: impl IntoIterator<Item = &'a String> + Clone,
) -> String {
    let name = file_name(name);
    let is_free = |path: &String| {
        assets.get::<Image>(path).is_none()
            && assets.get::<Material>(path).is_none()
            && !taken.clone().into_iter().any(|other| other == path)
            && !assets.folder.join(path).exists()
    };
    let numbered = (2..).map(|number| format!("{folder}/{name} {number}.{extension}"));
    let mut paths = std::iter::once(format!("{folder}/{name}.{extension}")).chain(numbered);
    paths.find(is_free).expect("there is always another number")
}

/// Without what a file cannot have in its name.
fn file_name(name: &str) -> String {
    let is_refused = |letter: char| letter.is_control() || r#"/\:*?"<>|."#.contains(letter);
    let name = name.replace(is_refused, "_");
    match name.trim() {
        "" => "Untitled".to_owned(),
        name => name.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MaterialFiles;
    use engine_api::ecs::World;

    const WOOD: &str = "models/crate.gltf#material/Wood";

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

    #[test]
    fn a_copy_of_a_material_has_its_own_files() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::create_dir(folder.path().join("materials")).unwrap();
        std::fs::write(folder.path().join("materials/Wood.material"), "").unwrap();
        let (mut world, entity) = world(folder.path());
        let query = world.query::<(Entity, &MeshInstance)>();
        let users = users_of(query.iter(), WOOD);
        drop(query);
        let new = make_editable(&world.resource::<Assets>().unwrap(), &users, WOOD);
        let (path, change) = (new.path, new.changes);
        assert_eq!(
            path, "materials/Wood 2.material",
            "the disk has the first name"
        );
        let undo = Box::new(change).apply(&mut world).unwrap();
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
