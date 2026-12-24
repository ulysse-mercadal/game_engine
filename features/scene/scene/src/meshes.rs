use crate::uploads::Uploader;
use bytemuck::cast_slice;
use engine_api::Assets;
use engine_api::ecs::{ChildOf, Definition, Entity};
use glam::Affine3A;
use render_api::wgpu::{Buffer, BufferDescriptor, BufferUsages};
use render_api::{ExtractContext, Extractor, RenderError};
use scene_render_types::{Batch, InstanceData, SceneMeshes, Sphere, visible_layers};
use scene_types::{DRAWN_OBJECTS, GlobalTransform, Hidden, Layers, MeshInstance};
use std::collections::HashMap;

pub struct ExtractMeshes;

impl Extractor for ExtractMeshes {
    fn provides(&self) -> Definition {
        Definition::resource::<SceneMeshes>()
    }

    fn extract(&self, ctx: &mut ExtractContext) -> Result<(), RenderError> {
        let assets = ctx.world.resource::<Assets>();
        let assets = assets.ok_or_else(|| RenderError::new("the world has no assets"))?;
        let query = ctx
            .world
            .query::<(Entity, &MeshInstance, &GlobalTransform)>();
        let children = |it| ctx.world.sources::<ChildOf>(it);
        let hidden = Hidden::spread(&ctx.world.query(), children);
        let layers = Layers::new(&ctx.world.query(), children);
        let visible = visible_layers(ctx, &layers);
        let is_drawn = |it| !hidden.contains(&it) && layers.of(it) & visible != 0;
        let groups = group(query.iter().filter(|(it, ..)| is_drawn(*it)), &layers);

        let old = ctx.inputs.remove::<SceneMeshes>();
        let old = old.map(|old| (old.instances, old.uploads));
        let (buffer, uploads) = old.unzip();
        let mut uploader = Uploader::new(ctx.device, ctx.queue, uploads.unwrap_or_default());
        let (mut instances, mut entities) = (Vec::new(), Vec::new());
        let mut bounds = Vec::new();
        let mut batches = Vec::new();
        for (key, objects) in groups {
            let Some(mesh) = uploader.mesh(&assets, key.mesh) else {
                continue;
            };
            let first = instances.len() as u32;
            for object in objects {
                entities.push(object.entity);
                instances.push(object.instance());
                bounds.push(moved(mesh.bounds, object.place));
            }
            batches.push(Batch {
                mesh,
                material: uploader.material(&assets, key.material),
                instances: first..instances.len() as u32,
                mirrored: key.mirrored,
            });
        }
        let instances = write_instances(ctx, buffer, &instances);
        ctx.counts.insert(DRAWN_OBJECTS, entities.len() as u64);
        ctx.inputs.insert(SceneMeshes {
            instances,
            entities,
            bounds,
            batches,
            uploads: uploader.finish(),
        });
        Ok(())
    }
}

/// What can be drawn in one go.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Key<'a> {
    mesh: &'a str,
    material: &'a str,
    mirrored: bool,
}

struct Object<'a> {
    entity: Entity,
    place: &'a Affine3A,
    /// Bit of its layer.
    layer: u32,
}

/// Sorted, so that a scene is always drawn in the same order.
fn group<'a>(
    objects: impl Iterator<Item = (Entity, &'a MeshInstance, &'a GlobalTransform)>,
    layers: &Layers,
) -> Vec<(Key<'a>, Vec<Object<'a>>)> {
    let mut groups: HashMap<_, Vec<_>> = HashMap::new();
    for (entity, object, place) in objects {
        let key = Key {
            mesh: &object.mesh,
            material: &object.material,
            mirrored: place.affine.matrix3.determinant() < 0.0,
        };
        let group = groups.entry(key).or_default();
        group.push(Object {
            entity,
            place: &place.affine,
            layer: layers.of(entity),
        });
    }
    let mut groups: Vec<_> = groups.into_iter().collect();
    groups.sort_unstable_by_key(|(key, _)| *key);
    groups
}

/// Around an object, from what is around its mesh.
fn moved(mesh: Sphere, place: &Affine3A) -> Sphere {
    let axes = [place.x_axis, place.y_axis, place.z_axis];
    let scale = axes.map(|axis| axis.length_squared());
    Sphere {
        center: place.transform_point3(mesh.center),
        // The scale may go along any direction between the axes.
        radius: mesh.radius * scale.iter().sum::<f32>().sqrt(),
    }
}

impl Object<'_> {
    fn instance(&self) -> InstanceData {
        let columns = self.place.matrix3.to_cols_array_2d();
        let translation = self.place.translation.to_array();
        let row = |i: usize| [columns[0][i], columns[1][i], columns[2][i], translation[i]];
        InstanceData {
            rows: [row(0), row(1), row(2)],
            layer: self.layer,
        }
    }
}

/// Sends the places of this frame, in the same buffer as before if it is large
/// enough.
fn write_instances(
    ctx: &ExtractContext,
    buffer: Option<Buffer>,
    instances: &[InstanceData],
) -> Buffer {
    let bytes: &[u8] = cast_slice(instances);
    let size = bytes.len() as u64;
    let fits = buffer.filter(|buffer| buffer.size() >= size);
    let buffer = fits.unwrap_or_else(|| {
        // Room to grow, so that adding objects one by one stays cheap.
        let size = size.max(size_of::<InstanceData>() as u64);
        ctx.device.create_buffer(&BufferDescriptor {
            label: Some("scene instances"),
            size: size.next_power_of_two(),
            usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    });
    ctx.queue.write_buffer(&buffer, 0, bytes);
    buffer
}
