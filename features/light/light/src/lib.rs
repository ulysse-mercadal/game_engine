//! Hands the lights of the scene over to the renderer.

use bytemuck::{Zeroable, bytes_of};
use engine_api::ecs::{ChildOf, Definition, Entity, World};
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use glam::Vec3;
use light_render_types::{LightUniform, LightsUniform, MAX_LIGHTS, SceneLights};
use light_types::{DirectionalLight, PointLight};
use render_api::wgpu::{BufferDescriptor, BufferUsages, Device};
use render_api::{ExtractContext, Extractor, Extractors, RenderError};
use scene_render_types::viewpoint;
use scene_types::{Camera, GlobalTransform, Hidden, Layer, Layers};

#[derive(Default)]
struct LightPlugin;

export_plugin!(LightPlugin);

impl LogicPlugin for LightPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("light", env!("CARGO_PKG_VERSION")).depends_on("scene")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.component::<PointLight>();
        registrar.component::<DirectionalLight>();
        registrar.component::<GlobalTransform>();
        registrar.component::<Camera>();
        registrar.component::<Hidden>();
        registrar.component::<Layer>();
        registrar.component::<ChildOf>();
        registrar.provide::<Extractors>(Box::new(ExtractLights));
    }
}

struct ExtractLights;

impl Extractor for ExtractLights {
    fn provides(&self) -> Definition {
        Definition::resource::<SceneLights>()
    }

    fn extract(&self, ctx: &mut ExtractContext) -> Result<(), RenderError> {
        let old = ctx.inputs.remove::<SceneLights>();
        let mut lights = old.unwrap_or_else(|| create(ctx.device));
        let mut uniform = LightsUniform::zeroed();
        let eye = viewpoint(ctx).map(|eye| eye.place.translation.into());
        let eye = eye.unwrap_or(Vec3::ZERO);
        let mut count = 0;
        for light in all(ctx.world, eye) {
            if let Some(slot) = uniform.lights.get_mut(count) {
                *slot = light;
            }
            count += 1;
        }
        uniform.count = count.min(MAX_LIGHTS) as u32;
        lights.left_out = count.saturating_sub(MAX_LIGHTS);
        ctx.queue
            .write_buffer(&lights.buffer, 0, bytes_of(&uniform));
        ctx.inputs.insert(lights);
        Ok(())
    }
}

fn create(device: &Device) -> SceneLights {
    SceneLights {
        buffer: device.create_buffer(&BufferDescriptor {
            label: Some("lights"),
            size: size_of::<LightsUniform>() as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }),
        left_out: 0,
    }
}

/// The most useful lights first: those that light the whole scene, then those that
/// light something close to the eye, then the brightest.
fn all(world: &World, eye: Vec3) -> Vec<LightUniform> {
    let children = |it| world.sources::<ChildOf>(it);
    let hidden = Hidden::spread(&world.query(), children);
    let layers = Layers::new(&world.query(), children);
    let suns = world.query::<(Entity, &DirectionalLight, &GlobalTransform)>();
    let suns = suns.iter().filter(|(it, ..)| !hidden.contains(it));
    let suns = suns.map(|(_, light, place)| LightUniform {
        place: place.forward().to_array(),
        range: 0.0,
        color: light.received().to_array(),
        radius: 0.0,
        layers: layers.mask(&light.layers),
        padding: [0; 3],
    });
    let points = world.query::<(Entity, &PointLight, &GlobalTransform)>();
    let mut points: Vec<_> = points
        .iter()
        .filter(|(it, light, _)| light.range > 0.0 && !hidden.contains(it))
        .collect();
    let distance = |light: &PointLight, place: &GlobalTransform| {
        (place.position().distance(eye) - light.range).max(0.0)
    };
    points.sort_by(|(_, a, place_a), (_, b, place_b)| {
        let by_distance = distance(a, place_a).total_cmp(&distance(b, place_b));
        by_distance.then(b.intensity.total_cmp(&a.intensity))
    });
    let points = points.into_iter().map(|(_, light, place)| LightUniform {
        place: place.position().to_array(),
        range: light.range,
        color: light.received().to_array(),
        radius: light.radius.max(0.0),
        layers: layers.mask(&light.layers),
        padding: [0; 3],
    });
    suns.chain(points).collect()
}
