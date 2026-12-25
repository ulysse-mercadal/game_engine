//! Draws what lights see, for passes to know what they do not reach.

mod maps;

use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use maps::ShadowMaps;
use render_api::{CreateContext, NodeKind, RenderError, RenderNode, RenderNodes};
use serde::Deserialize;

#[derive(Default)]
struct ShadowPlugin;

export_plugin!(ShadowPlugin);

impl LogicPlugin for ShadowPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("shadow", env!("CARGO_PKG_VERSION"))
            .depends_on("scene")
            .depends_on("light")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.provide::<RenderNodes>(Box::new(Shadow));
    }
}

struct Shadow;

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Settings {
    /// Height in pixels of the texture that all the shadows share.
    size: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { size: 4096 }
    }
}

impl NodeKind for Shadow {
    fn id(&self) -> &str {
        "shadow.maps"
    }

    fn create(&self, context: &CreateContext) -> Result<Box<dyn RenderNode>, RenderError> {
        let Settings { size } = context.settings()?;
        Ok(Box::new(ShadowMaps::new(size)))
    }
}
