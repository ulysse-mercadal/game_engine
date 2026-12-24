use crate::common::{
    COLOR, Resource, ScreenPass, color_output, input_view, texture_entry, texture_input, view_entry,
};
use engine_api::ecs::Definition;
use render_api::wgpu::TextureSampleType;
use render_api::{NodeDesc, PassContext, PrepareContext, RenderError, RenderNode, TextureKind};
use scene_render_types::SceneView;

/// Lines on the ground, every meter, that fade far away.
#[derive(Default)]
pub struct GridNode {
    gpu: Option<ScreenPass>,
}

impl RenderNode for GridNode {
    fn describe(&self) -> NodeDesc {
        NodeDesc {
            inputs: vec![
                texture_input(COLOR, TextureKind::Float),
                // Read as a plain number: OpenGL cannot load a pixel of a depth.
                texture_input("depth", TextureKind::Float),
            ],
            outputs: vec![color_output()],
            scene: vec![Definition::resource::<SceneView>()],
            ..NodeDesc::default()
        }
    }

    fn prepare(&mut self, context: &PrepareContext) -> Result<(), RenderError> {
        let shader = concat!(include_str!("screen.wgsl"), include_str!("grid.wgsl"));
        let depth = TextureSampleType::Float { filterable: false };
        let entries = [view_entry(0), texture_entry(1, depth)];
        self.gpu = Some(ScreenPass::new(context, "grid", shader, &entries)?);
        Ok(())
    }

    fn record(&self, context: &mut PassContext) {
        let gpu = self.gpu.as_ref().expect("the node was prepared");
        let depth = input_view(context, "depth");
        if let Some(view) = context.scene::<SceneView>() {
            let resources = [Resource::Buffer(&view.buffer), Resource::Texture(depth)];
            gpu.draw(context, "grid", &resources);
        }
    }
}
