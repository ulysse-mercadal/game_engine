//! Hands the lights of the scene over to the renderer.

mod atlas;
mod grid;
mod masks;
mod shadows;
mod tables;

use bytemuck::{Zeroable, bytes_of};
use engine_api::ecs::{ChildOf, Definition, Entity, World};
use engine_api::{Assets, LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use glam::Vec3;
use grid::share_out;
use light_render_types::{GridUniform, LightUniform, LightsUniform, MAX_LIGHTS, SceneLights};
use light_types::{ACTIVE_LIGHTS, DirectionalLight, LEFT_OUT_LIGHTS, PointLight};
use masks::Masks;
use render_api::wgpu::{Buffer, BufferDescriptor, BufferUsages, Device, TextureFormat};
use render_api::{ExtractContext, Extractor, Extractors, RenderError};
use scene_render_types::{Frustum, Sphere, viewpoint};
use scene_types::{Camera, GlobalTransform, Hidden, Layer, Layers};
use shadows::{Eye, ShadowPlan};
use std::cmp::Ordering;
use tables::send;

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
        let buffer = old.as_ref().map(|old| old.buffer.clone());
        let buffer = buffer.unwrap_or_else(|| create_buffer(ctx.device));
        let [width, height] = ctx.size.map(|side| side.max(1) as f32);
        let eye = viewpoint(ctx).map(|viewpoint| Eye {
            viewpoint,
            ratio: width / height,
        });
        let mut uniform = LightsUniform::zeroed();
        let assets = ctx.world.resource::<Assets>();
        let old_layers = old.as_ref().map_or(&[][..], |old| &old.masks.revisions);
        let (found, masks) = all(ctx.world, assets.as_deref(), eye, old_layers);
        let (lights, cells) = found.share_out(eye, &mut uniform.grid);
        let (shadows, maps) = found.shadows.finish();
        uniform.shadows[..maps.len()].copy_from_slice(&maps);
        ctx.queue.write_buffer(&buffer, 0, bytes_of(&uniform));
        ctx.counts.insert(ACTIVE_LIGHTS, lights.len() as u64);
        ctx.counts.insert(LEFT_OUT_LIGHTS, found.left_out as u64);
        let (device, queue) = (ctx.device, ctx.queue);
        let old_lights = old.as_ref().map(|old| &old.lights);
        let lights = send(
            device,
            queue,
            old_lights,
            TextureFormat::Rgba32Uint,
            &found.uniforms,
        );
        let old_cells = old.as_ref().map(|old| &old.cells);
        let cells = send(device, queue, old_cells, TextureFormat::R32Uint, &cells);
        ctx.inputs.insert(SceneLights {
            buffer,
            lights,
            cells,
            left_out: found.left_out,
            shadows,
            masks: masks.texture(device, queue, old.map(|old| old.masks)),
        });
        Ok(())
    }
}

/// A buffer for the grid of the lights and their shadows.
///
/// # Arguments
///
/// * `device` - The device.
fn create_buffer(device: &Device) -> Buffer {
    device.create_buffer(&BufferDescriptor {
        label: Some("lights"),
        size: size_of::<LightsUniform>() as u64,
        usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// What to draw with.
#[derive(Default)]
struct Found {
    /// Those that reach everything first.
    uniforms: Vec<LightUniform>,
    /// What each of the others reaches.
    reaches: Vec<Sphere>,
    shadows: ShadowPlan,
    left_out: usize,
}

impl Found {
    /// Adds a light, or counts it as left out if there are already too many.
    ///
    /// # Arguments
    ///
    /// * `light` - Makes the light, and plans its shadows. Only runs if there is room.
    fn add(&mut self, light: impl FnOnce(&mut ShadowPlan) -> LightUniform) {
        match self.uniforms.len() < MAX_LIGHTS {
            true => self.uniforms.push(light(&mut self.shadows)),
            false => self.left_out += 1,
        }
    }

    /// The lights, with those to look at everywhere first, and the lights of each cell.
    ///
    /// # Arguments
    ///
    /// * `eye` - What the camera sees, or nothing without a camera.
    /// * `grid` - Gets how to find the cell of a point.
    fn share_out(&self, eye: Option<Eye>, grid: &mut GridUniform) -> (Vec<LightUniform>, Vec<u32>) {
        let Some(eye) = eye else {
            return (self.uniforms.clone(), Vec::new());
        };
        let (suns, points) = self
            .uniforms
            .split_at(self.uniforms.len() - self.reaches.len());
        let shares = share_out(eye, &self.reaches, suns.len());
        *grid = shares.grid;
        let points = points.iter().zip(shares.is_everywhere);
        let (everywhere, others): (Vec<_>, Vec<_>) = points.partition(|(_, it)| *it);
        let points = everywhere.into_iter().chain(others).map(|(light, _)| light);
        (suns.iter().chain(points).copied().collect(), shares.cells)
    }
}

/// The most useful lights first: those that light the whole scene, then the points
/// that reach something that the eye may see.
///
/// # Arguments
///
/// * `world` - The world.
/// * `assets` - The assets, where the masks are.
/// * `eye` - What the camera sees, or nothing without a camera.
/// * `old_masks` - The layers of the masks in the frame before.
fn all<'a>(
    world: &World,
    assets: Option<&'a Assets>,
    eye: Option<Eye>,
    old_masks: &[u64],
) -> (Found, Masks<'a>) {
    let children = |it| world.sources::<ChildOf>(it);
    let hidden = Hidden::spread(&world.query(), children);
    let layers = Layers::new(&world.query(), children);
    let mut found = Found::default();
    let suns = world.query::<(Entity, &DirectionalLight, &GlobalTransform)>();
    for (entity, light, place) in suns.iter() {
        let layers = layers.mask(&light.layers);
        if !hidden.contains(&entity) && !lights_nothing(light.received(), layers) {
            found.add(|shadows| sun(light, place, layers, eye, shadows));
        }
    }
    let frustum = eye.map(|eye| Frustum::new(&eye.viewpoint, eye.ratio));
    let points = world.query::<(Entity, &PointLight, &GlobalTransform)>();
    let points = points.iter().filter_map(|(entity, light, place)| {
        let layers = layers.mask(&light.layers);
        let is_off = light.range <= 0.0 || lights_nothing(light.received(), layers);
        let is_seen = frustum.is_none_or(|frustum| frustum.sees(reach(light, place)));
        let is_drawn = is_seen && !is_off && !hidden.contains(&entity);
        is_drawn.then_some((light, place, layers))
    });
    let mut points: Vec<_> = points.collect();
    let eye = eye.map_or(Vec3::ZERO, |eye| eye.viewpoint.place.translation.into());
    points.sort_by(|(a, place_a, _), (b, place_b, _)| closest_to(eye, (a, place_a), (b, place_b)));
    let room = MAX_LIGHTS - found.uniforms.len();
    let names = points.iter().take(room).map(|(it, ..)| &it.mask);
    let masks = Masks::new(assets, names, old_masks);
    let reaches = points.iter().take(room);
    found.reaches = reaches
        .map(|(light, place, _)| reach(light, place))
        .collect();
    for (light, place, layers) in points {
        found.add(|shadows| point(light, place, layers, masks.place(&light.mask), shadows));
    }
    (found, masks)
}

/// What a light that goes in every direction reaches.
///
/// # Arguments
///
/// * `light` - The light.
/// * `place` - Where it is.
fn reach(light: &PointLight, place: &GlobalTransform) -> Sphere {
    Sphere {
        center: place.position(),
        radius: light.range,
    }
}

/// Those that light something close to the eye come first, then the brightest.
///
/// # Arguments
///
/// * `eye` - Where the eye is.
/// * `a` - The first light.
/// * `place_a` - Where the first light is.
/// * `b` - The second light.
/// * `place_b` - Where the second light is.
fn closest_to(
    eye: Vec3,
    (a, place_a): (&PointLight, &GlobalTransform),
    (b, place_b): (&PointLight, &GlobalTransform),
) -> Ordering {
    let distance = |light: &PointLight, place: &GlobalTransform| {
        (place.position().distance(eye) - light.range).max(0.0)
    };
    let by_distance = distance(a, place_a).total_cmp(&distance(b, place_b));
    by_distance.then(b.intensity.total_cmp(&a.intensity))
}

/// Whether a light reaches no layer, or has no strength. Such a light must not take the
/// place of another.
///
/// # Arguments
///
/// * `received` - The color of the light, multiplied by its strength.
/// * `layers` - The layers that the light reaches, one bit for each.
fn lights_nothing(received: Vec3, layers: u32) -> bool {
    layers == 0 || received.max_element() <= 0.0
}

/// What the shaders know of a light that comes from one direction.
///
/// # Arguments
///
/// * `light` - The light.
/// * `place` - Where the light is and where it goes.
/// * `layers` - The layers that the light reaches, one bit for each.
/// * `eye` - What the camera sees, or nothing without a camera.
/// * `shadows` - The maps of the frame, to which those of the light are added.
fn sun(
    light: &DirectionalLight,
    place: &GlobalTransform,
    layers: u32,
    eye: Option<Eye>,
    shadows: &mut ShadowPlan,
) -> LightUniform {
    let maps = shadows.sun(light, place.forward(), layers, eye);
    LightUniform {
        place: place.forward().to_array(),
        color: light.received().to_array(),
        layers,
        first_map: maps.first,
        map_count: maps.count,
        ..LightUniform::zeroed()
    }
}

/// What the shaders know of a light that goes in every direction.
///
/// # Arguments
///
/// * `light` - The light.
/// * `place` - Where the light is, and how its mask is turned.
/// * `layers` - The layers that the light reaches, one bit for each.
/// * `mask` - Layer of its mask, from 1. 0 without a mask.
/// * `shadows` - The maps of the frame, to which those of the light are added.
fn point(
    light: &PointLight,
    place: &GlobalTransform,
    layers: u32,
    mask: u32,
    shadows: &mut ShadowPlan,
) -> LightUniform {
    let maps = shadows.point(light, place.position(), layers);
    LightUniform {
        place: place.position().to_array(),
        range: light.range,
        color: light.received().to_array(),
        radius: light.radius.max(0.0),
        layers,
        first_map: maps.first,
        map_count: maps.count,
        mask,
        turn: place.rotation().inverse().to_array(),
    }
}
