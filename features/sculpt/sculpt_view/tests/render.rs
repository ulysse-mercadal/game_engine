//! Draws the mask of a cube with every graphics API of the machine.

use edit_mesh_types::{EditableMesh, ReplaceMesh};
use engine::Engine;
use engine_api::ecs::Entity;
use engine_api::{Assets, Command, Tasks};
use glam::Vec3;
use mesh_testing::cube;
use render::{Gpu, Renderer, ShaderFolder};
use render_api::Pipeline;
use scene_types::{Camera, DrawnMeshes, Mesh, Transform};
use sculpt_types::{DrawnMask, ShownMask};
use std::sync::Arc;
use std::time::Duration;

const SIZE: [u32; 2] = [200, 200];
const BELOW: &str = include_str!("../../../debug_view/debug_view_editor/src/unlit.json");
const MASK: &str = include_str!("../../sculpt_editor/src/mask.json");

/// A cube in front of the camera.
struct Studio {
    gpu: &'static Gpu,
    engine: Engine,
    renderer: Renderer,
    object: Entity,
}

impl Studio {
    /// Prepares the scene.
    ///
    /// # Arguments
    ///
    /// * `gpu` - What draws it.
    fn new(gpu: &'static Gpu) -> Self {
        let mut engine = Engine::default();
        let plugins = [
            &scene::ENGINE_PLUGIN,
            &modeling::ENGINE_PLUGIN,
            &overlay::ENGINE_PLUGIN,
            &debug_view::ENGINE_PLUGIN,
            &sculpt_view::ENGINE_PLUGIN,
        ];
        let plugins = plugins.map(|plugin| (plugin.create)()).into();
        engine.install(plugins).expect("the plugins start");
        let world = engine.world_mut();
        let eye = Transform::at(Vec3::Z * 6.0).looking_at(Vec3::ZERO);
        world.spawn((Camera::default(), eye)).unwrap();
        let replace = Box::new(ReplaceMesh::new("cube", cube()));
        replace.apply(world).unwrap();
        let source = EditableMesh {
            path: "cube".to_owned(),
        };
        let object = world.spawn((source, Transform::default())).unwrap();
        let mut pipeline = Pipeline::from_text(BELOW).expect("the pipeline is valid");
        let mask = Pipeline::from_text(MASK).expect("the overlay is valid");
        pipeline.add_overlay("mask", &mask).unwrap();
        let mut renderer = Renderer::new(&gpu.adapter, gpu.device.clone(), gpu.queue.clone());
        let loaded = renderer.load(pipeline, engine.world(), &ShaderFolder::new("."), SIZE);
        loaded.expect("the pipeline works");
        for _ in 0..4 {
            engine.update(Duration::ZERO);
            engine.world().resource::<Tasks>().unwrap().wait();
        }
        Self {
            gpu,
            engine,
            renderer,
            object,
        }
    }

    /// The mask of the vertices that are drawn.
    ///
    /// # Arguments
    ///
    /// * `value` - Gives the one of a vertex, from its height.
    fn mask(&self, value: impl Fn(f32) -> f32) -> DrawnMask {
        let world = self.engine.world();
        let drawn = world.get::<DrawnMeshes>(self.object).unwrap();
        let name = drawn.0[0].mesh.clone();
        let assets = world.resource::<Assets>().unwrap();
        let mesh = assets.get::<Mesh>(&name).unwrap();
        let heights = mesh.vertices().iter().map(|it| it.position[1]);
        let values: Vec<_> = heights.map(value).collect();
        DrawnMask::new(name, &values)
    }

    /// Draws a frame, and returns the colors in the middle of some of its lines.
    ///
    /// # Arguments
    ///
    /// * `mask` - The mask to show, if any.
    /// * `lines` - From the top.
    fn draw<const N: usize>(
        &mut self,
        mask: Option<&DrawnMask>,
        lines: [usize; N],
    ) -> [[u8; 3]; N] {
        let settings = &mut self.renderer.settings;
        match mask {
            Some(mask) => settings.insert(ShownMask {
                object: self.object,
                meshes: Arc::new(vec![mask.clone()]),
            }),
            None => _ = settings.remove::<ShownMask>(),
        }
        self.renderer.render(self.engine.world(), SIZE).unwrap();
        let image = self.renderer.image().unwrap();
        let image = self.gpu.read(&image.texture).unwrap();
        let width = SIZE[0] as usize;
        lines.map(|line| {
            let start = (line * width + width / 2) * 4;
            [image[start], image[start + 1], image[start + 2]]
        })
    }
}

#[test]
fn what_is_protected_is_darker() {
    for gpu in render_testing::all() {
        let mut studio = Studio::new(gpu);
        let lines = [2, 72, 128];
        let without = studio.draw(None, lines);
        let mut mask = studio.mask(|height| height.max(0.0));
        let [outside, high, low] = studio.draw(Some(&mask), lines);
        assert_eq!(outside, without[0]);
        assert!(high[0] < low[0], "{high:?}, {low:?}");
        assert!(low[0] < without[2][0], "{low:?}, {without:?}");
        let all: Vec<_> = (0..mask.count() as u32).map(|it| (it, 1.0)).collect();
        mask.change(&all);
        let [outside, darker, low] = studio.draw(Some(&mask), lines);
        assert_eq!(outside, without[0]);
        assert!(darker[0] < high[0], "{darker:?}, {high:?}");
        assert!(low[0] < without[2][0] / 3 * 2, "{low:?}, {without:?}");
        assert_eq!(studio.draw(None, lines), without);
    }
}

/// The mesh of an object can change just before its mask does.
#[test]
fn a_mask_of_another_size_is_not_drawn() {
    for gpu in render_testing::all() {
        let mut studio = Studio::new(gpu);
        let lines = [2, 72, 128];
        let without = studio.draw(None, lines);
        let whole = studio.mask(|_| 1.0);
        for count in [0, 2, whole.count() + 1] {
            let other = DrawnMask::new(whole.name.clone(), &vec![1.0; count]);
            assert_eq!(studio.draw(Some(&other), lines), without);
        }
        assert_ne!(studio.draw(Some(&whole), lines), without);
    }
}
