use crate::common::{
    COLOR, Resource, ScreenPass, color_output, input_view, texture_entry, texture_input,
};
use crate::highlight::Highlighted;
use engine_api::ecs::Definition;
use render_api::wgpu::TextureSampleType;
use render_api::{NodeDesc, PassContext, PrepareContext, RenderError, RenderNode, TextureKind};

/// A line around the shapes of a mask.
#[derive(Default)]
pub struct OutlineNode {
    gpu: Option<Passes>,
}

struct Passes {
    outline: ScreenPass,
    copy: ScreenPass,
}

impl RenderNode for OutlineNode {
    fn describe(&self) -> NodeDesc {
        NodeDesc {
            inputs: vec![
                texture_input(COLOR, TextureKind::Float),
                texture_input("mask", TextureKind::Float),
            ],
            outputs: vec![color_output()],
            scene: vec![Definition::resource::<Highlighted>()],
            ..NodeDesc::default()
        }
    }

    fn prepare(&mut self, context: &PrepareContext) -> Result<(), RenderError> {
        let shader = include_str!("outline.wgsl");
        let mask = texture_entry(1, TextureSampleType::Float { filterable: false });
        self.gpu = Some(Passes {
            outline: ScreenPass::new(context, "outline", shader, "fragment", &[mask])?,
            copy: ScreenPass::copy(context)?,
        });
        Ok(())
    }

    /// If nothing is highlighted, the image is only copied, because looking for lines
    /// takes time.
    fn record(&self, context: &mut PassContext) {
        let gpu = self.gpu.as_ref().expect("the node was prepared");
        let highlighted = context.scene::<Highlighted>();
        if highlighted.is_none_or(Highlighted::is_empty) {
            return gpu.copy.draw(context, "outline", Vec::new());
        }
        let mask = Resource::Texture(input_view(context, "mask"));
        gpu.outline.draw(context, "outline", vec![mask]);
    }
}
