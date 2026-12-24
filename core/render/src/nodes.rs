//! The nodes of a loaded pipeline, created by plugins. Any call into them can
//! panic, which must not take the engine down.

use crate::error::{GraphError, Problem};
use crate::graph::Capabilities;
use engine_api::Extensions;
use engine_api::ecs::{catch_panic, drop_safely};
use render_api::wgpu::TextureFormat;
use render_api::{
    CreateContext, NodeDesc, Pipeline, PipelineNode, RenderNode, RenderNodes, ShaderSource,
};
use std::collections::BTreeMap;

pub struct LoadedNode {
    pub desc: NodeDesc,
    /// One for each iteration, because each prepares itself for its own formats.
    pub passes: Vec<LoadedPass>,
}

pub struct LoadedPass {
    pub node: Box<dyn RenderNode>,
    /// Formats of its ports when it was prepared. `None` before the first time.
    pub prepared: Option<Vec<(String, TextureFormat)>>,
}

impl Drop for LoadedNode {
    fn drop(&mut self) {
        self.passes.drain(..).for_each(drop_safely);
    }
}

/// Creates the nodes of a pipeline. The description of each is available even if it
/// is off for now.
pub fn create_nodes(
    pipeline: &Pipeline,
    extensions: &Extensions,
    shaders: &dyn ShaderSource,
    capabilities: &Capabilities,
) -> Result<BTreeMap<String, LoadedNode>, Vec<GraphError>> {
    let mut nodes = BTreeMap::new();
    let mut errors = Vec::new();
    for (name, node) in &pipeline.nodes {
        match create_node(node, extensions, shaders, capabilities) {
            Ok(node) => {
                nodes.insert(name.clone(), node);
            }
            Err(problem) => errors.push(GraphError::on(name, problem)),
        }
    }
    if errors.is_empty() {
        Ok(nodes)
    } else {
        Err(errors)
    }
}

/// Uses the first variant that the GPU supports. If there is none, tells why the
/// preferred one does not work.
fn create_node(
    node: &PipelineNode,
    extensions: &Extensions,
    shaders: &dyn ShaderSource,
    capabilities: &Capabilities,
) -> Result<LoadedNode, Problem> {
    // The number of passes is checked later, along with the rest of the pipeline.
    let times = node.repeat.as_ref().map_or(1, |repeat| repeat.times);
    let times = times.clamp(1, crate::graph::MAX_REPEAT);
    let fallbacks = node.fallbacks.iter();
    let variants = std::iter::once((&node.kind, &node.settings))
        .chain(fallbacks.map(|variant| (&variant.kind, &variant.settings)));
    let mut unsupported = None;
    for (kind, settings) in variants {
        let context = CreateContext { settings, shaders };
        let first = create_pass(kind, &context, extensions)?;
        let desc = call(|| first.node.describe())?;
        if let Some(problem) = capabilities.missing(&desc) {
            unsupported.get_or_insert(problem);
            continue;
        }
        let others = (1..times).map(|_| create_pass(kind, &context, extensions));
        let passes = std::iter::once(Ok(first)).chain(others);
        return Ok(LoadedNode {
            desc,
            passes: passes.collect::<Result<_, _>>()?,
        });
    }
    Err(unsupported.expect("a node has at least one variant"))
}

fn create_pass(
    kind: &str,
    context: &CreateContext,
    extensions: &Extensions,
) -> Result<LoadedPass, Problem> {
    let providers = extensions.get::<RenderNodes>();
    let mut matching: Vec<_> = providers
        .filter(|provider| provider.call(|item| item.id() == kind) == Some(true))
        .collect();
    let provider = match (matching.pop(), matching.is_empty()) {
        (None, _) => return Err(Problem::UnknownKind(kind.to_owned())),
        (Some(provider), true) => provider,
        (Some(last), false) => {
            let plugins = matching.iter().chain([&last]);
            return Err(Problem::AmbiguousKind {
                kind: kind.to_owned(),
                plugins: plugins.map(|it| it.plugin().to_owned()).collect(),
            });
        }
    };
    let failure = |message| Problem::Creation {
        kind: kind.to_owned(),
        message,
    };
    match provider.call(|item| item.create(context)) {
        Some(Ok(node)) => Ok(LoadedPass {
            node,
            prepared: None,
        }),
        Some(Err(error)) => Err(failure(error.to_string())),
        None => Err(failure("its plugin panicked".to_owned())),
    }
}

/// Runs code of a plugin.
pub fn call<R>(run: impl FnOnce() -> R) -> Result<R, Problem> {
    catch_panic(run).map_err(|message| Problem::Failed(format!("panicked: {message}")))
}
