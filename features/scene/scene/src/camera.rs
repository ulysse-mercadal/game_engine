use bytemuck::bytes_of;
use engine_api::ecs::{Definition, World};
use glam::Vec3;
use glam::camera::rh::{proj::directx::perspective_infinite_reverse, view::look_to_mat4};
use render_api::wgpu::{BufferDescriptor, BufferUsages, Device};
use render_api::{ExtractContext, Extractor, RenderError};
use scene_types::render::{SceneView, ViewUniform};
use scene_types::{Camera, GlobalTransform};

pub struct ExtractView;

impl Extractor for ExtractView {
    fn provides(&self) -> Definition {
        Definition::resource::<SceneView>()
    }

    fn extract(&self, ctx: &mut ExtractContext) -> Result<(), RenderError> {
        let old = ctx.inputs.remove::<SceneView>();
        let Some(uniform) = view(ctx.world, ctx.size) else {
            return Ok(());
        };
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

fn view(world: &World, [width, height]: [u32; 2]) -> Option<ViewUniform> {
    let cameras = world.query::<(&Camera, &GlobalTransform)>();
    let (camera, place) = cameras.iter().max_by_key(|(camera, _)| camera.priority)?;
    let ratio = width as f32 / height as f32;
    let Camera {
        field_of_view,
        near,
        ..
    } = *camera;
    let lens = perspective_infinite_reverse(field_of_view, ratio, near);
    // The scale of a camera would distort the image.
    let up = place
        .affine
        .transform_vector3(Vec3::Y)
        .normalize_or(Vec3::Y);
    let look = look_to_mat4(place.position(), place.forward(), up);
    Some(ViewUniform {
        projection: (lens * look).to_cols_array_2d(),
        position: place.position().to_array(),
        padding: 0.0,
    })
}
