use bytemuck::bytes_of;
use engine_api::ecs::Definition;
use glam::Vec3;
use glam::camera::rh::{proj::directx::perspective_infinite_reverse, view::look_to_mat4};
use render_api::wgpu::{BufferDescriptor, BufferUsages, Device};
use render_api::{ExtractContext, Extractor, RenderError, Viewpoint};
use scene_types::Camera;
use scene_types::render::{SceneView, ViewUniform};

pub struct ExtractView;

impl Extractor for ExtractView {
    fn provides(&self) -> Definition {
        Definition::resource::<SceneView>()
    }

    fn extract(&self, ctx: &mut ExtractContext) -> Result<(), RenderError> {
        let old = ctx.inputs.remove::<SceneView>();
        let Some(eye) = Camera::viewpoint(ctx) else {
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
    let position = eye.place.translation.into();
    // The scale of a camera would distort the image.
    let axis = |axis| eye.place.transform_vector3(axis).normalize_or(axis);
    let look = look_to_mat4(position, axis(Vec3::NEG_Z), axis(Vec3::Y));
    ViewUniform {
        projection: (lens * look).to_cols_array_2d(),
        position: position.to_array(),
        padding: 0.0,
    }
}
