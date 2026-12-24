//! Draws small scenes with every graphics API of the machine and checks the pixels.

use engine::Engine;
use engine_api::Assets;
use engine_api::ecs::Entity;
use glam::Vec3;
use light_types::{DirectionalLight, MAX_LIGHTS, PointLight};
use render::{Gpu, Renderer, ShaderFolder};
use render_api::{Pipeline, Value};
use scene_types::{Camera, Material, Mesh, MeshInstance, Transform};
use std::path::{Path, PathBuf};
use std::time::Duration;

const SIZE: [u32; 2] = [160, 120];
const CENTER: [u32; 2] = [80, 60];

struct Studio {
    gpu: &'static Gpu,
    engine: Engine,
    renderer: Renderer,
}

impl Studio {
    /// A world without anything, drawn with the default pipeline of games.
    fn new(gpu: &'static Gpu) -> Self {
        let mut engine = Engine::default();
        let plugins = vec![
            (shader_pass::ENGINE_PLUGIN.create)(),
            (scene::ENGINE_PLUGIN.create)(),
            (light::ENGINE_PLUGIN.create)(),
            (forward::ENGINE_PLUGIN.create)(),
        ];
        engine.install(plugins).expect("the plugins start");
        let mut renderer = Renderer::new(&gpu.adapter, gpu.device.clone(), gpu.queue.clone());
        let assets = root().join("assets");
        let text = std::fs::read_to_string(assets.join("pipelines/forward.json"));
        let pipeline = Pipeline::from_text(&text.expect("the file exists"));
        let pipeline = pipeline.expect("the pipeline is valid");
        let shaders = ShaderFolder::new(assets);
        let loaded = renderer.load(pipeline, engine.world(), &shaders, SIZE);
        loaded.expect("the pipeline works");
        Self {
            gpu,
            engine,
            renderer,
        }
    }

    /// Only leaves the light of the objects.
    fn darken(&mut self) {
        let values = ["background", "ambient"].map(|name| (name, Value::Vector(vec![0.0; 3])));
        let changed = self.renderer.set_parameters(self.engine.world(), values);
        changed.expect("the parameters exist");
    }

    fn camera(&mut self, from: Vec3) -> Entity {
        let place = Transform::at(from).looking_at(Vec3::ZERO);
        let camera = self.engine.world_mut().spawn((Camera::default(), place));
        camera.expect("the world has room")
    }

    fn material(&mut self, name: &str, material: Material) {
        self.assets(|assets| assets.insert(name, material));
    }

    fn assets(&mut self, change: impl FnOnce(&mut Assets)) {
        let assets = self.engine.world().resource_mut::<Assets>();
        change(&mut assets.expect("the engine has assets"));
    }

    fn object(&mut self, mesh: &str, material: &str, place: Transform) -> Entity {
        let instance = MeshInstance {
            mesh: mesh.to_owned(),
            material: material.to_owned(),
        };
        let object = self.engine.world_mut().spawn((instance, place));
        object.expect("the world has room")
    }

    /// Light that goes in a direction.
    fn sun(&mut self, direction: Vec3, illuminance: f32) -> Entity {
        let light = DirectionalLight {
            illuminance,
            ..DirectionalLight::default()
        };
        let place = Transform::default().looking_at(direction);
        let sun = self.engine.world_mut().spawn((light, place));
        sun.expect("the world has room")
    }

    fn render(&mut self) -> Vec<[u8; 4]> {
        let failures = self.engine.update(Duration::ZERO);
        assert!(failures.is_empty(), "{failures:?}");
        let result = self.renderer.render(self.engine.world(), SIZE);
        result.expect("the frame is drawn");
        let image = self.renderer.image().expect("an image was drawn");
        let pixels = self.gpu.read(&image.texture).expect("the pixels are read");
        let pixels = pixels.chunks_exact(4);
        pixels.map(|pixel| pixel.try_into().unwrap()).collect()
    }

    fn center(&mut self) -> [u8; 3] {
        let [x, y] = CENTER;
        let [r, g, b, _] = self.render()[(y * SIZE[0] + x) as usize];
        [r, g, b]
    }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn with_every_api(test: impl Fn(&mut Studio)) {
    for gpu in test_gpus::all() {
        let mut studio = Studio::new(gpu);
        studio.assets(|assets| {
            assets.insert("cube", Mesh::cuboid(Vec3::ONE));
            assets.insert("ball", Mesh::sphere(0.5, 32));
        });
        test(&mut studio);
    }
}

fn matte(color: Vec3) -> Material {
    Material {
        color,
        roughness: 1.0,
        ..Material::default()
    }
}

/// Gives light, and reflects none.
fn glowing(emission: Vec3) -> Material {
    Material {
        color: Vec3::ZERO,
        emission,
        ..Material::default()
    }
}

const RED: Vec3 = Vec3::new(0.5, 0.0, 0.0);
const GREEN: Vec3 = Vec3::new(0.0, 0.5, 0.0);

#[test]
fn the_closest_object_hides_the_others() {
    with_every_api(|studio| {
        studio.darken();
        studio.camera(Vec3::Z * 5.0);
        studio.material("red", glowing(RED));
        studio.material("green", glowing(GREEN));
        let front = studio.object("cube", "red", Transform::at(Vec3::Z));
        studio.object("cube", "green", Transform::at(-Vec3::Z));
        let [r, g, _] = studio.center();
        assert!(r > 150 && g == 0, "{r} {g}");
        let front = studio.engine.world_mut().get_mut::<Transform>(front);
        front.unwrap().translation = Vec3::Z * -3.0;
        let [r, g, _] = studio.center();
        assert!(g > 150 && r == 0, "{r} {g}");
    });
}

#[test]
fn a_light_only_reaches_the_faces_that_see_it() {
    with_every_api(|studio| {
        studio.darken();
        studio.camera(Vec3::Z * 5.0);
        studio.material("white", matte(Vec3::ONE));
        studio.object("cube", "white", Transform::default());
        assert_eq!(studio.center(), [0; 3]);
        let sun = studio.sun(Vec3::Z, 3.0);
        assert_eq!(studio.center(), [0; 3], "it comes from behind");
        let place = studio.engine.world_mut().get_mut::<Transform>(sun);
        *place.unwrap() = Transform::default().looking_at(-Vec3::Z);
        assert!(studio.center()[0] > 200);
    });
}

#[test]
fn a_point_light_fades_until_its_range() {
    with_every_api(|studio| {
        studio.darken();
        studio.camera(Vec3::Z * 5.0);
        studio.material("white", matte(Vec3::ONE));
        studio.object("cube", "white", Transform::default());
        let light = PointLight {
            intensity: 2.0,
            range: 4.0,
            ..PointLight::default()
        };
        let lamp = (light, Transform::default());
        let lamp = studio.engine.world_mut().spawn(lamp).unwrap();
        let mut brightness = |distance: f32| {
            let place = studio.engine.world_mut().get_mut::<Transform>(lamp);
            place.unwrap().translation = Vec3::Z * (0.5 + distance);
            studio.center()[0]
        };
        let [near, middle, far] = [1.5, 2.5, 3.5].map(&mut brightness);
        assert!(near > middle && middle > far && far > 0);
        assert_eq!(brightness(4.0), 0);
    });
}

#[test]
fn a_mirrored_object_keeps_its_front_outside() {
    with_every_api(|studio| {
        studio.darken();
        studio.camera(Vec3::Z * 5.0);
        studio.material("white", matte(Vec3::ONE));
        let mirror = Transform {
            scale: Vec3::new(-1.0, 1.0, 1.0),
            ..Transform::default()
        };
        studio.object("cube", "white", mirror);
        // The back of the cube would be in the shadow.
        studio.sun(-Vec3::Z, 3.0);
        assert!(studio.center()[0] > 200);
    });
}

#[test]
fn a_replaced_asset_shows_at_once() {
    with_every_api(|studio| {
        studio.darken();
        studio.camera(Vec3::Z * 5.0);
        studio.material("paint", glowing(RED));
        let object = studio.object("cube", "paint", Transform::default());
        assert!(studio.center()[0] > 150);
        studio.material("paint", glowing(GREEN));
        assert!(studio.center()[1] > 150);
        assert!(studio.engine.world_mut().despawn(object));
        assert_eq!(studio.center(), [0; 3]);
    });
}

#[test]
fn a_double_sided_surface_is_visible_from_behind() {
    with_every_api(|studio| {
        studio.darken();
        studio.camera(Vec3::Z * 0.1);
        for (double_sided, visible) in [(false, false), (true, true)] {
            let paint = Material {
                double_sided,
                ..glowing(RED)
            };
            studio.material("paint", paint);
            // The camera is inside.
            let inside = studio.object("cube", "paint", Transform::default());
            assert_eq!(studio.center()[0] > 150, visible);
            assert!(studio.engine.world_mut().despawn(inside));
        }
    });
}

#[test]
fn an_empty_or_crowded_scene_works() {
    with_every_api(|studio| {
        // Neither camera nor object: only the background.
        assert_ne!(studio.center(), [0; 3]);
        studio.camera(Vec3::Z * 5.0);
        studio.object("missing", "missing", Transform::default());
        studio.object("cube", "missing", Transform::default());
        let empty = Mesh::new(Vec::new(), Vec::new()).unwrap();
        studio.assets(|assets| assets.insert("empty", empty));
        studio.object("empty", "", Transform::default());
        for _ in 0..=MAX_LIGHTS {
            studio.sun(-Vec3::Z, 0.03);
        }
        assert!(studio.center()[0] > 100);
    });
}

#[test]
fn a_renderer_can_draw_several_worlds() {
    with_every_api(|studio| {
        let mut other = Studio::new(studio.gpu);
        other.assets(|assets| assets.insert("cube", Mesh::cuboid(Vec3::ONE)));
        for (studio, color) in [(&mut *studio, RED), (&mut other, GREEN)] {
            studio.camera(Vec3::Z * 5.0);
            studio.material("paint", glowing(color));
            studio.object("cube", "paint", Transform::default());
        }
        assert!(studio.center()[0] > 150);
        std::mem::swap(&mut studio.engine, &mut other.engine);
        assert!(studio.center()[1] > 150);
    });
}

#[test]
fn the_last_of_equal_cameras_is_used() {
    with_every_api(|studio| {
        studio.darken();
        let first = studio.camera(Vec3::Z * -5.0);
        studio.camera(Vec3::Z * 50.0);
        studio.camera(Vec3::Z * 5.0);
        studio.material("red", glowing(RED));
        studio.object("cube", "red", Transform::at(Vec3::Z * 4.0));
        studio.object("cube", "red", Transform::at(Vec3::Z * -4.0));
        let before = studio.render();
        assert!(studio.engine.world_mut().despawn(first));
        assert!(before == studio.render());
    });
}

#[test]
fn far_lights_are_left_out_first() {
    with_every_api(|studio| {
        studio.darken();
        studio.camera(Vec3::Z * 5.0);
        studio.material("white", matte(Vec3::ONE));
        studio.object("cube", "white", Transform::default());
        let lamp = PointLight {
            range: 5.0,
            ..PointLight::default()
        };
        for distance in [1000.0; MAX_LIGHTS].into_iter().chain([2.0]) {
            let place = Transform::at(Vec3::Z * distance);
            studio.engine.world_mut().spawn((lamp, place)).unwrap();
        }
        assert!(studio.center()[0] > 100);
    });
}

#[test]
fn too_much_light_is_white() {
    with_every_api(|studio| {
        studio.camera(Vec3::Z * 5.0);
        studio.material("star", glowing(Vec3::INFINITY));
        studio.object("cube", "star", Transform::default());
        assert!(studio.center()[0] > 250);
    });
}

#[test]
fn a_lit_scene_looks_like_the_reference() {
    with_every_api(|studio| {
        studio.camera(Vec3::new(1.5, 2.0, 4.0));
        studio.sun(Vec3::new(-0.5, -1.0, -0.7), 3.0);
        let lamp = PointLight {
            color: Vec3::new(1.0, 0.5, 0.2),
            intensity: 4.0,
            range: 6.0,
        };
        let place = Transform::at(Vec3::new(-1.0, 1.2, 1.2));
        studio.engine.world_mut().spawn((lamp, place)).unwrap();

        studio.material("floor", matte(Vec3::splat(0.4)));
        let paint = Material {
            color: Vec3::new(0.1, 0.2, 0.7),
            roughness: 0.3,
            ..Material::default()
        };
        studio.material("paint", paint);
        let gold = Material {
            color: Vec3::new(1.0, 0.7, 0.3),
            roughness: 0.4,
            metallic: 1.0,
            ..Material::default()
        };
        studio.material("gold", gold);
        let floor = Transform {
            translation: Vec3::Y * -0.55,
            scale: Vec3::new(4.0, 0.1, 4.0),
            ..Transform::default()
        };
        studio.object("cube", "floor", floor);
        studio.object("cube", "paint", Transform::at(Vec3::X * -0.7));
        studio.object("ball", "gold", Transform::at(Vec3::X * 0.7));
        let image = studio.render();
        compare(&image, "scene");
    });
}

/// Compares an image with the one in `tests/images`. With `ENGINE_UPDATE_IMAGES`, it
/// replaces it instead.
fn compare(image: &[[u8; 4]], name: &str) {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/images");
    let path = folder.join(format!("{name}.png"));
    if std::env::var_os("ENGINE_UPDATE_IMAGES").is_some() {
        write_png(&path, image.as_flattened());
        return;
    }
    let expected = read_png(&path);
    let expected = expected.chunks_exact(4);
    assert_eq!(expected.len(), image.len());
    // Graphics cards do not put the edges of triangles at exactly the same place.
    let different = expected.zip(image).filter(|(expected, actual)| {
        let mut channels = expected.iter().zip(*actual);
        channels.any(|(a, b)| a.abs_diff(*b) > 6)
    });
    let different = different.count();
    if different * 100 > image.len() {
        let actual = std::env::temp_dir().join(format!("{name}.png"));
        write_png(&actual, image.as_flattened());
        let (actual, path) = (actual.display(), path.display());
        panic!("{different} pixels are different in {actual} and {path}");
    }
}

fn write_png(path: &Path, pixels: &[u8]) {
    let file = std::fs::File::create(path).expect("the image can be created");
    let mut encoder = png::Encoder::new(file, SIZE[0], SIZE[1]);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().expect("the image is valid");
    writer.write_image_data(pixels).expect("the image is saved");
}

fn read_png(path: &Path) -> Vec<u8> {
    let file = std::fs::File::open(path).expect("the reference exists");
    let decoder = png::Decoder::new(std::io::BufReader::new(file));
    let mut reader = decoder.read_info().expect("the reference is a PNG");
    let mut pixels = vec![0; reader.output_buffer_size().expect("it fits in memory")];
    reader
        .next_frame(&mut pixels)
        .expect("the reference is whole");
    pixels
}
