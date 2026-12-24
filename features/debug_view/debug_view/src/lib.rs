//! Other ways to look at a scene, to understand it: without lights, only its triangles,
//! its normals or its depth.

mod edges;
mod surface;
mod wireframe;

use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use render_api::wgpu::TextureFormat;
use render_api::{Extractors, RenderNodes};

/// Of the images: they can be shown as they are.
const COLOR: TextureFormat = TextureFormat::Rgba8UnormSrgb;

#[derive(Default)]
struct DebugViewPlugin;

export_plugin!(DebugViewPlugin);

impl LogicPlugin for DebugViewPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("debug_view", env!("CARGO_PKG_VERSION")).depends_on("scene")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.provide::<Extractors>(Box::new(edges::ExtractEdges));
        registrar.provide::<RenderNodes>(Box::new(surface::SurfaceKind));
        registrar.provide::<RenderNodes>(Box::new(wireframe::WireframeKind));
    }
}
