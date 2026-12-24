use crate::common::{
    COLOR, Resource, ScreenPass, color_output, input_view, texture_entry, texture_input,
};
use render_api::wgpu::TextureSampleType;
use render_api::{NodeDesc, PassContext, PrepareContext, RenderError, RenderNode, TextureKind};

/// A line around the shapes of a mask.
#[derive(Default)]
pub struct OutlineNode {
    gpu: Option<ScreenPass>,
}

impl RenderNode for OutlineNode {
    fn describe(&self) -> NodeDesc {
        NodeDesc {
            inputs: vec![
                texture_input(COLOR, TextureKind::Float),
                texture_input("mask", TextureKind::Float),
            ],
            outputs: vec![color_output()],
            ..NodeDesc::default()
        }
    }

    fn prepare(&mut self, context: &PrepareContext) -> Result<(), RenderError> {
        let shader = concat!(include_str!("screen.wgsl"), include_str!("outline.wgsl"));
        let mask = texture_entry(0, TextureSampleType::Float { filterable: false });
        self.gpu = Some(ScreenPass::new(context, "outline", shader, &[mask])?);
        Ok(())
    }

    fn record(&self, context: &mut PassContext) {
        let gpu = self.gpu.as_ref().expect("the node was prepared");
        let mask = Resource::Texture(input_view(context, "mask"));
        gpu.draw(context, "outline", &[mask]);
    }
}
