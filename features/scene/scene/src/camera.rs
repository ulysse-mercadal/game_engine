use bytemuck::bytes_of;
use engine_api::ecs::Definition;
use glam::camera::rh::proj::directx::perspective_infinite_reverse;
use render_api::wgpu::{BufferDescriptor, BufferUsages, Device};
use render_api::{ExtractContext, Extractor, RenderError, Viewpoint};
use scene_render_types::{SceneView, ViewUniform, viewpoint};

pub struct ExtractView;

impl Extractor for ExtractView {
    fn provides(&self) -> Definition {
        Definition::resource::<SceneView>()
    }

    fn extract(&self, ctx: &mut ExtractContext) -> Result<(), RenderError> {
        let old = ctx.inputs.remove::<SceneView>();
        let Some(eye) = viewpoint(ctx) else {
            return Ok(());
        };
        let uniform = view(eye, ctx.size);
        let view = old.unwrap_or_else(|| create(ctx.device));
        ctx.queue.write_buffer(&view.buffer, 0, bytes_of(&uniform));
        ctx.inputs.insert(view);
        Ok(())
    }
}

fn create(device: &Device) -> SceneView {
    SceneView {
        buffer: device.create_buffer(&BufferDescriptor {
            label: Some("scene view"),
            size: size_of::<ViewUniform>() as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }),
    }
}

fn view(eye: Viewpoint, [width, height]: [u32; 2]) -> ViewUniform {
    let ratio = width as f32 / height as f32;
    let lens = perspective_infinite_reverse(eye.field_of_view, ratio, eye.near);
    let projection = lens * eye.to_eye();
    ViewUniform {
        projection: projection.to_cols_array_2d(),
        position: eye.place.translation.to_array(),
        padding: 0.0,
        inverse: projection.inverse().to_cols_array_2d(),
    }
}
