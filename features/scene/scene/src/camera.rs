use bytemuck::bytes_of;
use engine_api::ecs::Definition;
use render_api::wgpu::{BufferDescriptor, BufferUsages, Device};
use render_api::{ExtractContext, Extractor, Lens, RenderError, Viewpoint};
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

/// Room for what the shaders know of the camera.
///
/// # Arguments
///
/// * `device` - The device.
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

/// What the shaders know of the camera.
///
/// # Arguments
///
/// * `eye` - What the camera sees.
/// * `width` - Width of the image.
/// * `height` - Height of the image.
fn view(eye: Viewpoint, [width, height]: [u32; 2]) -> ViewUniform {
    let ratio = width as f32 / height as f32;
    let projection = eye.projection(ratio);
    ViewUniform {
        projection: projection.to_cols_array_2d(),
        position: eye.place.translation.to_array(),
        is_perspective: match eye.lens {
            Lens::Perspective { .. } => 1.0,
            Lens::Orthographic { .. } => 0.0,
        },
        forward: eye.forward().to_array(),
        padding: 0.0,
        inverse: projection.inverse().to_cols_array_2d(),
    }
}
