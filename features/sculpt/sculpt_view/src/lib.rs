//! Shows what is protected from the brushes that sculpt, darker in the image of the scene.

mod node;
mod values;

use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use render_api::{Extractors, RenderNodes};

#[derive(Default)]
struct SculptView;

export_plugin!(SculptView);

impl LogicPlugin for SculptView {
    fn manifest(&self) -> Manifest {
        Manifest::new("sculpt_view", env!("CARGO_PKG_VERSION")).depends_on("scene")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.provide::<Extractors>(Box::new(values::ExtractMask));
        registrar.provide::<RenderNodes>(Box::new(node::MaskKind));
    }
}
