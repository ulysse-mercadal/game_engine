//! Hands the lights of the scene over to the renderer.

mod atlas;
mod shadows;

use bytemuck::{Zeroable, bytes_of};
use engine_api::ecs::{ChildOf, Definition, Entity, World};
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use glam::Vec3;
use light_render_types::{LightUniform, LightsUniform, MAX_LIGHTS, SceneLights};
use light_types::{ACTIVE_LIGHTS, DirectionalLight, LEFT_OUT_LIGHTS, PointLight};
use render_api::wgpu::{BufferDescriptor, BufferUsages, Device};
use render_api::{ExtractContext, Extractor, Extractors, RenderError};
use scene_render_types::viewpoint;
use scene_types::{Camera, GlobalTransform, Hidden, Layer, Layers};
use shadows::{Eye, MapRange, ShadowPlan};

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
        let [width, height] = ctx.size.map(|side| side.max(1) as f32);
        let eye = viewpoint(ctx).map(|viewpoint| Eye {
            viewpoint,
            ratio: width / height,
        });
        let mut uniform = LightsUniform::zeroed();
        let found = all(ctx.world, eye);
        uniform.count = found.uniforms.len() as u32;
        uniform.lights[..found.uniforms.len()].copy_from_slice(&found.uniforms);
        let (shadows, maps) = found.shadows.finish();
        uniform.shadows[..maps.len()].copy_from_slice(&maps);
        ctx.queue
            .write_buffer(&lights.buffer, 0, bytes_of(&uniform));
        ctx.counts
            .insert(ACTIVE_LIGHTS, found.uniforms.len() as u64);
        ctx.counts.insert(LEFT_OUT_LIGHTS, found.left_out as u64);
        lights.left_out = found.left_out;
        lights.shadows = shadows;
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
        shadows: Vec::new(),
    }
}

/// What to draw with.
#[derive(Default)]
struct Found {
    uniforms: Vec<LightUniform>,
    shadows: ShadowPlan,
    left_out: usize,
}

impl Found {
    fn add(&mut self, light: impl FnOnce(&mut ShadowPlan) -> LightUniform) {
        match self.uniforms.len() < MAX_LIGHTS {
            true => self.uniforms.push(light(&mut self.shadows)),
            false => self.left_out += 1,
        }
    }
}

/// The most useful lights first: those that light the whole scene, then those that
/// light something close to the eye, then the brightest.
fn all(world: &World, eye: Option<Eye>) -> Found {
    let children = |it| world.sources::<ChildOf>(it);
    let hidden = Hidden::spread(&world.query(), children);
    let layers = Layers::new(&world.query(), children);
    let mut found = Found::default();
    let suns = world.query::<(Entity, &DirectionalLight, &GlobalTransform)>();
    for (entity, light, place) in suns.iter() {
        let layers = layers.mask(&light.layers);
        if hidden.contains(&entity) || lights_nothing(light.received(), layers) {
            continue;
        }
        found.add(|shadows| {
            let maps = shadows.sun(light, place.forward(), layers, eye);
            uniform(place.forward(), 0.0, light.received(), 0.0, layers, maps)
        });
    }
    let points = world.query::<(Entity, &PointLight, &GlobalTransform)>();
    let mut points: Vec<_> = points
        .iter()
        .filter(|(it, light, _)| {
            let layers = layers.mask(&light.layers);
            let is_off = light.range <= 0.0 || lights_nothing(light.received(), layers);
            !is_off && !hidden.contains(it)
        })
        .collect();
    let eye = eye.map_or(Vec3::ZERO, |eye| eye.viewpoint.place.translation.into());
    let distance = |light: &PointLight, place: &GlobalTransform| {
        (place.position().distance(eye) - light.range).max(0.0)
    };
    points.sort_by(|(_, a, place_a), (_, b, place_b)| {
        let by_distance = distance(a, place_a).total_cmp(&distance(b, place_b));
        by_distance.then(b.intensity.total_cmp(&a.intensity))
    });
    for (_, light, place) in points {
        let layers = layers.mask(&light.layers);
        let radius = light.radius.max(0.0);
        found.add(|shadows| {
            let maps = shadows.point(light, place.position(), layers);
            uniform(
                place.position(),
                light.range,
                light.received(),
                radius,
                layers,
                maps,
            )
        });
    }
    found
}

/// Such a light must not take the place of another.
fn lights_nothing(received: Vec3, layers: u32) -> bool {
    layers == 0 || received.max_element() <= 0.0
}

fn uniform(
    place: Vec3,
    range: f32,
    color: Vec3,
    radius: f32,
    layers: u32,
    maps: MapRange,
) -> LightUniform {
    LightUniform {
        place: place.to_array(),
        range,
        color: color.to_array(),
        radius,
        layers,
        first_map: maps.first,
        map_count: maps.count,
        padding: 0,
    }
}
