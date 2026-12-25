//! The nodes of a loaded pipeline, created by plugins. Any call into them can
//! panic, which must not take the engine down.

use crate::error::{GraphError, Problem};
use crate::graph::Capabilities;
use engine_api::ecs::{catch_panic, drop_safely};
use engine_api::{Extension, Extensions};
use render_api::{
    CreateContext, NodeDesc, NodeKind, Pipeline, PipelineNode, PortFormat, RenderNode, RenderNodes,
    ShaderSource,
};
use std::collections::BTreeMap;
use std::ops::{Deref, DerefMut};

/// What is behind the ports of a pass.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Formats {
    pub inputs: Vec<(String, PortFormat)>,
    pub outputs: Vec<(String, PortFormat)>,
}

pub struct LoadedNode {
    pub desc: NodeDesc,
    /// One for each iteration, because each prepares itself for its own formats.
    pub passes: Vec<LoadedPass>,
}

pub struct LoadedPass {
    pub node: SafeNode,
    /// Its ports when it was prepared. `None` before the first time.
    pub prepared: Option<Formats>,
}

/// Drops a node of a plugin without letting it panic.
pub struct SafeNode(Option<Box<dyn RenderNode>>);

impl Drop for SafeNode {
    fn drop(&mut self) {
        drop_safely(self.0.take());
    }
}

impl Deref for SafeNode {
    type Target = dyn RenderNode;

    fn deref(&self) -> &Self::Target {
        self.0.as_deref().expect("only empty while it is dropped")
    }
}

impl DerefMut for SafeNode {
    fn deref_mut(&mut self) -> &mut Self::Target {
        let node = self.0.as_deref_mut();
        node.expect("only empty while it is dropped")
    }
}

/// Creates the nodes of a pipeline. The description of each is available even if it
/// is off for now.
///
/// # Arguments
///
/// * `pipeline` - Pipeline to load.
/// * `extensions` - What the plugins provide.
/// * `shaders` - Where the nodes read their shaders.
/// * `capabilities` - What the GPU can do.
///
/// # Errors
///
/// One error for each node that could not be created.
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
///
/// Every variant is looked up, or a missing fallback would only be noticed on the
/// machines that need it. The number of passes is only kept within its limits: it is
/// checked later, with the rest of the pipeline.
///
/// # Arguments
///
/// * `node` - Node to create, as the pipeline writes it.
/// * `extensions` - What the plugins provide.
/// * `shaders` - Where the nodes read their shaders.
/// * `capabilities` - What the GPU can do.
fn create_node(
    node: &PipelineNode,
    extensions: &Extensions,
    shaders: &dyn ShaderSource,
    capabilities: &Capabilities,
) -> Result<LoadedNode, Problem> {
    let times = node.repeat.as_ref().map_or(1, |repeat| repeat.times);
    let times = times.clamp(1, crate::graph::MAX_REPEAT);
    let fallbacks = node.fallbacks.iter();
    let variants = std::iter::once((&node.kind, &node.settings))
        .chain(fallbacks.map(|variant| (&variant.kind, &variant.settings)));
    let variants = variants.map(|(kind, settings)| Ok((find_kind(kind, extensions)?, settings)));
    let variants = variants.collect::<Result<Vec<_>, _>>()?;
    let mut unsupported = None;
    for (kind, settings) in variants {
        let context = CreateContext { settings, shaders };
        let first = create_pass(&kind, &context)?;
        let desc = call(|| first.node.describe())?;
        if let Some(problem) = capabilities.missing(&desc) {
            unsupported.get_or_insert(problem);
            continue;
        }
        let others = (1..times).map(|_| create_pass(&kind, &context));
        let passes = std::iter::once(Ok(first)).chain(others);
        return Ok(LoadedNode {
            desc,
            passes: passes.collect::<Result<_, _>>()?,
        });
    }
    Err(unsupported.expect("a node has at least one variant"))
}

/// A kind of node, with the name that pipelines give it.
type NamedKind<'a> = (&'a str, Extension<'a, dyn NodeKind>);

/// Finds the plugin that provides a kind of node.
///
/// # Arguments
///
/// * `kind` - Name of the kind of node.
/// * `extensions` - What the plugins provide.
fn find_kind<'a>(kind: &'a str, extensions: &'a Extensions) -> Result<NamedKind<'a>, Problem> {
    let providers = extensions.get::<RenderNodes>();
    let mut matching: Vec<_> = providers
        .filter(|provider| provider.call(|item| item.id() == kind) == Some(true))
        .collect();
    match (matching.pop(), matching.is_empty()) {
        (None, _) => Err(Problem::UnknownKind(kind.to_owned())),
        (Some(provider), true) => Ok((kind, provider)),
        (Some(last), false) => {
            let plugins = matching.iter().chain([&last]);
            Err(Problem::AmbiguousKind {
                kind: kind.to_owned(),
                plugins: plugins.map(|it| it.plugin().to_owned()).collect(),
            })
        }
    }
}

/// Creates the node of one pass.
///
/// # Arguments
///
/// * `kind` - Name of the kind of node.
/// * `provider` - Plugin that provides it.
/// * `context` - What the node is created from.
fn create_pass(
    (kind, provider): &NamedKind,
    context: &CreateContext,
) -> Result<LoadedPass, Problem> {
    let failure = |message| Problem::Creation {
        kind: (*kind).to_owned(),
        message,
    };
    match provider.call(|item| item.create(context)) {
        Some(Ok(node)) => Ok(LoadedPass {
            node: SafeNode(Some(node)),
            prepared: None,
        }),
        Some(Err(error)) => Err(failure(error.to_string())),
        None => Err(failure("its plugin panicked".to_owned())),
    }
}

/// Runs code of a plugin.
///
/// # Arguments
///
/// * `run` - Code to run.
///
/// # Errors
///
/// If the code panics.
pub fn call<R>(run: impl FnOnce() -> R) -> Result<R, Problem> {
    catch_panic(run).map_err(|message| Problem::Failed(format!("panicked: {message}")))
}
