//! Materials read from the files of a project.

use edit_mesh_types::{EditMesh, EditableMesh, StoredMesh};
use engine::Engine;
use engine_api::ecs::{Entity, World};
use engine_api::{Assets, Command, Tasks};
use material_types::{FileState, MaterialFile, MaterialFiles, PutImage, PutMaterial, encode_image};
use scene_types::{Image, Material, MeshInstance, Wrap};
use std::sync::Arc;
use std::time::Duration;
use tempfile::TempDir;

const MATERIAL: &str = "materials/Paint.material";
const IMAGE: &str = "textures/Paint.png";

struct Game {
    engine: Engine,
    folder: TempDir,
}

impl Game {
    /// With an object that has the material.
    fn new() -> (Self, Entity) {
        let folder = tempfile::tempdir().unwrap();
        for name in ["materials", "textures"] {
            std::fs::create_dir(folder.path().join(name)).unwrap();
        }
        let mut engine = Engine::default();
        let plugins = [&scene::ENGINE_PLUGIN, &material::ENGINE_PLUGIN];
        let plugins = plugins.map(|plugin| (plugin.create)()).into();
        engine.install(plugins).unwrap();
        engine.world().resource_mut::<Assets>().unwrap().folder = folder.path().to_owned();
        let object = MeshInstance {
            mesh: String::new(),
            material: MATERIAL.to_owned(),
        };
        let object = engine.world_mut().spawn(object).unwrap();
        (Self { engine, folder }, object)
    }

    /// Changes a file, as another program would.
    ///
    /// # Arguments
    ///
    /// * `path` - The file, from the folder of the project.
    /// * `content` - The new content of the file.
    fn write(&self, path: &str, content: &[u8]) {
        std::fs::write(self.folder.path().join(path), content).unwrap();
        self.assets(Assets::files_changed);
    }

    /// Changes the image, as another program would.
    ///
    /// # Arguments
    ///
    /// * `value` - The level of every pixel.
    fn write_image(&self, value: u8) {
        let image = Image::filled([2, 2], [value; 4]).unwrap();
        self.write(IMAGE, &encode_image(IMAGE, &image).unwrap());
    }

    /// Until everything is read.
    fn update(&mut self) {
        for _ in 0..4 {
            self.engine.update(Duration::from_millis(16));
            self.world().resource::<Tasks>().unwrap().wait();
        }
    }

    fn world(&self) -> &World {
        self.engine.world()
    }

    /// Looks at the assets, or changes them.
    ///
    /// # Arguments
    ///
    /// * `change` - Gets the assets.
    fn assets<R>(&self, change: impl FnOnce(&mut Assets) -> R) -> R {
        change(&mut self.world().resource_mut::<Assets>().unwrap())
    }

    fn roughness(&self) -> f32 {
        self.assets(|assets| assets.get::<Material>(MATERIAL).unwrap().roughness)
    }

    fn first_byte(&self) -> u8 {
        self.assets(|assets| assets.get::<Image>(IMAGE).unwrap().pixels()[0])
    }
}

/// The file of a material with an image.
///
/// # Arguments
///
/// * `roughness` - From 0 to 1.
fn paint(roughness: f32) -> String {
    let image = r#"{"path": "textures/Paint.png", "wrap": ["clamp", "mirror"]}"#;
    format!(r#"{{"roughness": {roughness}, "images": {{"color": {image}}}}}"#)
}

#[test]
fn a_material_comes_with_its_images_and_follows_the_disk() {
    let (mut game, _) = Game::new();
    game.write(MATERIAL, paint(0.25).as_bytes());
    game.write_image(50);
    game.update();
    assert_eq!(game.roughness(), 0.25);
    assert_eq!(game.first_byte(), 50);
    let wrap = |game: &Game| game.assets(|it| it.get::<Image>(IMAGE).unwrap().wrap);
    assert_eq!(wrap(&game), [Wrap::Clamp, Wrap::Mirror]);

    let new = paint(0.75).replace("clamp", "repeat");
    game.write(MATERIAL, new.as_bytes());
    game.write_image(60);
    game.update();
    assert_eq!(game.roughness(), 0.75);
    assert_eq!(game.first_byte(), 60);
    assert_eq!(wrap(&game), [Wrap::Repeat, Wrap::Mirror]);
}

#[test]
fn a_file_that_did_not_change_is_not_replaced() {
    let (mut game, _) = Game::new();
    game.write(MATERIAL, paint(0.25).as_bytes());
    game.write_image(50);
    game.update();
    let origins = |assets: &mut Assets| {
        (
            assets.origin::<Material>(MATERIAL),
            assets.origin::<Image>(IMAGE),
        )
    };
    let old = game.assets(origins);
    game.assets(Assets::files_changed);
    game.update();
    assert_eq!(game.assets(origins), old);
}

/// It is only read again once the user gives it up.
#[test]
fn what_the_user_changed_wins_over_the_disk() {
    let (mut game, _) = Game::new();
    game.write(MATERIAL, paint(0.25).as_bytes());
    game.update();
    let change = PutMaterial {
        path: MATERIAL.to_owned(),
        material: Some(Material {
            roughness: 0.5,
            ..Material::default()
        }),
    };
    Box::new(change).apply(game.engine.world_mut()).unwrap();
    game.write(MATERIAL, paint(0.75).as_bytes());
    game.update();
    assert_eq!(game.roughness(), 0.5);
    let world = game.world();
    let mut files = world.resource_mut::<MaterialFiles>().unwrap();
    files.forget_changes(&mut world.resource_mut::<Assets>().unwrap());
    drop(files);
    game.update();
    assert_eq!(game.roughness(), 0.75);
}

#[test]
fn a_file_that_cannot_be_read_is_tried_again() {
    let (mut game, _) = Game::new();
    game.update();
    let is_failed = |game: &Game| {
        let files = game.world().resource::<MaterialFiles>().unwrap();
        matches!(files.state(MATERIAL), Some(FileState::Failed(_)))
    };
    assert!(is_failed(&game));
    game.write(MATERIAL, b"{");
    game.update();
    assert!(is_failed(&game));
    game.write(MATERIAL, paint(0.25).as_bytes());
    game.update();
    assert!(!is_failed(&game));
    assert_eq!(game.roughness(), 0.25);
}

/// The user gives a material to a mesh before choosing its faces.
#[test]
fn the_materials_of_a_mesh_are_read_even_if_no_face_has_them() {
    let (mut game, object) = Game::new();
    assert!(game.engine.world_mut().despawn(object));
    game.write(MATERIAL, paint(0.25).as_bytes());
    game.write_image(50);
    let mut mesh = EditMesh::default();
    mesh.set_materials(vec![MATERIAL.to_owned()]);
    let path = "meshes/Cube.mesh";
    game.assets(|assets| assets.insert(path, StoredMesh(Arc::new(mesh))));
    let object = EditableMesh {
        path: path.to_owned(),
    };
    game.engine.world_mut().spawn(object).unwrap();
    game.update();
    assert_eq!(game.roughness(), 0.25);
    assert_eq!(game.first_byte(), 50);
}

/// A plugin that starts again knows nothing, but the assets are still there.
#[test]
fn what_the_user_changed_stays_when_the_plugin_starts_again() {
    let (mut game, _) = Game::new();
    game.write(MATERIAL, paint(0.25).as_bytes());
    game.write_image(50);
    game.update();
    let change = PutMaterial {
        path: MATERIAL.to_owned(),
        material: Some(Material {
            roughness: 0.5,
            ..Material::default()
        }),
    };
    Box::new(change).apply(game.engine.world_mut()).unwrap();
    let world = game.engine.world_mut();
    world.insert_resource(MaterialFiles::default());
    game.update();
    assert_eq!(game.roughness(), 0.5);
    let files = game.world().resource::<MaterialFiles>().unwrap();
    let changed = game.assets(|assets| files.changed(assets)).unwrap();
    let changed: Vec<_> = changed.iter().map(|(path, _)| path.as_str()).collect();
    assert_eq!(changed, [MATERIAL]);
}

/// The image of a material is only known once the material is read.
#[test]
fn a_game_that_settles_has_the_images_of_its_materials() {
    let (mut game, _) = Game::new();
    game.write(MATERIAL, paint(0.25).as_bytes());
    game.write_image(50);
    let failures = game.engine.settle();
    assert!(failures.is_empty(), "{failures:?}");
    assert_eq!(game.roughness(), 0.25);
    let is_read = game.assets(|assets| assets.get::<Image>(IMAGE).is_some());
    assert!(is_read, "the image of the material is not read");
    assert_eq!(game.first_byte(), 50);
}

/// The user changes how an image is used, which only the materials that are read follow.
#[test]
fn another_material_leaves_an_image_as_the_user_uses_it() {
    const OTHER: &str = "materials/Other.material";
    let (mut game, _) = Game::new();
    for path in [MATERIAL, OTHER] {
        game.write(path, paint(0.25).as_bytes());
    }
    game.write_image(50);
    game.update();
    let (material, mut image) = game.assets(|assets| {
        let material = assets.get::<Material>(MATERIAL).unwrap().clone();
        (material, assets.get::<Image>(IMAGE).unwrap().clone())
    });
    image.wrap = [Wrap::Repeat; 2];
    let image = PutImage {
        path: IMAGE.to_owned(),
        image: Some(image),
    };
    let material = PutMaterial {
        path: MATERIAL.to_owned(),
        material: Some(material),
    };
    let world = game.engine.world_mut();
    Box::new(image).apply(world).unwrap();
    Box::new(material).apply(world).unwrap();
    let object = MeshInstance {
        mesh: String::new(),
        material: OTHER.to_owned(),
    };
    world.spawn(object).unwrap();
    game.update();
    let is_read = game.assets(|assets| assets.get::<Material>(OTHER).is_some());
    assert!(is_read);
    let wrap = game.assets(|assets| assets.get::<Image>(IMAGE).unwrap().wrap);
    assert_eq!(wrap, [Wrap::Repeat; 2]);
    let files = game.world().resource::<MaterialFiles>().unwrap();
    let changed = game.assets(|assets| files.changed(assets)).unwrap();
    let written = changed.iter().find(|(path, _)| path == MATERIAL);
    let written = MaterialFile::parse(&written.expect("it is saved").1).unwrap();
    assert_eq!(written.images().next().unwrap().1.wrap, [Wrap::Repeat; 2]);
}
