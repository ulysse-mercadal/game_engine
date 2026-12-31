//! Helps to edit a scene, over its image: a grid on the ground, and a line around the
//! objects that are selected.

mod common;
mod depth;
mod grid;
mod highlight;
mod mask;
mod outline;

use common::Kind;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use render_api::{Extractors, RenderNodes};

#[derive(Default)]
struct OverlayPlugin;

export_plugin!(OverlayPlugin);

impl LogicPlugin for OverlayPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("overlay", env!("CARGO_PKG_VERSION")).depends_on("scene")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.provide::<Extractors>(Box::new(highlight::ExtractHighlight));
        registrar.provide::<Extractors>(Box::new(depth::ExtractOpaque));
        registrar.provide::<RenderNodes>(Box::new(depth::DepthKind));
        for kind in [
            Kind::new::<grid::GridNode>("overlay.grid"),
            Kind::new::<mask::MaskNode>("overlay.mask"),
            Kind::new::<outline::OutlineNode>("overlay.outline"),
        ] {
            registrar.provide::<RenderNodes>(Box::new(kind));
        }
    }
}
