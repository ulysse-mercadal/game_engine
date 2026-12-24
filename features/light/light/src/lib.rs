//! Hands the lights of the scene over to the renderer.

use bytemuck::{Zeroable, bytes_of};
use engine_api::ecs::{Definition, World};
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use light_types::{
    DirectionalLight, LightUniform, LightsUniform, MAX_LIGHTS, PointLight, SceneLights,
};
use render_api::wgpu::{BufferDescriptor, BufferUsages, Device};
use render_api::{ExtractContext, Extractor, Extractors, RenderError};
use scene_types::GlobalTransform;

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
        let mut count = 0;
        for light in all(ctx.world) {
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

/// Directional lights come first, because they light the whole scene.
fn all(world: &World) -> Vec<LightUniform> {
    let suns = world.query::<(&DirectionalLight, &GlobalTransform)>();
    let suns = suns.iter().map(|(light, place)| LightUniform {
        place: place.forward().to_array(),
        range: 0.0,
        color: (light.color * light.illuminance).to_array(),
        padding: 0.0,
    });
    let mut all: Vec<_> = suns.collect();
    let points = world.query::<(&PointLight, &GlobalTransform)>();
    let lit = points.iter().filter(|(light, _)| light.range > 0.0);
    all.extend(lit.map(|(light, place)| LightUniform {
        place: place.position().to_array(),
        range: light.range,
        color: (light.color * light.intensity).to_array(),
        padding: 0.0,
    }));
    all
}
