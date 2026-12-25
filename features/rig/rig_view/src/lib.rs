//! Shows how much a bone pulls each part of a mesh, with colors over the image of the scene.

mod colors;
mod node;

use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use render_api::{Extractors, RenderNodes};

#[derive(Default)]
struct RigView;

export_plugin!(RigView);

impl LogicPlugin for RigView {
    fn manifest(&self) -> Manifest {
        Manifest::new("rig_view", env!("CARGO_PKG_VERSION"))
            .depends_on("scene")
            .depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.provide::<Extractors>(Box::new(colors::ExtractColors));
        registrar.provide::<RenderNodes>(Box::new(node::WeightsKind));
    }
}
