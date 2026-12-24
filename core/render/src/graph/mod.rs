//! Turns a pipeline into a list of steps. Nothing here talks to the GPU.
//!
//! The pipeline is checked as written, then unrolled into passes: nodes that are
//! off disappear, repeated ones are copied. Passes that contribute nothing are
//! removed, the others are ordered, and textures that are never alive at the same
//! time share their memory.

mod check;
mod order;
mod passes;
mod plan;
mod resources;

pub use plan::{Access, Plan, Resource, ResourceDesc, Slot, Step, StepId, TextureSlot};

use crate::error::{GraphError, Problem};
use render_api::wgpu::{Features, Limits, TextureFormat};
use render_api::{Link, NodeDesc, Pipeline, Value};
use std::collections::BTreeMap;

pub const MAX_REPEAT: u32 = 64;

/// What the GPU can do.
#[derive(Clone, Debug, Default)]
pub struct Capabilities {
    pub features: Features,
    pub limits: Limits,
}

impl Capabilities {
    /// What a node needs that the GPU does not have.
    pub fn missing(&self, node: &NodeDesc) -> Option<Problem> {
        let features = node.features - self.features;
        if !features.is_empty() {
            return Some(Problem::Unsupported(features.to_string()));
        }
        let mut missing = None;
        if let Some(limits) = &node.limits {
            limits.check_limits_with_fail_fn(&self.limits, false, |name, needed, allowed| {
                let message = format!("{name} of {needed}, its limit is {allowed}");
                missing.get_or_insert(Problem::Unsupported(message));
            });
        }
        missing
    }
}

/// Orders the passes of a pipeline for an image of `size` pixels.
///
/// `nodes` describes each node, and `parameters` holds the current value of each
/// parameter. Returns every error found, not only the first one.
pub fn compile(
    pipeline: &Pipeline,
    nodes: &BTreeMap<String, NodeDesc>,
    parameters: &BTreeMap<String, Value>,
    capabilities: &Capabilities,
    size: [u32; 2],
) -> Result<Plan, Vec<GraphError>> {
    check::check(pipeline, nodes, parameters)?;
    let passes = passes::unroll(pipeline, nodes, parameters)?;
    let order = order::order(&passes).map_err(|error| vec![error])?;
    resources::allocate(&passes, &order, capabilities, size)
}

/// Name of an output, for error messages.
fn link(node: &str, output: &str, previous: bool) -> Link {
    Link {
        previous,
        ..Link::new(node, output)
    }
}

fn is_color(format: TextureFormat) -> bool {
    !format.is_depth_stencil_format()
}
