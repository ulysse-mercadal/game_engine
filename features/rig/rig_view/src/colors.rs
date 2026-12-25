use engine_api::Assets;
use engine_api::ecs::{Definition, Entity, Resource};
use modeling_types::{Modified, ModifiedMeshes};
use render_api::wgpu::util::{BufferInitDescriptor, DeviceExt};
use render_api::wgpu::{Buffer, BufferUsages, Device};
use render_api::{ExtractContext, Extractor, RenderError};
use rig_types::PaintedWeights;
use scene_render_types::SceneMeshes;
use scene_types::Mesh;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// The weights to show, on the GPU. `None` if there are none.
#[derive(Resource, Default)]
#[resource(id = "rig_view.colors")]
pub struct WeightColors(pub Option<Colors>);

pub struct Colors {
    painted: PaintedWeights,
    /// What they were read from.
    modified: Arc<Modified>,
    /// The weight of each vertex, by revision of the drawn mesh. Those of the mesh before stay
    /// until the new one is drawn.
    buffers: HashMap<u64, Buffer>,
}

impl Colors {
    /// The object that has the colors.
    pub fn object(&self) -> Entity {
        self.painted.object
    }

    /// The weights of the vertices of a mesh, if it is one of those of the object.
    ///
    /// # Arguments
    ///
    /// * `revision` - The one of the mesh.
    pub fn of(&self, revision: u64) -> Option<&Buffer> {
        self.buffers.get(&revision)
    }
}

pub struct ExtractColors;

impl Extractor for ExtractColors {
    fn provides(&self) -> Definition {
        Definition::resource::<WeightColors>()
    }

    fn extract(&self, ctx: &mut ExtractContext) -> Result<(), RenderError> {
        let old = ctx.inputs.remove::<WeightColors>();
        let colors = update(ctx, old.and_then(|old| old.0));
        ctx.inputs.insert(WeightColors(colors));
        Ok(())
    }
}

/// The colors for this frame, sent again only if something changed.
///
/// # Arguments
///
/// * `ctx` - What the user wants to see, and the scene.
/// * `old` - Those of the last frame.
fn update(ctx: &ExtractContext, old: Option<Colors>) -> Option<Colors> {
    let painted = ctx.settings.get::<PaintedWeights>()?;
    let modified = ctx.world.resource::<ModifiedMeshes>()?;
    let modified = modified.0.get(&painted.object)?.clone();
    let assets = ctx.world.resource::<Assets>()?;
    let drawn = modified.sources.iter().filter_map(|(name, vertices)| {
        let (_, revision) = assets.get_with_revision::<Mesh>(name)?;
        Some((revision, vertices))
    });
    let drawn: Vec<_> = drawn.collect();
    let is_known = |old: &Colors| {
        let mut drawn = drawn.iter();
        old.painted == *painted
            && Arc::ptr_eq(&old.modified, &modified)
            && drawn.all(|(revision, _)| old.buffers.contains_key(revision))
    };
    let mut buffers = match old {
        Some(old) if is_known(&old) => return Some(old),
        Some(old) if old.painted == *painted => still_drawn(ctx, old.buffers),
        _ => HashMap::new(),
    };
    for (revision, vertices) in drawn {
        let weights = weights(&modified, vertices, &painted.bone);
        if let Some(buffer) = send(ctx.device, &weights) {
            buffers.insert(revision, buffer);
        }
    }
    Some(Colors {
        painted: painted.clone(),
        modified,
        buffers,
    })
}

/// The buffers of meshes that the last frame drew.
///
/// # Arguments
///
/// * `ctx` - What has the last frame.
/// * `buffers` - By revision of the mesh.
fn still_drawn(ctx: &ExtractContext, mut buffers: HashMap<u64, Buffer>) -> HashMap<u64, Buffer> {
    let meshes = ctx.inputs.get::<SceneMeshes>();
    let batches = meshes.into_iter().flat_map(|meshes| &meshes.batches);
    let drawn: HashSet<_> = batches.map(|batch| batch.mesh.revision).collect();
    buffers.retain(|revision, _| drawn.contains(revision));
    buffers
}

/// How much a bone pulls each vertex that is drawn.
///
/// # Arguments
///
/// * `modified` - What has the weights.
/// * `vertices` - For each vertex that is drawn, the one of the mesh that it comes from.
/// * `bone` - The name of the bone.
fn weights(modified: &Modified, vertices: &[u32], bone: &str) -> Vec<f32> {
    let weights = modified.mesh.weights();
    let group = weights.group(bone);
    let value = |vertex: &u32| group.map_or(0.0, |group| weights.value(*vertex, group));
    vertices.iter().map(value).collect()
}

/// Sends weights to the card. `None` if there are none, or too many.
///
/// # Arguments
///
/// * `device` - The card.
/// * `weights` - One for each vertex.
fn send(device: &Device, weights: &[f32]) -> Option<Buffer> {
    let contents: &[u8] = bytemuck::cast_slice(weights);
    let is_sent = !contents.is_empty() && contents.len() as u64 <= device.limits().max_buffer_size;
    is_sent.then(|| {
        device.create_buffer_init(&BufferInitDescriptor {
            label: Some("weights of a bone"),
            contents,
            usage: BufferUsages::VERTEX,
        })
    })
}
