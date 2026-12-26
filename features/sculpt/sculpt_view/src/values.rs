use crate::groups::Colors;
use engine_api::Assets;
use engine_api::ecs::{Definition, Entity, Resource};
use render_api::wgpu::{Buffer, BufferDescriptor, BufferUsages, Device, Queue};
use render_api::{ExtractContext, Extractor, RenderError};
use scene_types::Mesh;
use sculpt_types::{DrawnValues, ShownGroups, ShownMask};
use std::collections::HashMap;

/// The mask to show, on the graphics card. `None` if there is none.
#[derive(Resource, Default)]
#[resource(id = "sculpt_view.mask")]
pub struct MaskValues(Option<Values<Buffer>>);

/// The colors of the groups of faces to show, on the graphics card. `None` if there are none.
#[derive(Resource, Default)]
#[resource(id = "sculpt_view.groups")]
pub struct GroupValues(Option<Values<Colors>>);

impl AsRef<Option<Values<Buffer>>> for MaskValues {
    fn as_ref(&self) -> &Option<Values<Buffer>> {
        &self.0
    }
}

impl AsRef<Option<Values<Colors>>> for GroupValues {
    fn as_ref(&self) -> &Option<Values<Colors>> {
        &self.0
    }
}

/// Where the graphics card keeps the values of a mesh.
pub trait OnCard: Sized + Send + Sync + 'static {
    type Value: Copy;

    /// Makes room. `None` if there is nothing to keep, or too much for the card.
    ///
    /// # Arguments
    ///
    /// * `device` - The card.
    /// * `count` - How many values there are.
    fn create(device: &Device, count: usize) -> Option<Self>;

    /// How many values there are.
    fn count(&self) -> usize;

    /// Changes values that follow each other.
    ///
    /// # Arguments
    ///
    /// * `queue` - Where to send them.
    /// * `start` - The first one, at the start of a [page](DrawnValues::PAGE).
    /// * `values` - The values, a page at most.
    fn write(&self, queue: &Queue, start: usize, values: &[Self::Value]);
}

/// The values of the meshes of an object, on the graphics card.
pub struct Values<P> {
    pub object: Entity,
    /// By revision of the mesh that is drawn.
    sent: HashMap<u64, Sent<P>>,
}

struct Sent<P> {
    place: P,
    /// See [`DrawnValues::edits`].
    edits: u64,
}

impl<P: OnCard> Values<P> {
    /// Those of a mesh, if it is one of the object.
    ///
    /// # Arguments
    ///
    /// * `revision` - The one of the mesh.
    pub fn of(&self, revision: u64) -> Option<&P> {
        self.sent.get(&revision).map(|sent| &sent.place)
    }

    /// The values for this frame. Those that did not change are not sent again.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Has the card and the scene.
    /// * `object` - What has the meshes.
    /// * `meshes` - The values of each of them.
    /// * `old` - What was sent before.
    fn update(
        ctx: &ExtractContext,
        object: Entity,
        meshes: &[DrawnValues<P::Value>],
        old: Option<Self>,
    ) -> Option<Self> {
        let assets = ctx.world.resource::<Assets>()?;
        let old = old.filter(|old| old.object == object);
        let mut old = old.map(|old| old.sent).unwrap_or_default();
        let sent = meshes.iter().filter_map(|values| {
            let revision = assets.origin::<Mesh>(&values.name)?;
            Some((revision, send(ctx, values, old.remove(&revision))?))
        });
        Some(Self {
            object,
            sent: sent.collect(),
        })
    }
}

/// Sends the mask that the view shows.
pub struct ExtractMask;

impl Extractor for ExtractMask {
    fn provides(&self) -> Definition {
        Definition::resource::<MaskValues>()
    }

    fn extract(&self, ctx: &mut ExtractContext) -> Result<(), RenderError> {
        let old = ctx.inputs.remove::<MaskValues>().and_then(|old| old.0);
        let shown = ctx.settings.get::<ShownMask>();
        let values = shown.and_then(|it| Values::update(ctx, it.object, &it.meshes, old));
        ctx.inputs.insert(MaskValues(values));
        Ok(())
    }
}

/// Sends the colors of the groups that the view shows.
pub struct ExtractGroups;

impl Extractor for ExtractGroups {
    fn provides(&self) -> Definition {
        Definition::resource::<GroupValues>()
    }

    fn extract(&self, ctx: &mut ExtractContext) -> Result<(), RenderError> {
        let old = ctx.inputs.remove::<GroupValues>().and_then(|old| old.0);
        let shown = ctx.settings.get::<ShownGroups>();
        let values = shown.and_then(|it| Values::update(ctx, it.object, &it.meshes, old));
        ctx.inputs.insert(GroupValues(values));
        Ok(())
    }
}

impl OnCard for Buffer {
    type Value = f32;

    fn create(device: &Device, count: usize) -> Option<Self> {
        let size = count as u64 * size_of::<f32>() as u64;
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

    fn count(&self) -> usize {
        self.size() as usize / size_of::<f32>()
    }

    fn write(&self, queue: &Queue, start: usize, values: &[f32]) {
        let start = start as u64 * size_of::<f32>() as u64;
        queue.write_buffer(self, start, bytemuck::cast_slice(values));
    }
}

/// Sends what changed in the values of a mesh. `None` if the card cannot have them.
///
/// # Arguments
///
/// * `ctx` - Has the card.
/// * `values` - The values.
/// * `old` - What was sent before for this mesh.
fn send<P: OnCard>(
    ctx: &ExtractContext,
    values: &DrawnValues<P::Value>,
    old: Option<Sent<P>>,
) -> Option<Sent<P>> {
    let is_known =
        |old: &Sent<P>| old.place.count() == values.count() && old.edits <= values.edits();
    let old = match old.filter(is_known) {
        Some(old) => old,
        None => Sent {
            place: P::create(ctx.device, values.count())?,
            edits: 0,
        },
    };
    for (start, changed) in values.changed_since(old.edits) {
        old.place.write(ctx.queue, start, changed);
    }
    Some(Sent {
        edits: values.edits(),
        ..old
    })
}
