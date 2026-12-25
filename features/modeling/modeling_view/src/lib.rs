//! Draws the vertices, the edges and the faces of the mesh that the user edits, over the image
//! of the scene.

mod cage;
mod elements;
mod node;

use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use render_api::{Extractors, RenderNodes};

#[derive(Default)]
struct ModelingView;

export_plugin!(ModelingView);

impl LogicPlugin for ModelingView {
    fn manifest(&self) -> Manifest {
        Manifest::new("modeling_view", env!("CARGO_PKG_VERSION"))
            .depends_on("scene")
            .depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.provide::<Extractors>(Box::new(cage::ExtractCage));
        registrar.provide::<RenderNodes>(Box::new(node::CageKind));
    }
}
