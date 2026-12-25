//! Turns a pipeline into a list of steps. Nothing here talks to the GPU.
//!
//! The pipeline is checked as written, then unrolled into passes: nodes that are
//! off disappear, repeated ones are copied. Passes that contribute nothing are
//! removed, the others are ordered, and textures that are never alive at the same
//! time share their memory.

mod check;
mod description;
mod order;
mod passes;
mod plan;
mod resources;

pub use plan::{Access, Plan, Resource, ResourceDesc, Slot, Step, StepId, TextureSlot};

use crate::error::{GraphError, Problem};
use render_api::wgpu::{Adapter, Device, Features, Limits, TextureFormat, TextureUsages};
use render_api::{Format, Link, NodeDesc, Output, Pipeline, TextureDesc, Value};
use std::collections::BTreeMap;

pub const MAX_REPEAT: u32 = 64;

/// What the GPU can do.
#[derive(Clone, Debug, Default)]
pub struct Capabilities {
    pub features: Features,
    pub limits: Limits,
    /// Tells what each texture format really supports. Without it, only what every
    /// card supports is used.
    pub adapter: Option<Adapter>,
}

impl Capabilities {
    /// Reads what a GPU can do.
    ///
    /// # Arguments
    ///
    /// * `adapter` - GPU that was chosen.
    /// * `device` - Connection to it, which may allow less than the GPU does.
    pub fn new(adapter: &Adapter, device: &Device) -> Self {
        let features = device.features();
        let follows_adapter = features.contains(Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES)
            || !adapter.get_downlevel_capabilities().is_webgpu_compliant();
        Self {
            features,
            limits: device.limits(),
            adapter: follows_adapter.then(|| adapter.clone()),
        }
    }

    /// Whether a texture of this format can be used in this way.
    ///
    /// # Arguments
    ///
    /// * `format` - Format of the texture.
    /// * `usage` - What the texture is used for.
    pub fn supports(&self, format: TextureFormat, usage: TextureUsages) -> bool {
        let supported = match &self.adapter {
            Some(adapter) => adapter.get_texture_format_features(format),
            None => format.guaranteed_format_features(self.features),
        };
        self.features.contains(format.required_features())
            && supported.allowed_usages.contains(usage)
    }

    /// What a node needs that the GPU does not have.
    ///
    /// # Arguments
    ///
    /// * `node` - What the node says about itself.
    pub fn missing(&self, node: &NodeDesc) -> Option<Problem> {
        let features = node.features - self.features;
        if !features.is_empty() {
            return Some(Problem::Unsupported(features.to_string()));
        }
        let mut missing = self.missing_format(node);
        if let Some(limits) = &node.limits {
            limits.check_limits_with_fail_fn(&self.limits, false, |name, needed, allowed| {
                let message = format!("{name} of {needed}, its limit is {allowed}");
                missing.get_or_insert(Problem::Unsupported(message));
            });
        }
        missing
    }

    /// The first output whose format does not work on the GPU.
    ///
    /// # Arguments
    ///
    /// * `node` - What the node says about itself.
    fn missing_format(&self, node: &NodeDesc) -> Option<Problem> {
        node.outputs.iter().find_map(|port| match &port.content {
            Output::Texture(TextureDesc {
                format: Format::Exact(format),
                write,
                ..
            }) if !self.supports(*format, write.usage()) => Some(Problem::UnsupportedFormat {
                output: port.name.clone(),
                format: *format,
            }),
            _ => None,
        })
    }
}

/// Orders the passes of a pipeline, and gives a texture or a buffer to each output.
///
/// # Arguments
///
/// * `pipeline` - Pipeline to run.
/// * `nodes` - Description of each node.
/// * `parameters` - Current value of each parameter.
/// * `capabilities` - What the GPU can do.
/// * `size` - Size of the image, in pixels.
///
/// # Errors
///
/// The errors of the first step that fails. Most steps report all of theirs, but only
/// the first conflict between passes is given.
pub fn compile(
    pipeline: &Pipeline,
    nodes: &BTreeMap<String, NodeDesc>,
    parameters: &BTreeMap<String, Value>,
    capabilities: &Capabilities,
    size: [u32; 2],
) -> Result<Plan, Vec<GraphError>> {
    description::check(nodes)?;
    check::check(pipeline, nodes, parameters)?;
    let passes = passes::unroll(pipeline, nodes, parameters)?;
    let order = order::order(&passes)?;
    resources::allocate(&passes, &order, capabilities, size)
}

/// Name of an output, for error messages.
///
/// # Arguments
///
/// * `node` - Node that has the output.
/// * `output` - Name of the output.
/// * `previous` - Whether the link reads the previous frame.
fn link(node: &str, output: &str, previous: bool) -> Link {
    Link {
        previous,
        ..Link::new(node, output)
    }
}

/// Whether a texture of this format holds colors, not a depth.
///
/// # Arguments
///
/// * `format` - Format of the texture.
fn is_color(format: TextureFormat) -> bool {
    !format.is_depth_stencil_format()
}
