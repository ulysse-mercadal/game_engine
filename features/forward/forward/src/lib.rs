//! Draws the scene in one pass, with all its lights.

mod node;
mod pipelines;

use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use node::ForwardNode;
use render_api::{CreateContext, NodeKind, RenderError, RenderNode, RenderNodes};
use serde::Deserialize;

#[derive(Default)]
struct ForwardPlugin;

export_plugin!(ForwardPlugin);

impl LogicPlugin for ForwardPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("forward", env!("CARGO_PKG_VERSION"))
            .depends_on("scene")
            .depends_on("light")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.provide::<RenderNodes>(Box::new(Forward));
    }
}

struct Forward;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoSettings {}

impl NodeKind for Forward {
    fn id(&self) -> &str {
        "forward.lit"
    }

    fn create(&self, context: &CreateContext) -> Result<Box<dyn RenderNode>, RenderError> {
        let NoSettings {} = context.settings()?;
        Ok(Box::new(ForwardNode::default()))
    }
}
