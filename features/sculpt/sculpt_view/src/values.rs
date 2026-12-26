use engine_api::Assets;
use engine_api::ecs::{Definition, Entity, Resource};
use render_api::wgpu::{Buffer, BufferDescriptor, BufferUsages, Device};
use render_api::{ExtractContext, Extractor, RenderError};
use scene_types::Mesh;
use sculpt_types::{DrawnMask, ShownMask};
use std::collections::HashMap;

/// The mask to show, on the GPU. `None` if there is none.
#[derive(Resource, Default)]
#[resource(id = "sculpt_view.values")]
pub struct MaskValues(pub Option<Values>);

pub struct Values {
    /// The one that has the mask.
    pub object: Entity,
    /// By revision of the mesh that is drawn.
    sent: HashMap<u64, Sent>,
}

/// The mask of a mesh.
struct Sent {
    buffer: Buffer,
    /// See [`DrawnMask::edits`].
    edits: u64,
}

impl Values {
    /// The values of the vertices of a mesh, if it is one of those of the object.
    ///
    /// # Arguments
    ///
    /// * `revision` - The one of the mesh.
    pub fn of(&self, revision: u64) -> Option<&Buffer> {
        self.sent.get(&revision).map(|sent| &sent.buffer)
    }
}

pub struct ExtractMask;

impl Extractor for ExtractMask {
    fn provides(&self) -> Definition {
        Definition::resource::<MaskValues>()
    }

    fn extract(&self, ctx: &mut ExtractContext) -> Result<(), RenderError> {
        let old = ctx.inputs.remove::<MaskValues>();
        let values = update(ctx, old.and_then(|old| old.0));
        ctx.inputs.insert(MaskValues(values));
        Ok(())
    }
}

/// The values for this frame. Those that did not change are not sent again.
///
/// # Arguments
///
/// * `ctx` - What the user wants to see, and the scene.
/// * `old` - Those of the last frame.
fn update(ctx: &ExtractContext, old: Option<Values>) -> Option<Values> {
    let shown = ctx.settings.get::<ShownMask>()?;
    let assets = ctx.world.resource::<Assets>()?;
    let old = old.filter(|old| old.object == shown.object);
    let mut old = old.map(|old| old.sent).unwrap_or_default();
    let sent = shown.meshes.iter().filter_map(|mask| {
        let revision = assets.origin::<Mesh>(&mask.name)?;
        Some((revision, send(ctx, mask, old.remove(&revision))?))
    });
    Some(Values {
        object: shown.object,
        sent: sent.collect(),
    })
}

/// Sends the mask of a mesh to the card. `None` if it is empty or too large.
///
/// # Arguments
///
/// * `ctx` - Has the card.
/// * `mask` - The mask.
/// * `old` - What was sent before for this mesh.
fn send(ctx: &ExtractContext, mask: &DrawnMask, old: Option<Sent>) -> Option<Sent> {
    const VALUE: u64 = size_of::<f32>() as u64;
    let size = mask.count() as u64 * VALUE;
    let old = old.filter(|old| old.buffer.size() == size && old.edits <= mask.edits());
    let old = match old {
        Some(old) => old,
        None => Sent {
            buffer: create(ctx.device, size)?,
            edits: 0,
        },
    };
    for (start, values) in mask.changed_since(old.edits) {
        let content = bytemuck::cast_slice(values);
        let start = start as u64 * VALUE;
        ctx.queue.write_buffer(&old.buffer, start, content);
    }
    Some(Sent {
        edits: mask.edits(),
        ..old
    })
}

/// The room for a mask on the card. `None` if it is empty or too large.
///
/// # Arguments
///
/// * `device` - The card.
/// * `size` - In bytes.
fn create(device: &Device, size: u64) -> Option<Buffer> {
    let has_room = size > 0 && size <= device.limits().max_buffer_size;
    has_room.then(|| {
        device.create_buffer(&BufferDescriptor {
            label: Some("mask of a sculpture"),
            size,
            usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    })
}
