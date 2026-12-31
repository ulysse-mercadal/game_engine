//! Draws small scenes with every graphics API of the machine and checks the pixels.

use engine::Engine;
use engine_api::ecs::{ChildOf, Entity, Inactive, World};
use engine_api::{Assets, Tasks};
use glam::{Quat, Vec3};
use light_render_types::MAX_LIGHTS;
use light_types::{ACTIVE_LIGHTS, DirectionalLight, LightMask, PointLight};
use render::{Gpu, Renderer, ShaderFolder};
use render_api::wgpu::{DownlevelFlags, Features};
use render_api::{
    FrameStats, Lens, PassTime, Pipeline, RenderError, ShaderSource, Value, Viewpoint,
};
use scene_render_types::{Compression, Detail, Occlusion};
use scene_types::{
    Area, Camera, DRAWN_OBJECTS, DrawnMeshes, Filter, Hidden, IMAGE_MEMORY, Image, Layer, Material,
    MaterialImages, Mesh, MeshChange, MeshInstance, Transform, Transparency, Vertex,
};
use std::f32::consts::{FRAC_PI_2, PI};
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
    ///
    /// # Arguments
    ///
    /// * `gpu` - The card to draw with.
    fn new(gpu: &'static Gpu) -> Self {
        let mut engine = Engine::default();
        let plugins = vec![
            (shader_pass::ENGINE_PLUGIN.create)(),
            (scene::ENGINE_PLUGIN.create)(),
            (light::ENGINE_PLUGIN.create)(),
            (shadow::ENGINE_PLUGIN.create)(),
            (forward::ENGINE_PLUGIN.create)(),
        ];
        engine.install(plugins).expect("the plugins start");
        let renderer = new_renderer(gpu, &engine);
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

    /// Adds a camera that looks at the origin.
    ///
    /// # Arguments
    ///
    /// * `from` - Where it is.
    fn camera(&mut self, from: Vec3) -> Entity {
        let place = Transform::at(from).looking_at(Vec3::ZERO);
        let camera = self.engine.world_mut().spawn((Camera::default(), place));
        camera.expect("the world has room")
    }

    /// Adds a material, or replaces the one with this name.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the asset.
    /// * `material` - The material.
    fn material(&mut self, name: &str, material: Material) {
        self.assets(|assets| assets.insert(name, material));
    }

    /// Changes the assets of the scene.
    ///
    /// # Arguments
    ///
    /// * `change` - What to do with them.
    fn assets(&mut self, change: impl FnOnce(&mut Assets)) {
        let assets = self.engine.world().resource_mut::<Assets>();
        change(&mut assets.expect("the engine has assets"));
    }

    /// Adds an object.
    ///
    /// # Arguments
    ///
    /// * `mesh` - Name of its mesh.
    /// * `material` - Name of its material.
    /// * `place` - Where it is.
    fn object(&mut self, mesh: &str, material: &str, place: Transform) -> Entity {
        let instance = MeshInstance {
            mesh: mesh.to_owned(),
            material: material.to_owned(),
        };
        let object = self.engine.world_mut().spawn((instance, place));
        object.expect("the world has room")
    }

    /// Light that goes in a direction.
    ///
    /// # Arguments
    ///
    /// * `direction` - Where the light goes.
    /// * `illuminance` - How strong it is, in lux.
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
        self.render_in(SIZE)
    }

    /// Draws an image.
    ///
    /// # Arguments
    ///
    /// * `size` - The width and the height, in pixels.
    fn render_in(&mut self, size: [u32; 2]) -> Vec<[u8; 4]> {
        let failures = self.engine.update(Duration::ZERO);
        assert!(failures.is_empty(), "{failures:?}");
        let result = self.renderer.render(self.engine.world(), size);
        result.expect("the frame is drawn");
        let image = self.renderer.image().expect("an image was drawn");
        let pixels = self.gpu.read(&image.texture).expect("the pixels are read");
        let pixels = pixels.chunks_exact(4);
        pixels.map(|pixel| pixel.try_into().unwrap()).collect()
    }

    /// Waits for what is made better in the background.
    fn wait_for_later(&self) {
        let tasks = self.engine.world().resource::<Tasks>();
        tasks.expect("it is always there").wait_for_later();
    }

    fn center(&mut self) -> [u8; 3] {
        let [x, y] = CENTER;
        let [r, g, b, _] = self.render()[(y * SIZE[0] + x) as usize];
        [r, g, b]
    }
}

/// With the default pipeline of games.
///
/// # Arguments
///
/// * `gpu` - The card to draw with.
/// * `engine` - The engine whose world is drawn.
fn new_renderer(gpu: &Gpu, engine: &Engine) -> Renderer {
    let mut renderer = Renderer::new(&gpu.adapter, gpu.device.clone(), gpu.queue.clone());
    load_pipeline(&mut renderer, engine);
    renderer
}

/// Loads the default pipeline of games, even if it is already there.
///
/// # Arguments
///
/// * `renderer` - What gets it.
/// * `engine` - The engine whose world is drawn.
fn load_pipeline(renderer: &mut Renderer, engine: &Engine) {
    let assets = root().join("assets");
    let text = std::fs::read_to_string(assets.join("pipelines/forward.json"));
    let pipeline = Pipeline::from_text(&text.expect("the file exists"));
    let pipeline = pipeline.expect("the pipeline is valid");
    let shaders = ShaderFolder::new(assets);
    let loaded = renderer.load(pipeline, engine.world(), &shaders, SIZE);
    loaded.expect("the pipeline works");
}

/// A shader that fills the image.
struct WhiteShader;

impl ShaderSource for WhiteShader {
    fn read(&self, _: &str) -> Result<String, RenderError> {
        Ok("@fragment fn main() -> @location(0) vec4f { return vec4f(1.0); }".to_owned())
    }
}

/// Draws an image with a pipeline that reads nothing of the scene, then loads the default one
/// again.
///
/// # Arguments
///
/// * `studio` - What draws.
fn leave_the_scene(studio: &mut Studio) {
    let pipeline = r#"{
        "version": 1,
        "nodes": {
            "white": {
                "kind": "shader.fullscreen",
                "settings": {
                    "shader": "white",
                    "outputs": { "color": { "format": "rgba8unorm-srgb" } }
                }
            }
        },
        "output": "white.color"
    }"#;
    let pipeline = Pipeline::from_text(pipeline).expect("the pipeline is valid");
    let world = studio.engine.world();
    let loaded = studio.renderer.load(pipeline, world, &WhiteShader, SIZE);
    loaded.expect("the pipeline works");
    assert_eq!(studio.center(), [255; 3]);
    load_pipeline(&mut studio.renderer, &studio.engine);
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// Runs a test with each API of this machine. The scene starts with a cube and a ball
/// in its assets.
///
/// # Arguments
///
/// * `test` - The test.
fn with_every_api(test: impl Fn(&mut Studio)) {
    for gpu in render_testing::all() {
        let mut studio = Studio::new(gpu);
        studio.assets(|assets| {
            assets.insert("cube", Mesh::cuboid(Vec3::ONE));
            assets.insert("ball", Mesh::sphere(0.5, 32));
        });
        test(&mut studio);
    }
}

/// Reflects the light in every direction.
///
/// # Arguments
///
/// * `color` - Its color.
fn matte(color: Vec3) -> Material {
    Material {
        color,
        roughness: 1.0,
        ..Material::default()
    }
}

/// Gives light, and reflects none.
///
/// # Arguments
///
/// * `emission` - The light that it gives.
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

/// The triangles that a frame draws, once every version of the meshes is there.
///
/// # Arguments
///
/// * `studio` - What draws.
fn triangles(studio: &mut Studio) -> u64 {
    for _ in 0..12 {
        studio.render();
    }
    studio.wait_for_later();
    studio.render();
    studio.renderer.stats().triangles()
}

#[test]
fn small_objects_are_lighter_and_look_the_same() {
    with_every_api(|studio| {
        studio.sun(Vec3::new(-1.0, -1.0, -1.0), 3.0);
        studio.material("white", matte(Vec3::ONE));
        let camera = studio.camera(Vec3::Z * 0.8);
        let ball = studio.object("ball", "white", Transform::default());
        let whole = triangles(studio);
        let place = studio.engine.world_mut().get_mut::<Transform>(camera);
        place.unwrap().translation = Vec3::Z * 15.0;
        let light = triangles(studio);
        assert!(light * 8 < whole, "{light} {whole}");
        let image = studio.render();
        studio.renderer.settings.insert(Detail { error: 0.0 });
        let sharp = studio.render();
        assert_eq!(studio.renderer.stats().triangles(), whole);
        let differences = image.iter().zip(&sharp).filter(|(a, b)| {
            let mut sides = a.iter().zip(*b);
            sides.any(|(a, b)| a.abs_diff(*b) > 40)
        });
        assert!(differences.count() <= 12);
        studio.renderer.settings.remove::<Detail>();
        let place = studio.engine.world_mut().get_mut::<Transform>(ball);
        place.unwrap().scale = Vec3::splat(15.0);
        studio.render();
        assert!(studio.renderer.stats().triangles() > light);
    });
}

#[test]
fn small_objects_are_lighter_again_after_a_pipeline_without_meshes() {
    with_every_api(|studio| {
        studio.material("white", matte(Vec3::ONE));
        studio.camera(Vec3::Z * 15.0);
        studio.object("ball", "white", Transform::default());
        let light = triangles(studio);
        leave_the_scene(studio);
        assert_eq!(triangles(studio), light);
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
            intensity: PointLight::lumens(2.0),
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
fn a_light_only_reaches_its_layers() {
    with_every_api(|studio| {
        studio.darken();
        studio.camera(Vec3::Z * 5.0);
        studio.material("white", matte(Vec3::ONE));
        let object = studio.object("cube", "white", Transform::default());
        let sun = studio.sun(-Vec3::Z, 3.0);
        let world = studio.engine.world_mut();
        let mut light = world.get_mut::<DirectionalLight>(sun).unwrap();
        light.layers = vec!["stage".to_owned()];
        assert_eq!(studio.center(), [0; 3]);
        let layer = Layer("stage".to_owned());
        studio.engine.world_mut().insert(object, layer).unwrap();
        assert!(studio.center()[0] > 200);
    });
}

#[test]
fn a_camera_only_sees_its_layers() {
    with_every_api(|studio| {
        studio.darken();
        let camera = studio.camera(Vec3::Z * 5.0);
        studio.material("red", glowing(RED));
        let object = studio.object("cube", "red", Transform::default());
        assert!(studio.center()[0] > 150);
        let layer = Layer("ghosts".to_owned());
        let world = studio.engine.world_mut();
        world.insert(object, layer).unwrap();
        let mut camera = world.get_mut::<Camera>(camera).unwrap();
        camera.layers = vec![String::new()];
        assert_eq!(studio.center(), [0; 3]);
    });
}

/// Lets another color through on each side of the light.
///
/// # Arguments
///
/// * `left` - Color on the left.
/// * `right` - Color on the right.
fn two_colors(left: [u8; 4], right: [u8; 4]) -> LightMask {
    let levels = (0..LightMask::LEVELS).map(|level| {
        let [width, height] = LightMask::level_size(level);
        let half = |color: [u8; 4]| color.repeat(width as usize / 2);
        [half(left), half(right)].concat().repeat(height as usize)
    });
    LightMask::new(levels.collect()).expect("it has the right size")
}

/// Each check tells which of red, green and blue are bright on the left, then on the
/// right of the image. The lamp is first straight, then upside down, then turned so
/// that the middle of its mask is on the right. Upside down again, its mask is
/// replaced. At the end, a second lamp has another mask.
#[test]
fn a_mask_colors_the_light() {
    const BLACK: [u8; 4] = [0, 0, 0, 255];
    let [red, green, blue] = [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]];
    with_every_api(|studio| {
        studio.darken();
        studio.camera(Vec3::Z * 5.0);
        studio.material("white", matte(Vec3::ONE));
        let wall = Transform {
            scale: Vec3::new(20.0, 20.0, 1.0),
            ..Transform::default()
        };
        studio.object("cube", "white", wall);
        studio.assets(|assets| assets.insert("glass.png", two_colors(red, blue)));
        let light = PointLight {
            intensity: PointLight::lumens(20.0),
            mask: "glass.png".to_owned(),
            ..PointLight::default()
        };
        let front = Transform::at(Vec3::Z * 2.0);
        let lamp = studio.engine.world_mut().spawn((light, front)).unwrap();
        let sides = |studio: &mut Studio| {
            let image = studio.render();
            [0.3, 0.7].map(|x| at(&image, x, 0.5)[..3].iter().map(|it| *it > 50).collect())
        };
        let [none, red_only, blue_only] = [[false; 3], [true, false, false], [false, false, true]];
        let green_only = [false, true, false];
        let found: [Vec<_>; 2] = sides(studio);
        assert_eq!(found, [red_only, blue_only]);

        let world = studio.engine.world_mut();
        world.get_mut::<Transform>(lamp).unwrap().rotation = Quat::from_rotation_z(PI);
        assert_eq!(sides(studio), [blue_only, red_only]);

        let world = studio.engine.world_mut();
        world.get_mut::<Transform>(lamp).unwrap().rotation = Quat::from_rotation_y(-FRAC_PI_2);
        assert_eq!(sides(studio), [red_only, red_only]);
        let world = studio.engine.world_mut();
        world.get_mut::<Transform>(lamp).unwrap().rotation = Quat::from_rotation_z(PI);

        studio.assets(|assets| assets.insert("glass.png", two_colors(BLACK, green)));
        assert_eq!(sides(studio), [green_only, none]);

        studio.assets(|assets| assets.insert("window.png", two_colors(red, BLACK)));
        let light = PointLight {
            intensity: PointLight::lumens(20.0),
            mask: "window.png".to_owned(),
            ..PointLight::default()
        };
        studio.engine.world_mut().spawn((light, front)).unwrap();
        assert_eq!(sides(studio), [[true, true, false], none]);
    });
}

/// A floor seen from above, with a cube between its middle and the light. Returns the
/// cube.
///
/// # Arguments
///
/// * `studio` - The scene.
fn shaded_floor(studio: &mut Studio) -> Entity {
    studio.darken();
    studio.camera(Vec3::new(0.0, 6.0, 6.0));
    studio.material("white", matte(Vec3::ONE));
    let floor = Transform {
        translation: Vec3::Y * -0.5,
        scale: Vec3::new(20.0, 1.0, 20.0),
        ..Transform::default()
    };
    studio.object("cube", "white", floor);
    studio.object("cube", "white", Transform::at(Vec3::new(3.0, 3.0, 0.0)))
}

#[test]
fn the_sun_is_stopped_by_objects() {
    with_every_api(|studio| {
        let cube = shaded_floor(studio);
        let sun = studio.sun(Vec3::new(-1.0, -1.0, 0.0), 3.0);
        assert_eq!(studio.center(), [0; 3]);
        let world = studio.engine.world_mut();
        let mut light = world.get_mut::<DirectionalLight>(sun).unwrap();
        light.shadows.is_on = false;
        assert!(studio.center()[0] > 150);
        let world = studio.engine.world_mut();
        let mut light = world.get_mut::<DirectionalLight>(sun).unwrap();
        light.shadows.is_on = true;
        world.despawn(cube);
        assert!(studio.center()[0] > 150, "it is not in its own shadow");
    });
}

#[test]
fn a_point_light_is_stopped_by_objects() {
    with_every_api(|studio| {
        let cube = shaded_floor(studio);
        for from in [Vec3::new(5.0, 5.0, 0.0), Vec3::new(0.5, 6.0, -0.5)] {
            let light = PointLight {
                intensity: PointLight::lumens(100.0),
                ..PointLight::default()
            };
            let lamp = (light, Transform::at(from));
            let lamp = studio.engine.world_mut().spawn(lamp).unwrap();
            let mut brightness = |place: Vec3| {
                let cube = studio.engine.world_mut().get_mut::<Transform>(cube);
                cube.unwrap().translation = place;
                studio.center()[0]
            };
            assert_eq!(brightness(from / 2.0), 0);
            assert!(brightness(from / 2.0 + Vec3::Z * 5.0) > 30);
            studio.engine.world_mut().despawn(lamp);
        }
    });
}

#[test]
fn without_shadow_maps_nothing_stops_a_light() {
    with_every_api(|studio| {
        let assets = root().join("assets");
        let text = std::fs::read_to_string(assets.join("pipelines/forward.json")).unwrap();
        let mut pipeline = Pipeline::from_text(&text).unwrap();
        pipeline.nodes.remove("shadows").unwrap();
        pipeline.nodes.get_mut("scene").unwrap().inputs.clear();
        let world = studio.engine.world();
        let shaders = ShaderFolder::new(assets);
        let loaded = studio.renderer.load(pipeline, world, &shaders, SIZE);
        loaded.expect("the pipeline works");
        shaded_floor(studio);
        let light = PointLight {
            intensity: PointLight::lumens(100.0),
            ..PointLight::default()
        };
        let lamp = (light, Transform::at(Vec3::Y * 4.0));
        studio.engine.world_mut().spawn(lamp).unwrap();
        let [red, ..] = studio.center();
        assert!(red > 30, "{red}");
    });
}

#[test]
fn only_what_a_light_reaches_has_a_shadow() {
    with_every_api(|studio| {
        let cube = shaded_floor(studio);
        let sun = studio.sun(Vec3::new(-1.0, -1.0, 0.0), 3.0);
        let world = studio.engine.world_mut();
        world.insert(cube, Layer("ghosts".to_owned())).unwrap();
        assert_eq!(studio.center(), [0; 3]);
        let world = studio.engine.world_mut();
        let mut light = world.get_mut::<DirectionalLight>(sun).unwrap();
        light.layers = vec![String::new()];
        assert!(studio.center()[0] > 150);
    });
}

#[test]
fn a_large_light_has_a_large_reflection() {
    with_every_api(|studio| {
        studio.darken();
        studio.camera(Vec3::Z * 5.0);
        let mirror = Material {
            roughness: 0.1,
            metallic: 1.0,
            ..Material::default()
        };
        studio.material("mirror", mirror);
        studio.object("cube", "mirror", Transform::default());
        let mut lit_pixels = |radius: f32| {
            let light = PointLight {
                radius,
                ..PointLight::default()
            };
            let place = Transform::at(Vec3::Z * 3.0);
            let lamp = studio.engine.world_mut().spawn((light, place)).unwrap();
            let image = studio.render();
            studio.engine.world_mut().despawn(lamp);
            image.iter().filter(|pixel| pixel[0] > 100).count()
        };
        let small = lit_pixels(0.0);
        let large = lit_pixels(0.5);
        assert!(small > 0 && large * 2 > small * 3, "{small} {large}");
    });
}

/// If the back of the cube was drawn, it would be in the shadow.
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

/// The box leaves the place where it was, and its shadow and its limits follow.
#[test]
fn a_mesh_can_change_in_place() {
    with_every_api(|studio| {
        studio.camera(Vec3::new(1.0, 2.0, 5.0));
        studio.sun(Vec3::new(-1.0, -1.0, -1.0), 3.0);
        studio.material("paint", matte(Vec3::ONE));
        studio.object("cube", "paint", Transform::default());
        let before = studio.render();
        let mut moved = Mesh::cuboid(Vec3::ONE);
        let vertices = moved.vertices().iter().map(|vertex| {
            let position = Vec3::from(vertex.position) + Vec3::X * 1.2;
            [position, Vec3::from(vertex.normal)]
        });
        let vertices: Vec<_> = (0..).zip(vertices).collect();
        studio.assets(|assets| assets.insert("cube", Mesh::cuboid(Vec3::ONE)));
        studio.render();
        studio.assets(|assets| {
            let change = |mesh: &mut Mesh| mesh.move_vertices(vertices.clone());
            assets.edit("cube", change).unwrap();
        });
        let edited = studio.render();
        moved.move_vertices(vertices);
        studio.assets(|assets| assets.insert("cube", moved));
        assert_eq!(edited, studio.render());
        assert_ne!(edited, before);
    });
}

/// The new one has more vertices, and other triangles.
#[test]
fn a_mesh_can_be_replaced_whole_in_place() {
    with_every_api(|studio| {
        studio.camera(Vec3::new(1.0, 2.0, 5.0));
        studio.sun(Vec3::new(-1.0, -1.0, -1.0), 3.0);
        studio.material("paint", matte(Vec3::ONE));
        studio.object("cube", "paint", Transform::default());
        studio.render();
        let sphere = Mesh::sphere(1.0, 40);
        studio.assets(|assets| {
            let whole = MeshChange::Whole(sphere.clone());
            let change = |mesh: &mut Mesh| mesh.change(whole);
            assets.edit("cube", change).unwrap().unwrap();
        });
        let edited = studio.render();
        studio.assets(|assets| assets.insert("cube", sphere));
        assert!(edited == studio.render(), "the old mesh is still drawn");
    });
}

#[test]
fn the_color_of_a_mesh_multiplies_the_one_of_the_material() {
    with_every_api(|studio| {
        studio.camera(Vec3::Z * 1.5);
        studio.material("paint", matte(Vec3::new(0.5, 0.5, 0.0)));
        studio.object("cube", "paint", Transform::default());
        let plain = at(&studio.render(), 0.5, 0.5);
        assert!(plain[0] > 20 && plain[0] == plain[1], "{plain:?}");
        let cube = Mesh::cuboid(Vec3::ONE);
        let vertices = cube.vertices().iter().map(|vertex| Vertex {
            color: [255, 0, 255, 255],
            ..*vertex
        });
        let painted = Mesh::new(vertices.collect(), cube.indices().to_vec()).unwrap();
        studio.assets(|assets| assets.insert("cube", painted));
        let [red, green, blue, _] = at(&studio.render(), 0.5, 0.5);
        assert_eq!([red, green], [plain[0], plain[2]]);
        assert_eq!(blue, plain[2]);
    });
}

/// The camera is inside the cube.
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
            let inside = studio.object("cube", "paint", Transform::default());
            assert_eq!(studio.center()[0] > 150, visible);
            assert!(studio.engine.world_mut().despawn(inside));
        }
    });
}

/// Without a camera or an object, only the background is drawn.
#[test]
fn an_empty_or_crowded_scene_works() {
    with_every_api(|studio| {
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

        studio.engine = Studio::new(studio.gpu).engine;
        studio.darken();
        studio.renderer.viewpoint = Some(Viewpoint {
            place: Transform::at(Vec3::Z * 5.0).affine(),
            lens: Lens::Perspective { field_of_view: 1.0 },
            near: 0.1,
        });
        assert_eq!(studio.center(), [0; 3]);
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
            studio
                .engine
                .world_mut()
                .spawn((lamp.clone(), place))
                .unwrap();
        }
        assert!(studio.center()[0] > 100);
    });
}

/// Streets of houses, with balls between them.
///
/// # Arguments
///
/// * `studio` - Where to build them.
fn city(studio: &mut Studio) {
    studio.sun(Vec3::new(-1.0, -2.0, -1.5), 3.0);
    studio.material("ground", matte(Vec3::splat(0.3)));
    for (name, color) in [("red", RED), ("green", GREEN)] {
        studio.material(name, matte(color));
    }
    let ground = Transform {
        scale: Vec3::new(500.0, 1.0, 500.0),
        ..Transform::at(Vec3::NEG_Y * 0.5)
    };
    studio.object("cube", "ground", ground);
    for index in 0..400 {
        let [column, row] = [index % 20, index / 20].map(|it| it as f32 * 6.0 - 57.0);
        let height = 3.0 + (index * 7 % 5) as f32;
        let house = Transform {
            scale: Vec3::new(4.0, height, 4.0),
            rotation: Quat::from_rotation_y((index * 13 % 7) as f32 * 0.02),
            ..Transform::at(Vec3::new(column, height / 2.0, row))
        };
        studio.object("cube", "red", house);
        let ball = Transform::at(Vec3::new(column + 3.0, 0.5, row));
        studio.object("ball", "green", ball);
    }
}

#[test]
fn what_is_hidden_is_not_drawn_and_nobody_sees_it() {
    with_every_api(|studio| {
        city(studio);
        let camera = studio.camera(Vec3::ZERO);
        triangles(studio);
        let (mut all, mut shown) = (0, 0);
        for index in 0..12 {
            let turn = index as f32 * 0.7;
            let from = Vec3::new(index as f32 * 6.0 - 36.0, 0.6 + index as f32 * 0.4, 0.3);
            let place =
                Transform::at(from).looking_at(from + Vec3::new(turn.sin(), -0.1, turn.cos()));
            *studio.engine.world_mut().get_mut(camera).unwrap() = place;
            studio.renderer.settings.insert(Occlusion { is_on: false });
            let whole = studio.render();
            all += studio.renderer.stats().scene[DRAWN_OBJECTS];
            studio.renderer.settings.remove::<Occlusion>();
            let image = studio.render();
            shown += studio.renderer.stats().scene[DRAWN_OBJECTS];
            let differences = image.iter().zip(&whole).filter(|(a, b)| a != b).count();
            assert_eq!(differences, 0, "from {from}");
        }
        assert!(shown * 2 < all, "{shown} of {all}");
    });
}

/// The gap is about as wide as a pixel, so each step shows it at another place in one.
#[test]
fn what_is_seen_through_a_narrow_gap_is_drawn() {
    with_every_api(|studio| {
        studio.darken();
        studio.material("wall", glowing(RED * 0.2));
        studio.material("green", glowing(GREEN));
        for side in [-1.0, 1.0] {
            let wall = Transform {
                scale: Vec3::new(10.0, 10.0, 0.01),
                ..Transform::at(Vec3::X * side * 5.03)
            };
            studio.object("cube", "wall", wall);
        }
        for index in 0..40 {
            let place = Vec3::new((index % 8) as f32 - 3.5, (index / 8) as f32 - 2.0, -5.0);
            studio.object("cube", "green", Transform::at(place));
        }
        let camera = studio.camera(Vec3::Z * 5.0);
        for step in 0..12 {
            let place = Transform::at(Vec3::new(step as f32 * 0.01, 0.0, 5.0));
            *studio.engine.world_mut().get_mut(camera).unwrap() = place;
            studio.renderer.settings.insert(Occlusion { is_on: false });
            let whole = studio.render();
            studio.renderer.settings.remove::<Occlusion>();
            assert!(studio.render() == whole, "step {step}");
        }
    });
}

/// Lets a part of what is behind show through.
///
/// # Arguments
///
/// * `emission` - The light that it gives.
/// * `opacity` - How much it hides, from 0 to 1.
fn glass(emission: Vec3, opacity: f32) -> Material {
    Material {
        opacity,
        transparency: Transparency::Blended,
        ..glowing(emission)
    }
}

/// The furthest object is drawn first, whatever the order in which they were made.
#[test]
fn glass_shows_what_is_behind() {
    with_every_api(|studio| {
        studio.darken();
        let camera = studio.camera(Vec3::Z * 5.0);
        studio.material("red", glass(RED, 0.5));
        studio.material("green", glass(GREEN, 0.5));
        studio.material("blue", glowing(Vec3::Z * 0.5));
        studio.object("cube", "red", Transform::at(Vec3::Z * 1.5));
        let wall = studio.object("cube", "blue", Transform::at(Vec3::Z * -1.5));
        studio.object("cube", "green", Transform::default());
        let lost_on_screen = 0.04;
        let light = |color: u8| (f32::from(color) / 255.0).powf(2.2) + lost_on_screen;
        let seen = Vec3::from(studio.center().map(light));
        let expected = Vec3::new(0.25, 0.125, 0.125);
        assert!(seen.distance(expected) < 0.01, "{seen}");
        let world = studio.engine.world_mut();
        *world.get_mut::<Transform>(wall).unwrap() = Transform::at(Vec3::Z * 3.0);
        *world.get_mut::<Transform>(camera).unwrap() =
            Transform::at(Vec3::Z * -5.0).looking_at(Vec3::ZERO);
        let seen = Vec3::from(studio.center().map(light));
        let expected = Vec3::new(0.125, 0.25, 0.125);
        assert!(seen.distance(expected) < 0.01, "{seen} from the other side");
        let place = studio.engine.world_mut().get_mut::<Transform>(wall);
        *place.unwrap() = Transform::at(Vec3::Z * -3.0);
        let [r, g, b] = studio.center();
        assert!(r == 0 && g == 0 && b > 150, "{r} {g} {b}");
    });
}

/// Both sides are seen: the back through the front.
#[test]
fn the_back_of_glass_shows_through_its_front() {
    with_every_api(|studio| {
        studio.darken();
        studio.camera(Vec3::Z * 5.0);
        studio.object("cube", "glass", Transform::default());
        let [one, both] = [false, true].map(|double_sided| {
            let material = Material {
                double_sided,
                ..glass(RED, 0.5)
            };
            studio.material("glass", material);
            f32::from(studio.center()[0]).powf(2.2)
        });
        assert!((both / one - 1.5).abs() < 0.1, "{one} {both}");
    });
}

/// It is smooth, however much the light is blurred.
#[test]
fn glass_has_a_light_shadow() {
    with_every_api(|studio| {
        let cube = shaded_floor(studio);
        let sun = studio.sun(Vec3::new(-1.0, -1.0, 0.0), 1.0);
        let world = studio.engine.world_mut();
        let mut object = world.get_mut::<MeshInstance>(cube).unwrap();
        object.material = "glass".to_owned();
        let mut light = |opacity, softness| {
            let mut sun = studio.engine.world_mut().get_mut::<DirectionalLight>(sun);
            sun.as_mut().unwrap().shadows.softness = softness;
            studio.material("glass", glass(Vec3::ZERO, opacity));
            let image = studio.render();
            let [x, y] = CENTER.map(|it| it as usize);
            let rows = (y..y + 3).map(|row| row * SIZE[0] as usize + x);
            let pixels = rows.flat_map(|start| &image[start - 5..start + 5]);
            let pixels: Vec<_> = pixels.map(|pixel| f32::from(pixel[0])).collect();
            let average = pixels.iter().sum::<f32>() / pixels.len() as f32;
            let is_smooth = pixels.iter().all(|pixel| (pixel - average).abs() < 16.0);
            assert!(is_smooth, "{opacity} {softness} {pixels:?}");
            average
        };
        for softness in [0.0, 0.35, 0.5, 0.875, 1.0] {
            let shades = [0.0, 0.25, 0.5, 0.75, 1.0].map(|opacity| light(opacity, softness));
            let is_darker = shades.is_sorted_by(|a, b| a > &(b + 10.0));
            assert!(is_darker && shades[4] == 0.0, "{softness} {shades:?}");
        }
    });
}

#[test]
fn nothing_is_hidden_behind_holes() {
    with_every_api(|studio| {
        studio.sun(Vec3::NEG_Z, 3.0);
        studio.camera(Vec3::Z * 5.0);
        let wall = Transform {
            scale: Vec3::new(20.0, 20.0, 0.1),
            ..Transform::default()
        };
        studio.object("cube", "wall", wall);
        studio.material("red", matte(RED));
        for index in 0..100 {
            let place = Vec3::new((index % 10) as f32 - 4.5, (index / 10) as f32 - 4.5, -5.0);
            studio.object("cube", "red", Transform::at(place));
        }
        for (transparency, is_seen) in [
            (Transparency::None, false),
            (Transparency::Holes(0.5), true),
            (Transparency::Blended, true),
        ] {
            let opacity = 0.2;
            let wall = Material {
                transparency,
                opacity,
                ..matte(Vec3::ONE)
            };
            studio.material("wall", wall);
            studio.render();
            let drawn = studio.renderer.stats().scene[DRAWN_OBJECTS];
            assert_eq!(drawn > 1, is_seen, "{transparency:?}: {drawn}");
        }
    });
}

/// Each lamp only lights what is close to it, wherever that is on the image.
#[test]
fn hundreds_of_lamps_light_their_own_part() {
    with_every_api(|studio| {
        studio.darken();
        studio.camera(Vec3::Z * 10.0);
        studio.material("white", matte(Vec3::ONE));
        let wall = Transform {
            scale: Vec3::new(40.0, 40.0, 1.0),
            ..Transform::default()
        };
        studio.object("cube", "white", wall);
        let lamp = PointLight {
            range: 0.6,
            ..PointLight::default()
        };
        for index in 0..400 {
            let [column, row] = [index % 20, index / 20].map(|it| it as f32 - 9.5);
            let place = Transform::at(Vec3::new(column, row, 0.8));
            studio
                .engine
                .world_mut()
                .spawn((lamp.clone(), place))
                .unwrap();
        }
        let image = studio.render();
        let eye = Viewpoint {
            place: Transform::at(Vec3::Z * 10.0).affine(),
            lens: Lens::Perspective {
                field_of_view: Camera::default().field_of_view,
            },
            near: 0.1,
        };
        let projection = eye.projection(SIZE[0] as f32 / SIZE[1] as f32);
        let mut seen = 0;
        for index in 0..400 {
            let [column, row] = [index % 20, index / 20].map(|it| it as f32 - 9.5);
            for (shift, is_lit) in [(0.0, true), (0.5, false)] {
                let point = projection.project_point3(Vec3::new(column + shift, row + shift, 0.5));
                if point.truncate().abs().max_element() < 0.95 {
                    let color = at(&image, point.x * 0.5 + 0.5, 0.5 - point.y * 0.5);
                    assert_eq!(color[0] > 60, is_lit, "{point} {color:?}");
                    seen += 1;
                }
            }
        }
        assert!(seen > 100, "{seen}");
    });
}

/// Changes something in a scene of small objects, which are on the points of a grid and never touch each other.
///
/// # Arguments
///
/// * `world` - The world.
/// * `objects` - The objects. Some may be gone.
/// * `numbers` - What to change, each from 0 to 999.
fn change(world: &mut World, objects: &mut Vec<Entity>, numbers: [usize; 3]) {
    let [action, which, value] = numbers;
    let entity = objects[which % objects.len()];
    let other = objects[value % objects.len()];
    let index = objects.len();
    let place = Transform {
        scale: Vec3::new(if value.is_multiple_of(5) { -0.4 } else { 0.4 }, 0.5, 0.4),
        ..Transform::at(Vec3::new((index % 20) as f32, (index / 20) as f32, 0.0) * 0.6 - 4.0)
    };
    let look = MeshInstance {
        mesh: ["cube", "ball", "gone"][value % 7 % 3].to_owned(),
        material: ["red", "green", "white"][value % 3].to_owned(),
    };
    let is_alive = world.is_alive(entity);
    match action % 14 {
        0..4 => objects.push(world.spawn((look, place)).unwrap()),
        4 => objects.push(world.spawn((look, place, ChildOf(other))).unwrap_or(entity)),
        5 | 6 => _ = world.despawn(entity),
        _ if !is_alive => {}
        7 => _ = world.insert(entity, look),
        8 => _ = world.insert(entity, DrawnMeshes(vec![look.clone(), look])),
        9 => _ = world.remove::<DrawnMeshes>(entity),
        10 if world.has::<Hidden>(entity) => _ = world.remove::<Hidden>(entity),
        10 => _ = world.insert(entity, Hidden),
        11 => _ = world.insert(entity, Layer(["", "a", "b"][value % 3].to_owned())),
        12 if world.has::<Inactive>(entity) => _ = world.remove::<Inactive>(entity),
        12 => _ = world.insert(entity, Inactive),
        _ => {
            if let Some(mut place) = world.get_mut::<Transform>(entity) {
                place.scale.x *= -1.0;
            }
        }
    }
}

/// What is kept from one frame to the next gives the same image as a world that is read from nothing.
/// Lighter meshes are left out, because they do not come at the same time in both.
#[test]
fn what_changes_is_drawn_as_in_a_new_world() {
    with_every_api(|studio| {
        studio.sun(Vec3::new(-0.3, -0.5, -1.0), 3.0);
        for (name, color) in [("red", RED), ("green", GREEN), ("white", Vec3::ONE)] {
            studio.material(name, matte(color));
        }
        let camera = studio.camera(Vec3::Z * 12.0);
        let layers = ["", "a"].map(str::to_owned).to_vec();
        let seen = studio.engine.world_mut().get_mut::<Camera>(camera);
        seen.unwrap().layers = layers;
        let mut objects = vec![studio.object("cube", "red", Transform::at(Vec3::Y * 4.5))];
        let mut other = new_renderer(studio.gpu, &studio.engine);
        let nothing = World::new();
        for renderer in [&mut studio.renderer, &mut other] {
            renderer.settings.insert(Detail { error: 0.0 });
        }
        let mut seed = 7_u64;
        let mut random = || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 40) as usize % 1000
        };
        for step in 0..150 {
            for _ in 0..1 + random() % 4 {
                let numbers = [random(), random(), random()];
                change(studio.engine.world_mut(), &mut objects, numbers);
            }
            let image = studio.render();
            _ = other.render(&nothing, SIZE);
            std::mem::swap(&mut studio.renderer, &mut other);
            assert!(studio.render() == image, "step {step}");
            let drawn = [&studio.renderer, &other].map(|it| it.stats().scene[DRAWN_OBJECTS]);
            assert_eq!(drawn[0], drawn[1], "step {step}");
            std::mem::swap(&mut studio.renderer, &mut other);
        }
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

/// Two rows of two pixels.
///
/// # Arguments
///
/// * `pixels` - Colors of the pixels, from the top left, row by row.
fn four_pixels(pixels: [[u8; 4]; 4]) -> Image {
    Image::new([2, 2], pixels.as_flattened().to_vec()).unwrap()
}

/// Color at a fraction of the width and height.
///
/// # Arguments
///
/// * `image` - The pixels.
/// * `x` - Fraction of the width, from the left.
/// * `y` - Fraction of the height, from the top.
fn at(image: &[[u8; 4]], x: f32, y: f32) -> [u8; 4] {
    let [width, height] = SIZE.map(|side| side as f32);
    image[(y * height) as usize * SIZE[0] as usize + (x * width) as usize]
}

#[test]
fn an_image_is_laid_upright_and_can_have_holes() {
    with_every_api(|studio| {
        studio.darken();
        studio.camera(Vec3::Z * 1.5);
        let mut image = four_pixels([
            [255, 0, 0, 255],
            [0, 255, 0, 255],
            [0, 0, 255, 255],
            [255, 255, 255, 0],
        ]);
        image.filter = Filter::Pixelated;
        studio.assets(|assets| assets.insert("squares", image));
        let paint = Material {
            transparency: Transparency::Holes(0.5),
            images: MaterialImages {
                emission: Some("squares".into()),
                color: Some("squares".into()),
                ..MaterialImages::default()
            },
            ..glowing(Vec3::ONE)
        };
        studio.material("paint", paint);
        studio.object("cube", "paint", Transform::default());
        let image = studio.render();
        let strongest = |x, y| {
            let [r, g, b, _] = at(&image, x, y);
            [r, g, b].map(|channel| channel > 128)
        };
        assert_eq!(strongest(0.3, 0.2), [true, false, false]);
        assert_eq!(strongest(0.7, 0.2), [false, true, false]);
        assert_eq!(strongest(0.3, 0.8), [false, false, true]);
        assert_eq!(strongest(0.7, 0.8), [false; 3]);
    });
}

/// A large image that varies everywhere, on a cube that gives its light.
///
/// # Arguments
///
/// * `studio` - The scene. It gets the image as `picture`.
fn show_picture(studio: &mut Studio) {
    const SIDE: u32 = 512;
    studio.darken();
    studio.camera(Vec3::Z * 1.5);
    let pixels = (0..SIDE).flat_map(|y| {
        let light = move |x: u32| {
            if (x / 32 + y / 32).is_multiple_of(2) {
                1
            } else {
                2
            }
        };
        (0..SIDE).flat_map(move |x| [x / 4 * light(x), y / 4 * light(x), 80, 255])
    });
    let pixels: Vec<_> = pixels.map(|value| value as u8).collect();
    let image = Image::new([SIDE; 2], pixels).unwrap();
    studio.assets(|assets| assets.insert("picture", image));
    let images = MaterialImages {
        emission: Some("picture".into()),
        ..MaterialImages::default()
    };
    let paint = Material {
        images,
        ..glowing(Vec3::ONE)
    };
    studio.material("paint", paint);
    studio.object("cube", "paint", Transform::default());
}

/// Draws until everything that is made in the background is there. Returns how much room the images take.
///
/// # Arguments
///
/// * `studio` - The scene.
fn image_memory(studio: &mut Studio) -> u64 {
    triangles(studio);
    studio.renderer.stats().scene[IMAGE_MEMORY]
}

#[test]
fn images_are_compressed_and_look_the_same() {
    with_every_api(|studio| {
        show_picture(studio);
        let exact = studio.render();
        let whole = studio.renderer.stats().scene[IMAGE_MEMORY];
        let compressed = image_memory(studio);
        let can_compress = studio.gpu.device.features();
        if !can_compress.contains(Features::TEXTURE_COMPRESSION_BC) {
            assert_eq!(compressed, whole);
            return;
        }
        assert!(compressed * 7 < whole * 2, "{compressed} {whole}");
        let image = studio.render();
        let difference = |(a, b): (&[u8; 4], &[u8; 4])| {
            let sides = a.iter().zip(b);
            sides.map(|(a, b)| a.abs_diff(*b)).max().unwrap()
        };
        let differences: Vec<_> = image.iter().zip(&exact).map(difference).collect();
        assert!(differences.iter().all(|it| *it < 40));
        let seen = differences.iter().filter(|it| **it > 8).count();
        assert!(seen * 100 < differences.len(), "{seen}");
    });
}

#[test]
fn another_pipeline_does_not_compress_the_images_again() {
    with_every_api(|studio| {
        show_picture(studio);
        image_memory(studio);
        load_pipeline(&mut studio.renderer, &studio.engine);
        for _ in 0..12 {
            studio.render();
            let tasks = studio.engine.world().resource::<Tasks>();
            assert!(tasks.unwrap().is_idle());
        }
    });
}

#[test]
fn images_are_compressed_again_after_a_pipeline_without_meshes() {
    with_every_api(|studio| {
        show_picture(studio);
        let compressed = image_memory(studio);
        leave_the_scene(studio);
        assert_eq!(image_memory(studio), compressed);
    });
}

/// The format of compressed images does not keep an opacity of exactly 1.
#[test]
fn a_compressed_image_without_holes_has_none() {
    with_every_api(|studio| {
        show_picture(studio);
        let flat = Image::filled([128; 2], [200, 100, 50, 255]).unwrap();
        studio.assets(|assets| assets.insert("picture", flat));
        let images = MaterialImages {
            color: Some("picture".into()),
            ..MaterialImages::default()
        };
        let strict = Material {
            images,
            transparency: Transparency::Holes(1.0),
            ..glowing(Vec3::ONE)
        };
        studio.material("paint", strict);
        let exact = studio.center();
        assert!(exact[0] > 150);
        image_memory(studio);
        assert_eq!(studio.center(), exact);
    });
}

#[test]
fn a_compressed_image_can_be_painted() {
    with_every_api(|studio| {
        show_picture(studio);
        image_memory(studio);
        let area = Area {
            min: [192; 2],
            size: [128; 2],
        };
        studio.assets(|assets| {
            let green = [0, 255, 0, 255].repeat(area.pixel_count());
            let paint = |image: &mut Image| image.replace(area, &green);
            assets.edit("picture", paint).unwrap().unwrap();
        });
        let [r, g, b] = studio.center();
        assert!(r < 60 && g > 150 && b < 60, "{r} {g} {b}");
        let painted = studio.renderer.stats().scene[IMAGE_MEMORY];
        assert_eq!(image_memory(studio), painted, "it stays exact");
    });
}

#[test]
fn images_can_stay_exact() {
    with_every_api(|studio| {
        show_picture(studio);
        let off = Compression { is_on: false };
        studio.renderer.settings.insert(off);
        studio.render();
        let whole = studio.renderer.stats().scene[IMAGE_MEMORY];
        assert_eq!(image_memory(studio), whole);
    });
}

/// It is half of the light, not half of the value in the file.
#[test]
fn an_image_seen_from_far_away_is_an_average() {
    with_every_api(|studio| {
        studio.darken();
        studio.camera(Vec3::Z * 60.0);
        let pixels = (0..256 * 256).flat_map(|i| match (i + i / 256) % 2 {
            0 => [255; 4],
            _ => [0, 0, 0, 255],
        });
        let checkers = Image::new([256, 256], pixels.collect::<Vec<_>>()).unwrap();
        studio.assets(|assets| assets.insert("checkers", checkers));
        let paint = Material {
            images: MaterialImages {
                emission: Some("checkers".into()),
                ..MaterialImages::default()
            },
            ..glowing(Vec3::ONE)
        };
        studio.material("paint", paint);
        let size = Transform {
            scale: Vec3::splat(6.0),
            ..Transform::default()
        };
        studio.object("cube", "paint", size);
        let [r, ..] = studio.center();
        assert!((180..=192).contains(&r), "{r}");
    });
}

/// The first image leans to the right, the second one to the top.
#[test]
fn an_image_of_normals_turns_the_surface() {
    with_every_api(|studio| {
        studio.darken();
        studio.camera(Vec3::Z * 5.0);
        for (name, pixel) in [
            ("right", [218, 128, 218, 255]),
            ("top", [128, 218, 218, 255]),
        ] {
            studio.assets(|assets| assets.insert(name, four_pixels([pixel; 4])));
            let paint = Material {
                images: MaterialImages {
                    normal: Some(name.into()),
                    ..MaterialImages::default()
                },
                ..matte(Vec3::ONE)
            };
            studio.material(name, paint);
        }
        let mut missing = matte(Vec3::ONE);
        missing.images.normal = Some("nothing".into());
        studio.material("missing", missing);
        studio.material("plain", matte(Vec3::ONE));
        let mut brightness = |material: &str, light: Vec3| {
            let object = studio.object("cube", material, Transform::default());
            let sun = studio.sun(light, 2.0);
            let brightness = studio.center()[0];
            for entity in [object, sun] {
                assert!(studio.engine.world_mut().despawn(entity));
            }
            brightness
        };
        let back = -Vec3::Z;
        for (name, side) in [("right", Vec3::X), ("top", Vec3::Y)] {
            let facing = brightness(name, back - side);
            let opposite = brightness(name, back + side);
            assert!(facing > 150 && opposite < 20, "{name}: {facing} {opposite}");
        }
        assert!(brightness("right", back - Vec3::Y) > 80);
        assert_eq!(brightness("missing", back), brightness("plain", back));
    });
}

#[test]
fn a_replaced_image_shows_at_once() {
    with_every_api(|studio| {
        studio.darken();
        studio.camera(Vec3::Z * 5.0);
        let paint = Material {
            images: MaterialImages {
                emission: Some("image".into()),
                ..MaterialImages::default()
            },
            ..glowing(Vec3::ONE)
        };
        studio.material("paint", paint);
        studio.object("cube", "paint", Transform::default());
        assert_eq!(studio.center(), [0; 3], "dark until the image exists");
        for (color, expected) in [([255, 0, 0, 255], 0), ([0, 0, 255, 255], 2)] {
            studio.assets(|assets| assets.insert("image", four_pixels([color; 4])));
            let center = studio.center();
            let strongest = (0..3).max_by_key(|channel| center[*channel]);
            assert_eq!(strongest, Some(expected));
        }
    });
}

/// The same corner changes once, then many times before the next image. The rest of the
/// image stays as it was.
#[test]
fn a_part_of_an_image_can_change() {
    with_every_api(|studio| {
        studio.darken();
        studio.camera(Vec3::Z * 1.5);
        let mut image = Image::filled([64, 64], [255, 0, 0, 255]).unwrap();
        image.filter = Filter::Pixelated;
        studio.assets(|assets| assets.insert("image", image));
        let paint = Material {
            images: MaterialImages {
                emission: Some("image".into()),
                ..MaterialImages::default()
            },
            ..glowing(Vec3::ONE)
        };
        studio.material("paint", paint);
        studio.object("cube", "paint", Transform::default());
        let strongest = |image: &[[u8; 4]], x: f32, y: f32| {
            let color = at(image, x, y);
            (0..3).max_by_key(|channel| color[*channel]).unwrap()
        };
        let first = studio.render();
        assert_eq!(
            [strongest(&first, 0.3, 0.2), strongest(&first, 0.7, 0.8)],
            [0, 0]
        );
        for (channel, count) in [(2, 1), (1, 100)] {
            let mut color = [0, 0, 0, 255];
            color[channel] = 255;
            let corner = Area {
                min: [32, 32],
                size: [32, 32],
            };
            studio.assets(|assets| {
                for _ in 0..count {
                    let change = |it: &mut Image| it.replace(corner, &color.repeat(32 * 32));
                    assets.edit("image", change).unwrap().unwrap();
                }
            });
            let image = studio.render();
            assert_eq!(strongest(&image, 0.3, 0.2), 0);
            assert_eq!(strongest(&image, 0.7, 0.8), channel);
        }
    });
}

/// How far an image is from a much larger one of the same scene, as the light of both.
///
/// # Arguments
///
/// * `image` - The image.
/// * `large` - The other one.
/// * `times` - How many times larger it is on each side.
fn distance(image: &[[u8; 4]], large: &[[u8; 4]], times: usize) -> f32 {
    let light = |pixel: &[u8; 4]| pixel.map(|part| (f32::from(part) / 255.0).powi(2));
    let width = SIZE[0] as usize;
    let distances = image.iter().enumerate().map(|(index, pixel)| {
        let corner = (index / width * width * times + index % width) * times;
        let rows = (0..times).map(|row| corner + row * width * times);
        let parts = rows.flat_map(|start| &large[start..start + times]);
        let sum = parts.fold([0.0; 4], |sum, part| {
            let part = light(part);
            std::array::from_fn(|i| sum[i] + part[i])
        });
        let count = (times * times) as f32;
        let differences = light(pixel).into_iter().zip(sum);
        differences
            .map(|(a, b)| (a - b / count).powi(2))
            .sum::<f32>()
    });
    distances.sum()
}

/// An image without stairs is closer to what an image with much smaller pixels shows.
#[test]
fn edges_have_no_stairs() {
    const TIMES: u32 = 8;
    with_every_api(|studio| {
        studio.darken();
        studio.camera(Vec3::new(0.0, 0.0, 4.0));
        studio.material("red", glowing(RED));
        studio.material("green", glowing(GREEN));
        let turned = |x: f32, angle: f32| Transform {
            translation: Vec3::X * x,
            rotation: Quat::from_rotation_z(angle),
            ..Transform::default()
        };
        studio.object("cube", "red", turned(-0.8, 0.1));
        studio.object("cube", "green", turned(0.5, 0.6));
        studio.object("ball", "red", Transform::at(Vec3::new(1.4, 0.5, 0.0)));
        let mut set = |is_on| {
            let values = [("smooth_edges", Value::Bool(is_on))];
            let world = studio.engine.world();
            studio.renderer.set_parameters(world, values).unwrap();
            studio.render()
        };
        let [smooth, stairs] = [true, false].map(&mut set);
        let large = studio.render_in(SIZE.map(|side| side * TIMES));
        let [smooth, stairs] = [&smooth, &stairs].map(|it| distance(it, &large, TIMES as usize));
        assert!(smooth * 3.0 < stairs, "{smooth} {stairs}");
    });
}

/// Even when the light changes along it, and next to something dark.
#[test]
fn a_straight_edge_stays_sharp() {
    with_every_api(|studio| {
        studio.darken();
        studio.camera(Vec3::Z * 4.0);
        studio.material("white", matte(Vec3::ONE));
        let wall = Transform {
            scale: Vec3::new(20.0, 1.0, 1.0),
            ..Transform::default()
        };
        studio.object("cube", "white", wall);
        let lamp = PointLight {
            intensity: PointLight::lumens(8.0),
            ..PointLight::default()
        };
        let place = Transform::at(Vec3::new(-2.0, 0.0, 2.5));
        studio.engine.world_mut().spawn((lamp, place)).unwrap();
        let smooth = studio.render();
        let values = [("smooth_edges", Value::Bool(false))];
        let world = studio.engine.world();
        studio.renderer.set_parameters(world, values).unwrap();
        let sharp = studio.render();
        let parts = smooth.as_flattened().iter().zip(sharp.as_flattened());
        let most = parts.map(|(a, b)| a.abs_diff(*b)).max();
        assert!(most.is_some_and(|most| most < 10), "{most:?}");
    });
}

#[test]
fn a_lit_scene_looks_like_the_reference() {
    with_every_api(|studio| {
        studio.camera(Vec3::new(1.5, 2.0, 4.0));
        studio.sun(Vec3::new(-0.5, -1.0, -0.7), 3.0);
        let lamp = PointLight {
            color: Vec3::new(1.0, 0.5, 0.2),
            intensity: PointLight::lumens(4.0),
            range: 6.0,
            ..PointLight::default()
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
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/images");
        let pixels = image.as_flattened();
        render_testing::compare(pixels, SIZE, &folder.join("scene.png"));
    });
}

#[test]
fn what_is_hidden_or_inactive_is_not_drawn_and_gives_no_light() {
    with_every_api(|studio| {
        studio.darken();
        studio.camera(Vec3::new(0.0, 0.0, 3.0));
        studio.material("red", glowing(Vec3::X));
        studio.material("white", matte(Vec3::ONE));
        let red = studio.object("cube", "red", Transform::at(Vec3::Z));
        studio.object("cube", "white", Transform::at(Vec3::NEG_Z));
        let sun = studio.sun(Vec3::NEG_Z, 3.0);
        let parent = studio.engine.world_mut().spawn(()).unwrap();
        let world = studio.engine.world_mut();
        world.insert(red, ChildOf(parent)).unwrap();
        world.insert(parent, Hidden).unwrap();
        let [r, g, _] = studio.center();
        assert!(r > 100 && g > 100, "the white one is lit");

        studio.engine.world_mut().insert(sun, Hidden).unwrap();
        assert_eq!(studio.center(), [0; 3]);
        let world = studio.engine.world_mut();
        world.remove::<Hidden>(sun);
        world.insert(sun, Inactive).unwrap();
        assert_eq!(studio.center(), [0; 3]);

        let world = studio.engine.world_mut();
        world.remove::<Hidden>(parent);
        assert!(studio.center()[0] > 100);
        studio.engine.world_mut().insert(parent, Inactive).unwrap();
        assert_eq!(studio.center(), [0; 3]);
    });
}

#[test]
fn a_viewpoint_replaces_the_camera_of_the_scene() {
    with_every_api(|studio| {
        studio.darken();
        studio.camera(Vec3::new(0.0, 0.0, 3.0));
        studio.material("red", glowing(Vec3::X));
        studio.material("blue", glowing(Vec3::Z));
        studio.object("cube", "red", Transform::at(Vec3::Z));
        studio.object("cube", "blue", Transform::at(Vec3::NEG_Z));
        let [r, _, b] = studio.center();
        assert!(r > 100 && b < 50);

        let behind = Transform::at(Vec3::new(0.0, 0.0, -3.0)).looking_at(Vec3::ZERO);
        studio.renderer.viewpoint = Some(Viewpoint {
            place: behind.affine(),
            lens: Lens::Perspective { field_of_view: 1.0 },
            near: 0.1,
        });
        let [r, _, b] = studio.center();
        assert!(r < 50 && b > 100);
        studio.renderer.viewpoint = None;
        assert!(studio.center()[0] > 100);
    });
}

/// The card gives the times a few images later. The memory has at least the image, with
/// four bytes for each pixel.
#[test]
fn an_image_tells_what_it_cost() {
    with_every_api(|studio| {
        studio.renderer.measure_time();
        studio.camera(Vec3::Z * 5.0);
        studio.sun(-Vec3::Z, 3.0);
        studio.material("white", matte(Vec3::ONE));
        for x in [-1.0, 0.0, 1.0] {
            studio.object("cube", "white", Transform::at(Vec3::X * x));
        }
        for _ in 0..3 {
            studio.render();
        }
        let stats = studio.renderer.stats();
        let pass = |name: &str| stats.passes.iter().find(|pass| pass.node == name);
        let main = pass("scene").expect("the pipeline has it");
        assert_eq!((main.calls, main.triangles), (1, 3 * 12));
        assert_eq!(stats.scene[ACTIVE_LIGHTS], 1);
        assert_eq!(stats.scene[DRAWN_OBJECTS], 3);
        assert!(stats.memory >= u64::from(SIZE[0] * SIZE[1]) * 4);
        let needed = Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
        let flags = studio.gpu.adapter.get_downlevel_capabilities().flags;
        let can_measure = studio.gpu.device.features().contains(needed)
            && flags.contains(DownlevelFlags::NONBLOCKING_QUERY_RESOLVE);
        assert_eq!(main.time.is_some(), can_measure);
        let is_plausible = |time: PassTime| time.last < Duration::from_secs(5);
        assert!(stats.time().is_none_or(is_plausible));
        let nothing = studio.renderer.render(studio.engine.world(), [0, 0]);
        nothing.expect("a minimized window is fine");
        assert_eq!(*studio.renderer.stats(), FrameStats::default());
    });
}

/// A renderer only reads what changed since the last image. It must give the same as
/// another one that has never seen the scene.
///
/// Among the changes, an object is turned inside out, and later the same object has two
/// computed meshes instead of one of its own.
#[test]
fn every_change_shows() {
    type Step = fn(&mut Studio, &[Entity]);

    /// The world of the scene.
    ///
    /// # Arguments
    ///
    /// * `studio` - The scene.
    fn world(studio: &mut Studio) -> &mut World {
        studio.engine.world_mut()
    }
    /// Moves an entity.
    ///
    /// # Arguments
    ///
    /// * `studio` - The scene.
    /// * `entity` - The entity.
    /// * `change` - How to move it.
    fn move_to(studio: &mut Studio, entity: Entity, change: impl Fn(&mut Transform)) {
        change(&mut world(studio).get_mut::<Transform>(entity).unwrap());
    }
    let steps: [Step; 19] = [
        |_, _| {},
        |studio, all| move_to(studio, all[0], |place| place.translation.y = 1.0),
        |studio, all| move_to(studio, all[1], |place| place.translation.y = -1.0),
        |studio, all| {
            move_to(studio, all[1], |place| {
                place.scale = Vec3::new(-1.0, 2.0, 1.0)
            })
        },
        |studio, all| _ = world(studio).insert(all[2], ChildOf(all[0])).unwrap(),
        |studio, all| _ = world(studio).insert(all[0], Hidden).unwrap(),
        |studio, all| _ = world(studio).remove::<Hidden>(all[0]).unwrap(),
        |studio, all| _ = world(studio).insert(all[1], Inactive).unwrap(),
        |studio, all| _ = world(studio).remove::<Inactive>(all[1]).unwrap(),
        |studio, all| {
            let mut object = world(studio).get_mut::<MeshInstance>(all[1]).unwrap();
            object.material = "red".to_owned();
        },
        |studio, _| studio.assets(|assets| assets.insert("cube", Mesh::cuboid(Vec3::splat(0.5)))),
        |studio, _| studio.assets(|assets| _ = assets.remove::<Mesh>("cube")),
        |studio, _| studio.assets(|assets| assets.insert("cube", Mesh::cuboid(Vec3::ONE))),
        |studio, all| {
            let own = world(studio).remove::<MeshInstance>(all[1]).unwrap();
            let red = MeshInstance {
                mesh: "slab".to_owned(),
                material: "red".to_owned(),
            };
            let meshes = DrawnMeshes(vec![own, red]);
            world(studio).insert(all[1], meshes).unwrap();
        },
        |studio, all| move_to(studio, all[1], |place| place.translation.y = 0.5),
        |studio, all| _ = world(studio).remove::<DrawnMeshes>(all[1]).unwrap(),
        |studio, all| {
            let mut camera = world(studio).get_mut::<Camera>(all[3]).unwrap();
            camera.layers = vec!["ghosts".to_owned()];
        },
        |studio, all| {
            let layer = Layer("ghosts".to_owned());
            world(studio).insert(all[0], layer).unwrap();
        },
        |studio, all| assert!(world(studio).despawn(all[0])),
    ];
    with_every_api(|studio| {
        let camera = studio.camera(Vec3::Z * 6.0);
        studio.material("red", glowing(RED));
        let slab = Mesh::cuboid(Vec3::new(0.3, 2.0, 0.3));
        studio.assets(|assets| assets.insert("slab", slab));
        studio.material("white", matte(Vec3::ONE));
        studio.sun(Vec3::new(-0.5, -1.0, -1.0), 3.0);
        let places = [-1.5, 0.0, 1.5].map(|x| Transform::at(Vec3::X * x));
        let mut all = places.map(|it| studio.object("cube", "white", it)).to_vec();
        all.push(camera);
        let mut before = Vec::new();
        for (index, step) in steps.iter().enumerate() {
            step(studio, &all);
            let image = studio.render();
            let known = std::mem::replace(
                &mut studio.renderer,
                new_renderer(studio.gpu, &studio.engine),
            );
            assert!(image == studio.render(), "after the step {index}");
            assert!(image != before, "the step {index} shows");
            studio.renderer = known;
            before = image;
        }
    });
}

/// Which of the three objects of a scene are drawn, from the left.
///
/// # Arguments
///
/// * `studio` - The scene.
fn drawn(studio: &mut Studio) -> [bool; 3] {
    let image = studio.render();
    [0.2, 0.5, 0.8].map(|x| at(&image, x, 0.5)[0] > 100)
}

/// What is replaced stays until the new one is there, also a material whose images have
/// to wait. A material that replaces nothing has none of its images at first.
#[test]
fn a_large_scene_comes_over_several_images() {
    let pixels = |color: [u8; 4]| Image::new([8, 8], color.repeat(64)).unwrap();
    with_every_api(|studio| {
        studio.darken();
        studio.camera(Vec3::Z * 5.0);
        studio.renderer.sending_limit = Some(1);
        let mut objects = Vec::new();
        for (name, x) in [("a", -2.0), ("b", 0.0), ("c", 2.0)] {
            studio.assets(|assets| assets.insert(name, Mesh::cuboid(Vec3::ONE)));
            studio.material(name, glowing(Vec3::ONE));
            objects.push(studio.object(name, name, Transform::at(Vec3::X * x)));
        }
        let middle = objects[1];
        let mut images = Vec::new();
        while images.is_empty() || studio.renderer.is_waiting() {
            images.push(drawn(studio));
            assert!(images.len() < 10);
        }
        assert!(images.len() > 2 && images[0] != [true; 3]);
        assert_eq!(images.last(), Some(&[true; 3]));
        assert!(images.is_sorted_by_key(|image| image.iter().filter(|it| **it).count()));

        let flat = Vec3::new(1.0, 0.01, 1.0);
        studio.assets(|assets| {
            for name in ["a", "b", "c"] {
                assets.insert(name, Mesh::cuboid(flat));
            }
        });
        let count = |image: [bool; 3]| image.iter().filter(|it| **it).count();
        assert_eq!(count(drawn(studio)), 2);
        assert!(studio.renderer.is_waiting());
        assert_eq!(count(drawn(studio)), 1);

        studio.assets(|assets| {
            assets.insert("a", Mesh::cuboid(Vec3::ONE));
            assets.insert("dark", pixels([0, 0, 0, 255]));
            assets.insert("light", pixels([255; 4]));
        });
        while studio.renderer.is_waiting() {
            drawn(studio);
        }
        assert!(drawn(studio)[0]);
        let mut material = glowing(Vec3::ONE);
        material.images.emission = Some("dark".to_owned());
        material.images.color = Some("light".to_owned());
        studio.material("a", material);
        assert!(drawn(studio)[0] && studio.renderer.is_waiting());
        assert!(!drawn(studio)[0] && !studio.renderer.is_waiting());

        let mut material = matte(Vec3::ONE);
        material.images.color = Some("glass".to_owned());
        material.images.occlusion = Some("shade".to_owned());
        studio.assets(|assets| {
            assets.insert("glass", pixels([0, 0, 0, 255]));
            assets.insert("shade", pixels([255; 4]));
            assets.insert("d", Mesh::cuboid(Vec3::ONE));
        });
        studio.material("glass", material);
        studio.sun(Vec3::NEG_Z, 5.0);
        let object = MeshInstance {
            mesh: "d".to_owned(),
            material: "glass".to_owned(),
        };
        let world = studio.engine.world_mut();
        world.insert(middle, object).unwrap();
        assert!(drawn(studio)[1] && studio.renderer.is_waiting());
        let mut shown = Vec::new();
        while studio.renderer.is_waiting() {
            shown.push(drawn(studio)[1]);
        }
        assert_eq!((shown[0], shown.last()), (true, Some(&false)));
    });
}

/// The maps close to the eye do not go as deep as the floor.
#[test]
fn the_sun_reaches_the_floor_when_the_eye_looks_along_its_light() {
    with_every_api(|studio| {
        studio.darken();
        studio.material("white", matte(Vec3::ONE));
        let floor = Transform {
            translation: Vec3::Y * -0.5,
            scale: Vec3::new(80.0, 1.0, 80.0),
            ..Transform::default()
        };
        studio.object("cube", "white", floor);
        studio.sun(Vec3::NEG_Y, 3.0);
        let camera = studio.camera(Vec3::new(0.0, 6.0, 0.1));
        for height in [6.0, 12.0, 25.0, 50.0] {
            let place = Transform::at(Vec3::new(0.0, height, 0.1)).looking_at(Vec3::ZERO);
            studio.engine.world_mut().insert(camera, place).unwrap();
            assert!(studio.center()[0] > 150, "from {height}");
        }
    });
}

/// The inspector lets the user write 0.
#[test]
fn a_camera_that_sees_from_its_own_place_still_draws() {
    with_every_api(|studio| {
        studio.darken();
        let camera = studio.camera(Vec3::Z * 5.0);
        studio.material("red", glowing(RED));
        studio.object("cube", "red", Transform::default());
        for near in [0.0, -1.0] {
            let world = studio.engine.world_mut();
            world.get_mut::<Camera>(camera).unwrap().near = near;
            assert!(studio.center()[0] > 150, "{near}");
        }
    });
}

/// There is only room for the shadows of a few lights.
#[test]
fn lights_that_the_eye_does_not_see_leave_the_shadows_to_others() {
    with_every_api(|studio| {
        let cube = shaded_floor(studio);
        let from = Vec3::new(5.0, 5.0, 0.0);
        let light = PointLight {
            intensity: PointLight::lumens(100.0),
            ..PointLight::default()
        };
        let world = studio.engine.world_mut();
        world.spawn((light, Transform::at(from))).unwrap();
        let small = PointLight {
            intensity: PointLight::lumens(200.0),
            range: 1.45,
            ..PointLight::default()
        };
        for _ in 0..6 {
            let behind = Transform::at(Vec3::new(0.0, 7.0, 7.0));
            world.spawn((small.clone(), behind)).unwrap();
        }
        let place = world.get_mut::<Transform>(cube);
        place.unwrap().translation = from / 2.0;
        assert_eq!(studio.center(), [0; 3]);
    });
}

#[test]
fn what_the_eye_does_not_see_is_not_drawn_but_has_a_shadow() {
    with_every_api(|studio| {
        shaded_floor(studio);
        studio.camera(Vec3::new(0.0, 2.0, 2.0));
        for x in 0..20 {
            let behind = Transform::at(Vec3::new(x as f32 * 2.0, 2.0, 8.0));
            studio.object("cube", "white", behind);
        }
        studio.sun(Vec3::new(-1.0, -1.0, 0.0), 3.0);
        assert_eq!(studio.center(), [0; 3]);
        let stats = studio.renderer.stats();
        let main = stats.passes.iter().find(|pass| pass.node == "scene");
        assert_eq!(main.expect("the pipeline has it").triangles, 12);
        assert_eq!(stats.scene[DRAWN_OBJECTS], 1);
    });
}
