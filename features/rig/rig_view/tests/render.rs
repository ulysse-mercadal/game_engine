//! Draws the weights of a cube with every graphics API of the machine.

use edit_mesh_types::{Domain, EditableMesh, ReplaceMesh, Weight, Weights};
use engine::Engine;
use engine_api::ecs::Entity;
use engine_api::{Command, Tasks};
use glam::Vec3;
use mesh_testing::cube;
use render::{Gpu, Renderer, ShaderFolder};
use render_api::Pipeline;
use rig_types::PaintedWeights;
use scene_types::{Camera, Transform};
use std::time::Duration;

const SIZE: [u32; 2] = [200, 200];
const BELOW: &str = include_str!("../../../debug_view/debug_view_editor/src/unlit.json");
const WEIGHTS: &str = include_str!("../../rig_editor/src/weights/weights.json");

/// A cube in front of the camera, that the bone `top` pulls by its upper half.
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
            &rig_view::ENGINE_PLUGIN,
        ];
        let plugins = plugins.map(|plugin| (plugin.create)()).into();
        engine.install(plugins).expect("the plugins start");
        let mut mesh = cube();
        let weight = |vertex: u32| Weight {
            group: 0,
            value: mesh.position(vertex).y.max(0.0),
        };
        let vertices = 0..mesh.count(Domain::Vertex) as u32;
        let vertices = vertices.map(|vertex| vec![weight(vertex)]).collect();
        let weights = Weights::new(vec!["top".to_owned()], vertices).unwrap();
        mesh.set_weights(weights).unwrap();
        let world = engine.world_mut();
        let eye = Transform::at(Vec3::Z * 6.0).looking_at(Vec3::ZERO);
        world.spawn((Camera::default(), eye)).unwrap();
        let replace = Box::new(ReplaceMesh::new("cube", mesh));
        replace.apply(world).unwrap();
        let source = EditableMesh {
            path: "cube".to_owned(),
        };
        let object = world.spawn((source, Transform::default())).unwrap();
        let mut pipeline = Pipeline::from_text(BELOW).expect("the pipeline is valid");
        let weights = Pipeline::from_text(WEIGHTS).expect("the overlay is valid");
        pipeline.add_overlay("weights", &weights).unwrap();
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

    /// Draws a frame, and returns the colors in the middle of some of its lines.
    ///
    /// # Arguments
    ///
    /// * `bone` - The one to show, if any.
    /// * `lines` - From the top.
    fn draw<const N: usize>(&mut self, bone: Option<&str>, lines: [usize; N]) -> [[u8; 3]; N] {
        match bone {
            Some(bone) => self.renderer.settings.insert(PaintedWeights {
                object: self.object,
                bone: bone.to_owned(),
            }),
            None => _ = self.renderer.settings.remove::<PaintedWeights>(),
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
fn what_a_bone_pulls_is_red() {
    for gpu in render_testing::all() {
        let mut studio = Studio::new(gpu);
        let lines = [2, 72, 100, 128];
        let without = studio.draw(None, lines);
        let [outside, high, middle, low] = studio.draw(Some("top"), lines);
        assert_eq!(outside, without[0]);
        assert!(high[0] > 200 && high[2] < 60, "{high:?}");
        assert!(middle[1] > 200, "{middle:?}");
        assert!(low[2] > 200 && low[0] < 60, "{low:?}");
        let [_, high, ..] = studio.draw(Some("other"), lines);
        assert!(high[2] > 200 && high[0] < 60, "{high:?}");
        assert_eq!(studio.draw(None, lines), without);
    }
}
