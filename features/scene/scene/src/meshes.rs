use bytemuck::{bytes_of, cast_slice};
use engine_api::Assets;
use engine_api::ecs::Definition;
use glam::Affine3A;
use render_api::wgpu::util::{BufferInitDescriptor, DeviceExt};
use render_api::wgpu::{
    BindGroupDescriptor, BindGroupEntry, Buffer, BufferDescriptor, BufferUsages, Device,
};
use render_api::{ExtractContext, Extractor, RenderError};
use scene_types::render::{
    Batch, GpuMaterial, GpuMesh, InstanceData, MaterialUniform, SceneMeshes, material_layout,
};
use scene_types::{GlobalTransform, Material, Mesh, MeshInstance};
use std::collections::HashMap;
use std::hash::Hash;
use std::sync::Arc;

pub struct ExtractMeshes;

impl Extractor for ExtractMeshes {
    fn provides(&self) -> Definition {
        Definition::resource::<SceneMeshes>()
    }

    fn extract(&self, ctx: &mut ExtractContext) -> Result<(), RenderError> {
        let assets = ctx.world.resource::<Assets>();
        let assets = assets.ok_or_else(|| RenderError::new("the world has no assets"))?;
        let query = ctx.world.query::<(&MeshInstance, &GlobalTransform)>();
        let groups = group(query.iter());

        let old = ctx.inputs.remove::<SceneMeshes>();
        let (buffer, mut old) = match old {
            Some(old) => (Some(old.instances), Uploads(old.meshes, old.materials)),
            None => (None, Uploads::default()),
        };
        let mut used = Uploads::default();
        let mut instances = Vec::new();
        let mut batches = Vec::new();
        for (key, places) in groups {
            let Some((mesh, revision)) = assets.get_with_revision::<Mesh>(key.mesh) else {
                continue;
            };
            let mesh = share(&mut used.0, &mut old.0, revision, || {
                upload_mesh(ctx.device, key.mesh, mesh)
            });
            let material = assets.get_with_revision::<Material>(key.material);
            let (material, revision) =
                material.map_or((Material::default(), 0), |(it, n)| (*it, n));
            let material = share(&mut used.1, &mut old.1, revision, || {
                upload_material(ctx.device, key.material, &material)
            });
            let first = instances.len() as u32;
            instances.extend(places);
            batches.push(Batch {
                mesh,
                material,
                instances: first..instances.len() as u32,
                mirrored: key.mirrored,
            });
        }
        let instances = write_instances(ctx, buffer, &instances);
        ctx.inputs.insert(SceneMeshes {
            instances,
            batches,
            meshes: used.0,
            materials: used.1,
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

/// Sorted, so that a scene is always drawn in the same order.
fn group<'a>(
    objects: impl Iterator<Item = (&'a MeshInstance, &'a GlobalTransform)>,
) -> Vec<(Key<'a>, Vec<InstanceData>)> {
    let mut groups: HashMap<_, Vec<_>> = HashMap::new();
    for (object, place) in objects {
        let key = Key {
            mesh: &object.mesh,
            material: &object.material,
            mirrored: place.affine.matrix3.determinant() < 0.0,
        };
        groups.entry(key).or_default().push(instance(&place.affine));
    }
    let mut groups: Vec<_> = groups.into_iter().collect();
    groups.sort_unstable_by_key(|(key, _)| *key);
    groups
}

fn instance(affine: &Affine3A) -> InstanceData {
    let columns = affine.matrix3.to_cols_array_2d();
    let translation = affine.translation.to_array();
    let row = |i: usize| [columns[0][i], columns[1][i], columns[2][i], translation[i]];
    InstanceData {
        rows: [row(0), row(1), row(2)],
    }
}

/// Meshes and materials on the GPU, by revision of the asset.
#[derive(Default)]
struct Uploads(HashMap<u64, Arc<GpuMesh>>, HashMap<u64, Arc<GpuMaterial>>);

/// Takes a value from this frame, else from the frame before, else creates it.
fn share<K: Eq + Hash + Copy, T>(
    used: &mut HashMap<K, Arc<T>>,
    old: &mut HashMap<K, Arc<T>>,
    key: K,
    create: impl FnOnce() -> T,
) -> Arc<T> {
    let value = used.entry(key);
    let value = value.or_insert_with(|| old.remove(&key).unwrap_or_else(|| Arc::new(create())));
    value.clone()
}

fn upload_mesh(device: &Device, name: &str, mesh: &Mesh) -> GpuMesh {
    let buffer = |contents, usage| {
        device.create_buffer_init(&BufferInitDescriptor {
            label: Some(name),
            contents,
            usage,
        })
    };
    GpuMesh {
        vertices: buffer(cast_slice(mesh.vertices()), BufferUsages::VERTEX),
        indices: buffer(cast_slice(mesh.indices()), BufferUsages::INDEX),
        index_count: mesh.indices().len() as u32,
    }
}

fn upload_material(device: &Device, name: &str, material: &Material) -> GpuMaterial {
    let uniform = MaterialUniform {
        color: material.color.to_array(),
        roughness: material.roughness,
        emission: material.emission.to_array(),
        metallic: material.metallic,
    };
    let buffer = device.create_buffer_init(&BufferInitDescriptor {
        label: Some(name),
        contents: bytes_of(&uniform),
        usage: BufferUsages::UNIFORM,
    });
    GpuMaterial {
        group: device.create_bind_group(&BindGroupDescriptor {
            label: Some(name),
            layout: &material_layout(device),
            entries: &[BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        }),
        double_sided: material.double_sided,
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
