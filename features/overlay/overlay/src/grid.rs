use crate::common::{
    COLOR, Resource, ScreenPass, color_output, input_view, texture_entry, texture_input,
};
use engine_api::ecs::Definition;
use render_api::wgpu::TextureSampleType;
use render_api::{NodeDesc, PassContext, PrepareContext, RenderError, RenderNode, TextureKind};
use scene_render_types::{SceneView, VIEW_SHADER};

/// Lines on the ground, every meter, that fade far away.
#[derive(Default)]
pub struct GridNode {
    gpu: Option<Passes>,
}

struct Passes {
    grid: ScreenPass,
    copy: ScreenPass,
}

impl RenderNode for GridNode {
    /// The depth is read as a plain number, because OpenGL cannot load a pixel of a
    /// depth.
    fn describe(&self) -> NodeDesc {
        NodeDesc {
            inputs: vec![
                texture_input(COLOR, TextureKind::Float),
                texture_input("depth", TextureKind::Float),
            ],
            outputs: vec![color_output()],
            scene: vec![Definition::resource::<SceneView>()],
            ..NodeDesc::default()
        }
    }

    fn prepare(&mut self, context: &PrepareContext) -> Result<(), RenderError> {
        let shader = [VIEW_SHADER, include_str!("grid.wgsl")].concat();
        let depth = TextureSampleType::Float { filterable: false };
        let entries = [SceneView::entry(1), texture_entry(2, depth)];
        self.gpu = Some(Passes {
            grid: ScreenPass::new(context, "grid", &shader, "fragment", &entries)?,
            copy: ScreenPass::copy(context)?,
        });
        Ok(())
    }

    fn record(&self, context: &mut PassContext) {
        let gpu = self.gpu.as_ref().expect("the node was prepared");
        let depth = input_view(context, "depth");
        let Some(view) = context.scene::<SceneView>() else {
            return gpu.copy.draw(context, "grid", Vec::new());
        };
        let resources = vec![Resource::Buffer(&view.buffer), Resource::Texture(depth)];
        gpu.grid.draw(context, "grid", resources);
    }
}
