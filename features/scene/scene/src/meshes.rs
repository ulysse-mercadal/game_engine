use crate::lightener::Lightener;
use crate::mipmaps::Mipmapper;
use crate::objects::Objects;
use crate::occlusion::{self, shown};
use crate::uploads::Uploader;
use bytemuck::cast_slice;
use engine_api::ecs::Definition;
use engine_api::{Assets, Extensions};
use render_api::wgpu::{Buffer, BufferDescriptor, BufferUsages};
use render_api::{ExtractContext, Extractor, RenderError, Viewpoint};
use scene_render_types::{
    Batch, DeformedMeshes, Detail, Frustum, InstanceData, MeshDeformers, Occlusion, SceneMeshes,
    Sharpness, join, viewpoint,
};
use scene_types::DRAWN_OBJECTS;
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
        let old = old.map(|old| (old.instances, old.uploads));
        let (buffer, uploads) = old.unzip();
        let sending = std::mem::take(ctx.sending);
        let uploads = uploads.unwrap_or_default();
        let mut mipmapper = ctx.inputs.remove::<Mipmapper>();
        let mut lightener = ctx.inputs.remove::<Lightener>().unwrap_or_default();
        lightener.follow(ctx.world);
        let mut uploader = Uploader::new(
            ctx.device,
            ctx.queue,
            sending,
            uploads,
            &mut mipmapper,
            &mut lightener,
        );

        let mut objects = ctx.inputs.remove::<Objects>().unwrap_or_default();
        let changed = objects.update(ctx, &deformed, |name| uploader.mesh(&assets, name));
        let [width, height] = ctx.size.map(|side| side.max(1) as f32);
        let eye = viewpoint(ctx);
        let frustum = eye.map(|eye| Frustum::new(&eye, width / height));
        let levels = eye.map(|eye| choose_levels(ctx, &objects, &eye));
        let batches = objects.groups.iter().filter_map(|group| {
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
        let drawn = leave_hidden_out(ctx, eye.as_ref(), &objects, &mut batches);
        let (uploads, sending) = uploader.finish();
        *ctx.sending = sending;
        if let Some(mipmapper) = mipmapper {
            ctx.inputs.insert(mipmapper);
        }
        ctx.inputs.insert(lightener);
        ctx.counts.insert(DRAWN_OBJECTS, drawn as u64);
        ctx.inputs.insert(SceneMeshes {
            instances: write_instances(ctx, buffer, &objects.instances, changed),
            entities: objects.entities.clone(),
            bounds: objects.bounds.clone(),
            levels: levels.unwrap_or_default(),
            batches,
            uploads,
        });
        ctx.inputs.insert(objects);
        Ok(())
    }
}

/// Finds which instances to draw, and returns how many there are.
///
/// # Arguments
///
/// * `ctx` - The settings and the size of the view.
/// * `eye` - Where the scene is seen from, if there is a camera.
/// * `objects` - What there is to draw.
/// * `batches` - The same, on the card. They get what to draw.
fn leave_hidden_out(
    ctx: &ExtractContext,
    eye: Option<&Viewpoint>,
    objects: &Objects,
    batches: &mut [Batch],
) -> usize {
    let occlusion = ctx.settings.get::<Occlusion>().copied();
    let eye = eye.filter(|_| occlusion.unwrap_or_default().is_on);
    let place = |row: usize| objects.place(row);
    let depths =
        eye.and_then(|eye| occlusion::draw(eye, ctx.size, batches, &objects.bounds, place));
    let mut drawn = 0;
    for batch in batches {
        let (shown, count) = match &depths {
            Some(depths) => join(shown(depths, &objects.bounds, &batch.visible)),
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
    for group in &objects.groups {
        let Some(mesh) = group.uploaded.as_ref().filter(|it| it.levels.len() > 1) else {
            continue;
        };
        let instances = group.instances.start as usize..group.instances.end as usize;
        levels.resize(instances.start, 0);
        let bounds = objects.bounds[instances].iter();
        levels.extend(bounds.map(|bounds| sharpness.level(mesh, *bounds)));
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
/// * `changed` - Those that changed.
fn write_instances(
    ctx: &ExtractContext,
    old: Option<Buffer>,
    instances: &[InstanceData],
    changed: Range<usize>,
) -> Buffer {
    let needed = size_of_val(instances) as u64;
    let fitting = old.filter(|buffer| buffer.size() >= needed);
    let changed = match fitting {
        Some(_) => changed,
        None => 0..instances.len(),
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
    let start = changed.start * size_of::<InstanceData>();
    let bytes = cast_slice(&instances[changed]);
    ctx.queue.write_buffer(&buffer, start as u64, bytes);
    buffer
}
