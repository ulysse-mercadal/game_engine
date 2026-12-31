use crate::compressor::Compressor;
use crate::lightener::Lightener;
use crate::mipmaps::Mipmapper;
use crate::objects::Objects;
use crate::occlusion::{self, Depths, Seen, shown};
use crate::uploads::{Uploader, Workers};
use bytemuck::cast_slice;
use engine_api::ecs::Definition;
use engine_api::{Assets, Extensions};
use render_api::wgpu::{Buffer, BufferDescriptor, BufferUsages};
use render_api::{ExtractContext, Extractor, RenderError, Viewpoint};
use scene_render_types::{
    Batch, DeformedMeshes, Detail, Frustum, InstanceData, MeshDeformers, Occlusion, SceneMeshes,
    Sharpness, Sphere, join, viewpoint,
};
use scene_types::{DRAWN_OBJECTS, IMAGE_MEMORY};
use std::ops::Range;

pub struct ExtractMeshes;

impl Extractor for ExtractMeshes {
    fn provides(&self) -> Definition {
        Definition::resource::<SceneMeshes>()
    }

    fn extract(&self, ctx: &mut ExtractContext) -> Result<(), RenderError> {
        let deformed = deform(ctx)?;
        let assets = ctx.world.resource::<Assets>();
        let assets = assets.ok_or_else(|| RenderError::new("the world has no assets"))?;
        let old = ctx.inputs.remove::<SceneMeshes>();
        if old.is_none() {
            forget_versions(ctx);
        }
        let old = old.map(|old| (old.instances, old.uploads));
        let (buffer, uploads) = old.unzip();
        let sending = std::mem::take(ctx.sending);
        let uploads = uploads.unwrap_or_default();
        let mut mipmapper = ctx.inputs.remove::<Mipmapper>();
        let mut lightener = ctx.inputs.remove::<Lightener>().unwrap_or_default();
        lightener.follow(ctx.world);
        let mut compressor = ctx.inputs.remove::<Compressor>().unwrap_or_default();
        compressor.follow(ctx);
        let mut uploader = Uploader::new(
            ctx.device,
            ctx.queue,
            sending,
            uploads,
            Workers {
                mipmapper: &mut mipmapper,
                lightener: &mut lightener,
                compressor: &mut compressor,
            },
        );

        let mut objects = ctx.inputs.remove::<Objects>().unwrap_or_default();
        let changed = objects.update(ctx, &deformed, |name| uploader.mesh(&assets, name));
        let [width, height] = ctx.size.map(|side| side.max(1) as f32);
        let eye = viewpoint(ctx);
        let frustum = eye.map(|eye| Frustum::new(&eye, width / height));
        let levels = eye.map(|eye| choose_levels(ctx, &objects, &eye));
        let batches = objects.groups().filter_map(|group| {
            let all = group.instances.clone();
            let visible = match &frustum {
                Some(frustum) => frustum.visible(&objects.bounds, all).0,
                None => vec![all],
            };
            Some(Batch {
                mesh: group.uploaded.clone()?,
                material: uploader.material(&assets, &group.material),
                instances: group.instances.clone(),
                visible,
                shown: Vec::new(),
                mirrored: group.mirrored,
            })
        });
        let mut batches: Vec<_> = batches.collect();
        let levels = levels.unwrap_or_default();
        let occlusion = ctx.settings.get::<Occlusion>().copied().unwrap_or_default();
        let depths = eye.filter(|_| occlusion.is_on).and_then(|eye| {
            let seen = Seen {
                eye: &eye,
                size: ctx.size,
                batches: &batches,
                bounds: &objects.bounds,
                levels: &levels,
            };
            occlusion::draw(&seen, |row| objects.place(row))
        });
        let drawn = leave_hidden_out(depths.as_ref(), &objects.bounds, &mut batches);
        let (uploads, sending) = uploader.finish();
        *ctx.sending = sending;
        if let Some(mipmapper) = mipmapper {
            ctx.inputs.insert(mipmapper);
        }
        ctx.inputs.insert(lightener);
        ctx.inputs.insert(compressor);
        ctx.counts.insert(DRAWN_OBJECTS, drawn as u64);
        let memory: u64 = uploads.images.values().map(|image| image.bytes).sum();
        ctx.counts.insert(IMAGE_MEMORY, memory / 1024);
        ctx.inputs.insert(SceneMeshes {
            instances: write_instances(ctx, buffer, &objects.instances, changed),
            entities: objects.entities.clone(),
            bounds: objects.bounds.clone(),
            levels,
            blended: blended(eye.as_ref(), &objects.bounds, &batches),
            batches,
            uploads,
        });
        ctx.inputs.insert(objects);
        Ok(())
    }
}

/// Forgets which better versions of the assets were made. They are given once, so they must be made again when what was
/// sent is gone.
///
/// # Arguments
///
/// * `ctx` - What is kept from one frame to the next.
fn forget_versions(ctx: &mut ExtractContext) {
    ctx.inputs.remove::<Lightener>();
    ctx.inputs.remove::<Compressor>();
}

/// Finds which instances to draw, and returns how many there are.
///
/// # Arguments
///
/// * `depths` - What hides the others, if that is known.
/// * `bounds` - Around every instance.
/// * `batches` - What the eye may see. They get what to draw.
fn leave_hidden_out(depths: Option<&Depths>, bounds: &[Sphere], batches: &mut [Batch]) -> usize {
    let mut drawn = 0;
    for batch in batches {
        let (shown, count) = match depths {
            Some(depths) => join(shown(depths, bounds, &batch.visible)),
            None => (
                batch.visible.clone(),
                batch.visible.iter().map(|it| it.len()).sum(),
            ),
        };
        batch.shown = shown;
        drawn += count;
    }
    drawn
}

/// What to draw over the rest because it is seen through, from the furthest to the closest: the place of its batch, and its instance.
///
/// # Arguments
///
/// * `eye` - Where the scene is seen from.
/// * `bounds` - Around every instance.
/// * `batches` - What the eye may see.
fn blended(eye: Option<&Viewpoint>, bounds: &[Sphere], batches: &[Batch]) -> Vec<(usize, u32)> {
    let Some(to_eye) = eye.map(Viewpoint::to_eye) else {
        return Vec::new();
    };
    let found = batches.iter().enumerate().filter(|(_, it)| it.is_blended());
    let found = found.flat_map(|(index, batch)| {
        let instances = batch.shown.iter().cloned().flatten();
        instances.map(move |instance| (index, instance))
    });
    let mut found: Vec<_> = found.collect();
    let height = |(_, instance): &(usize, u32)| {
        let center = bounds[*instance as usize].center;
        to_eye.transform_point3(center).z
    };
    found.sort_by(|a, b| height(a).total_cmp(&height(b)));
    found
}

/// Which version of its mesh each instance shows. The last ones are left out if they show the whole one.
///
/// # Arguments
///
/// * `ctx` - The settings and the size of the view.
/// * `objects` - What there is to draw.
/// * `eye` - Where it is seen from.
fn choose_levels(ctx: &ExtractContext, objects: &Objects, eye: &Viewpoint) -> Vec<u8> {
    let detail = ctx.settings.get::<Detail>().copied().unwrap_or_default();
    let sharpness = Sharpness::new(eye, ctx.size[1], detail);
    let mut levels = Vec::new();
    for group in objects.groups() {
        let Some(mesh) = group.uploaded.as_ref().filter(|it| it.levels.len() > 1) else {
            continue;
        };
        let instances = group.instances.start as usize..group.instances.end as usize;
        levels.resize(instances.end.max(levels.len()), 0);
        let bounds = &objects.bounds[instances.clone()];
        for (level, bounds) in levels[instances].iter_mut().zip(bounds) {
            *level = sharpness.level(mesh, *bounds);
        }
    }
    levels
}

/// The meshes that plugins replace. If several plugins replace meshes of the same
/// object, only those of the last one count. Fails if one of the plugins does.
///
/// # Arguments
///
/// * `ctx` - The world and the card.
fn deform(ctx: &mut ExtractContext) -> Result<DeformedMeshes, RenderError> {
    let mut all = DeformedMeshes::new();
    let extensions = ctx.world.resource::<Extensions>();
    let deformers = extensions.iter().flat_map(|it| it.get::<MeshDeformers>());
    for deformer in deformers {
        let deformed = deformer.call(|it| it.deform(ctx));
        let panicked = || RenderError::new(format!("`{}` panicked", deformer.plugin()));
        all.extend(deformed.ok_or_else(panicked)??);
    }
    Ok(all)
}

/// Sends the rows that changed to the buffer of the frame before, or all of them to a
/// new one if it is too small. A new one has room to grow, so that adding objects one
/// by one stays cheap.
///
/// # Arguments
///
/// * `ctx` - The world and the card.
/// * `old` - The buffer of the frame before.
/// * `instances` - All the rows.
/// * `changed` - The parts that changed.
fn write_instances(
    ctx: &ExtractContext,
    old: Option<Buffer>,
    instances: &[InstanceData],
    changed: Vec<Range<usize>>,
) -> Buffer {
    let needed = size_of_val(instances) as u64;
    let fitting = old.filter(|buffer| buffer.size() >= needed);
    let changed = match fitting {
        Some(_) => changed,
        None => std::iter::once(0..instances.len()).collect(),
    };
    let buffer = fitting.unwrap_or_else(|| {
        let size = needed.max(size_of::<InstanceData>() as u64);
        ctx.device.create_buffer(&BufferDescriptor {
            label: Some("scene instances"),
            size: size.next_power_of_two(),
            usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    });
    for rows in changed {
        let start = rows.start * size_of::<InstanceData>();
        let bytes = cast_slice(&instances[rows]);
        ctx.queue.write_buffer(&buffer, start as u64, bytes);
    }
    buffer
}
