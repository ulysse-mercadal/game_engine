//! Gives a size, a format and a place in memory to everything the passes write.

use super::passes::{Pass, Passes, Source};
use super::plan::{Access, Plan, Resource, ResourceDesc, Slot, Step, TextureSlot};
use super::{Capabilities, is_color};
use crate::error::{GraphError, Problem};
use render_api::wgpu::{COPY_BUFFER_ALIGNMENT, TextureUsages};
use render_api::{Format, InputKind, Output, OutputPort, Size, TextureDesc, TextureKind};
use std::collections::HashMap;

/// Every texture can be shown by the editor, or read back by a test.
const ALWAYS: TextureUsages = TextureUsages::TEXTURE_BINDING.union(TextureUsages::COPY_SRC);

/// Gives a texture or a buffer to each output, and checks that the GPU can create them.
///
/// # Arguments
///
/// * `passes` - Every pass of the pipeline.
/// * `order` - Index of the passes to run, in order.
/// * `capabilities` - What the GPU can do.
/// * `size` - Size of the image, in pixels.
///
/// # Errors
///
/// Every problem found. What depends on the resources is only checked when all of them
/// exist, or it would report again, in a confusing way, what is missing.
pub fn allocate(
    passes: &Passes,
    order: &[usize],
    capabilities: &Capabilities,
    size: [u32; 2],
) -> Result<Plan, Vec<GraphError>> {
    let mut resources = Resources {
        passes,
        capabilities,
        viewport: size,
        all: Vec::new(),
        of_output: HashMap::new(),
        errors: Vec::new(),
    };
    for pass in order {
        resources.create_outputs(*pass);
    }
    if resources.errors.is_empty() {
        resources.check(order);
    }
    let Resources {
        mut all,
        of_output,
        errors,
        ..
    } = resources;
    if !errors.is_empty() {
        return Err(errors);
    }
    let access = |source: Source| Access {
        resource: of_output[&(source.pass, source.output)],
        previous: source.previous,
    };
    let steps: Vec<_> = order
        .iter()
        .map(|&index| step(passes, index, access))
        .collect();
    let output = access(passes.output);
    let (textures, buffers) = share_memory(&mut all, &steps, output);
    Ok(Plan {
        steps,
        resources: all,
        textures,
        buffers,
        output,
    })
}

/// Describes a pass of the plan.
///
/// # Arguments
///
/// * `passes` - Every pass of the pipeline.
/// * `index` - Index of the pass.
/// * `access` - Finds the resource of an output.
fn step(passes: &Passes, index: usize, access: impl Fn(Source) -> Access) -> Step {
    let Pass {
        id, desc, inputs, ..
    } = &passes.all[index];
    let linked = desc.inputs.iter().zip(inputs);
    let own = |output| Source {
        pass: index,
        output,
        previous: false,
    };
    let outputs = desc.outputs.iter().enumerate();
    Step {
        id: id.clone(),
        inputs: linked
            .filter_map(|(port, source)| Some((port.name.clone(), access((*source)?))))
            .collect(),
        outputs: outputs
            .map(|(output, port)| (port.name.clone(), access(own(output))))
            .collect(),
    }
}

struct Resources<'a> {
    passes: &'a Passes<'a>,
    capabilities: &'a Capabilities,
    viewport: [u32; 2],
    all: Vec<Resource>,
    /// Keys are a pass and one of its outputs.
    of_output: HashMap<(usize, usize), usize>,
    errors: Vec<GraphError>,
}

impl Resources<'_> {
    /// Creates the resources of a pass. Nothing is reported for an output that follows
    /// a missing one, because that one already has an error.
    ///
    /// # Arguments
    ///
    /// * `index` - Index of the pass.
    fn create_outputs(&mut self, index: usize) {
        let pass = &self.passes.all[index];
        for (output, port) in pass.desc.outputs.iter().enumerate() {
            match self.create_output(pass, port) {
                Ok(resource) => {
                    self.of_output.insert((index, output), resource);
                }
                Err(Some(problem)) => self.errors.push(GraphError::on(&pass.id.node, problem)),
                Err(None) => {}
            }
        }
    }

    /// Creates the resource of an output, or finds the one that it updates.
    ///
    /// # Arguments
    ///
    /// * `pass` - Pass that writes the output.
    /// * `port` - Output to create.
    fn create_output(&mut self, pass: &Pass, port: &OutputPort) -> Result<usize, Option<Problem>> {
        let desc = match &port.content {
            Output::Updated { input, write } => {
                let resource = self.followed(pass, port, input)?;
                if let ResourceDesc::Texture(texture) = &mut self.all[resource].desc {
                    texture.usage |= write.usage();
                }
                return Ok(resource);
            }
            Output::Texture(desc) => ResourceDesc::Texture(self.texture(pass, port, desc)?),
            Output::Buffer(desc) => ResourceDesc::Buffer(desc.size),
        };
        self.all.push(Resource {
            created_by: (pass.id.clone(), port.name.clone()),
            desc,
            slot: Slot::Shared(0),
        });
        Ok(self.all.len() - 1)
    }

    /// Finds the format and the size of a texture.
    ///
    /// # Arguments
    ///
    /// * `pass` - Pass that writes the output.
    /// * `port` - Output of the pass.
    /// * `desc` - What the node says about the texture.
    fn texture(
        &self,
        pass: &Pass,
        port: &OutputPort,
        desc: &TextureDesc,
    ) -> Result<TextureSlot, Option<Problem>> {
        let format = match &desc.format {
            Format::Exact(format) => *format,
            Format::Input(input) => self.followed_texture(pass, port, input)?.format,
        };
        let size = match &desc.size {
            Size::Exact { width, height } => [*width, *height],
            Size::Viewport { scale } => scaled(self.viewport, *scale),
            Size::Input { input, scale } => {
                scaled(self.followed_texture(pass, port, input)?.size, *scale)
            }
        };
        Ok(TextureSlot {
            format,
            size,
            usage: ALWAYS | desc.write.usage(),
        })
    }

    /// The resource linked to an input that an output depends on. The error is empty
    /// if that resource could not be created.
    ///
    /// # Arguments
    ///
    /// * `pass` - Pass that writes the output.
    /// * `port` - Output of the pass.
    /// * `input` - Name of the input that the output follows.
    fn followed(
        &self,
        pass: &Pass,
        port: &OutputPort,
        input: &str,
    ) -> Result<usize, Option<Problem>> {
        let index = pass.desc.inputs.iter().position(|port| port.name == input);
        let source = index.and_then(|index| pass.inputs[index]);
        let current = source.filter(|source| !source.previous);
        let current = current.ok_or_else(|| nothing_to_follow(port, input))?;
        let resource = self.of_output.get(&(current.pass, current.output));
        resource.copied().ok_or(None)
    }

    /// The same as `followed`, for an input that must be a texture.
    ///
    /// # Arguments
    ///
    /// * `pass` - Pass that writes the output.
    /// * `port` - Output of the pass.
    /// * `input` - Name of the input that the output follows.
    fn followed_texture(
        &self,
        pass: &Pass,
        port: &OutputPort,
        input: &str,
    ) -> Result<TextureSlot, Option<Problem>> {
        match self.all[self.followed(pass, port, input)?].desc {
            ResourceDesc::Texture(texture) => Ok(texture),
            ResourceDesc::Buffer(_) => Err(Some(nothing_to_follow(port, input))),
        }
    }

    /// Checks what depends on the final format and usage of the resources.
    ///
    /// # Arguments
    ///
    /// * `order` - Index of the passes to run, in order.
    fn check(&mut self, order: &[usize]) {
        for resource in &self.all {
            let (step, output) = &resource.created_by;
            if let Err(problem) = check_supported(output, resource.desc, self.capabilities) {
                self.errors.push(GraphError::on(&step.node, problem));
            }
        }
        for pass in order.iter().map(|index| &self.passes.all[*index]) {
            for (port, source) in pass.desc.inputs.iter().zip(&pass.inputs) {
                let Some(source) = source else { continue };
                if !is_readable(port.kind, self.desc(*source)) {
                    let problem = Problem::WrongType {
                        input: port.name.clone(),
                        output: self.passes.link(*source).to_string(),
                    };
                    self.errors.push(GraphError::on(&pass.id.node, problem));
                }
            }
        }
        let shown = match self.desc(self.passes.output) {
            ResourceDesc::Texture(texture) => {
                is_color(texture.format) && TextureKind::of(texture.format) == TextureKind::Float
            }
            ResourceDesc::Buffer(_) => false,
        };
        if !shown {
            self.errors
                .push(GraphError::global(Problem::WrongFinalOutput));
        }
    }

    /// What the resource of an output is.
    ///
    /// # Arguments
    ///
    /// * `source` - Output of a pass.
    fn desc(&self, source: Source) -> ResourceDesc {
        self.all[self.of_output[&(source.pass, source.output)]].desc
    }
}

/// Reports an output that depends on an input that is not linked to a suitable
/// resource of this frame.
///
/// # Arguments
///
/// * `port` - Output of the pass.
/// * `input` - Name of the input that the output follows.
fn nothing_to_follow(port: &OutputPort, input: &str) -> Problem {
    Problem::NothingToFollow {
        output: port.name.clone(),
        input: input.to_owned(),
    }
}

/// Whether an input accepts a resource.
///
/// # Arguments
///
/// * `input` - What the input reads.
/// * `resource` - What it is linked to.
fn is_readable(input: InputKind, resource: ResourceDesc) -> bool {
    match (input, resource) {
        (InputKind::Buffer, ResourceDesc::Buffer(_)) => true,
        (InputKind::Texture(kind), ResourceDesc::Texture(texture)) => {
            kind.accepts(TextureKind::of(texture.format))
        }
        _ => false,
    }
}

/// Checks that the GPU can create a resource.
///
/// # Arguments
///
/// * `output` - Name of the output.
/// * `desc` - What the resource is.
/// * `capabilities` - What the GPU can do.
fn check_supported(
    output: &str,
    desc: ResourceDesc,
    capabilities: &Capabilities,
) -> Result<(), Problem> {
    let output = output.to_owned();
    match desc {
        ResourceDesc::Buffer(size) => {
            let is_aligned = size > 0 && size.is_multiple_of(COPY_BUFFER_ALIGNMENT);
            if !is_aligned || size > capabilities.limits.max_buffer_size {
                return Err(Problem::WrongBufferSize { output, size });
            }
        }
        ResourceDesc::Texture(texture) => {
            let [width, height] = texture.size;
            let max = capabilities.limits.max_texture_dimension_2d;
            if width.max(height) > max {
                return Err(Problem::TextureTooLarge {
                    output,
                    width,
                    height,
                    max,
                });
            }
            if !capabilities.supports(texture.format, texture.usage) {
                let format = texture.format;
                return Err(Problem::UnsupportedFormat { output, format });
            }
        }
    }
    Ok(())
}

/// Multiplies a size. A texture always has at least one pixel.
///
/// # Arguments
///
/// * `size` - Width and height, in pixels.
/// * `scale` - What to multiply them by.
fn scaled(size: [u32; 2], scale: f32) -> [u32; 2] {
    size.map(|side| ((side as f32 * scale).round() as u32).max(1))
}

/// Gives a slot to each resource. Two resources share one when the first is not
/// used anymore once the second is written.
///
/// What a step uses for the last time is only released after its outputs have their
/// slots, so that a pass never writes over what it reads.
///
/// # Arguments
///
/// * `resources` - Resources of the plan.
/// * `steps` - Passes to run, in order.
/// * `output` - The final image.
fn share_memory(
    resources: &mut [Resource],
    steps: &[Step],
    output: Access,
) -> (Vec<TextureSlot>, Vec<u64>) {
    let last_use = last_use(resources.len(), steps, output.resource);
    keep_history(resources, steps, output);
    let mut memory = SharedMemory::default();
    let mut placed = vec![false; resources.len()];
    for (index, step) in steps.iter().enumerate() {
        for (_, access) in &step.outputs {
            let created = !std::mem::replace(&mut placed[access.resource], true);
            let resource = &mut resources[access.resource];
            if created && resource.slot != Slot::History {
                resource.slot = Slot::Shared(memory.take(resource.desc));
            }
        }
        for (resource, last) in resources.iter().zip(&last_use) {
            if let (Slot::Shared(slot), true) = (resource.slot, *last == Some(index)) {
                memory.release(resource.desc, slot);
            }
        }
    }
    (memory.textures.all, memory.buffers.all)
}

/// Sets apart the resources that are read one frame later: they cannot share their
/// memory.
///
/// # Arguments
///
/// * `resources` - Resources of the plan.
/// * `steps` - Passes to run, in order.
/// * `output` - The final image.
fn keep_history(resources: &mut [Resource], steps: &[Step], output: Access) {
    let inputs = steps.iter().flat_map(|step| &step.inputs);
    let reads = inputs.map(|(_, access)| *access).chain([output]);
    for access in reads.filter(|access| access.previous) {
        resources[access.resource].slot = Slot::History;
    }
}

/// Last step that uses each resource. `None` for the final image, which must
/// survive until it is shown.
///
/// # Arguments
///
/// * `resources` - Number of resources.
/// * `steps` - Passes to run, in order.
/// * `output` - Index of the final image.
fn last_use(resources: usize, steps: &[Step], output: usize) -> Vec<Option<usize>> {
    let mut last = vec![None; resources];
    for (index, step) in steps.iter().enumerate() {
        for (_, access) in step.inputs.iter().chain(&step.outputs) {
            last[access.resource] = Some(index);
        }
    }
    last[output] = None;
    last
}

/// The memory that several resources use in turn.
#[derive(Default)]
struct SharedMemory {
    textures: Slots<TextureSlot>,
    buffers: Slots<u64>,
}

impl SharedMemory {
    /// Finds a slot for a resource. A texture that is used again gets the usages of
    /// all the resources that share it.
    ///
    /// # Arguments
    ///
    /// * `desc` - Resource that needs memory.
    fn take(&mut self, desc: ResourceDesc) -> usize {
        match desc {
            ResourceDesc::Texture(texture) => {
                let wanted = (texture.format, texture.size);
                let slot = self
                    .textures
                    .take(|free| (free.format, free.size) == wanted, texture);
                self.textures.all[slot].usage |= texture.usage;
                slot
            }
            ResourceDesc::Buffer(size) => self.buffers.take(|free| *free == size, size),
        }
    }

    /// Lets the next resources use a slot.
    ///
    /// # Arguments
    ///
    /// * `desc` - Resource that is not used anymore.
    /// * `slot` - Its slot.
    fn release(&mut self, desc: ResourceDesc, slot: usize) {
        match desc {
            ResourceDesc::Texture(_) => self.textures.free.push(slot),
            ResourceDesc::Buffer(_) => self.buffers.free.push(slot),
        }
    }
}

struct Slots<T> {
    all: Vec<T>,
    free: Vec<usize>,
}

impl<T> Default for Slots<T> {
    fn default() -> Self {
        Self {
            all: Vec::new(),
            free: Vec::new(),
        }
    }
}

impl<T> Slots<T> {
    /// Uses a free slot that fits, or adds one.
    ///
    /// # Arguments
    ///
    /// * `fits` - Tells whether a free slot can be used.
    /// * `new` - Slot to add if none does.
    fn take(&mut self, fits: impl Fn(&T) -> bool, new: T) -> usize {
        match self.free.iter().position(|slot| fits(&self.all[*slot])) {
            Some(position) => self.free.swap_remove(position),
            None => {
                self.all.push(new);
                self.all.len() - 1
            }
        }
    }
}
