//! Passes written in WGSL. The ports of the node are read from the shader itself.
//!
//! A shader only has a fragment stage, which covers the whole image. It can take the
//! position in the image as `@location(0) uv: vec2f`.
//!
//! - Each texture or read-only storage buffer of group 0 is an input, named after
//!   its variable.
//!   To read a depth on OpenGL too, use `texture_2d<f32>` and `textureLoad`.
//! - Each result is an output, named after its field, or `color` if the shader
//!   returns a single value.
//! - Each field of the uniform is a value. Two `u32` are filled by the node instead:
//!   `iteration`, the number of the current repetition, and `first_frame`, which is 1
//!   when an input should have the previous image but there is none yet.

mod interface;
mod node;
mod settings;

use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use interface::Interface;
use node::ShaderNode;
use render_api::{CreateContext, NodeKind, RenderError, RenderNode, RenderNodes};
use settings::Settings;

#[derive(Default)]
struct ShaderPassPlugin;

export_plugin!(ShaderPassPlugin);

impl LogicPlugin for ShaderPassPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("shader_pass", env!("CARGO_PKG_VERSION"))
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.provide::<RenderNodes>(Box::new(FullscreenShader));
    }
}

struct FullscreenShader;

impl NodeKind for FullscreenShader {
    fn id(&self) -> &str {
        "shader.fullscreen"
    }

    fn create(&self, context: &CreateContext) -> Result<Box<dyn RenderNode>, RenderError> {
        let settings: Settings = context.settings()?;
        let source = context.shaders.read(&settings.shader)?;
        let interface = Interface::read(&source, &settings.shader)?;
        Ok(Box::new(ShaderNode::new(settings, source, interface)?))
    }
}
