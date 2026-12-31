use bytemuck::{Pod, Zeroable};
use engine_api::ecs::{Entity, Query, Resource};
use render_api::wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindGroupLayoutDescriptor,
    BindGroupLayoutEntry, BindingType, Buffer, BufferBindingType, Device, ShaderStages,
};
use render_api::{ExtractContext, Lens, Viewpoint};
use scene_types::{Camera, GlobalTransform, Layers};

/// WGSL of `View`, the same as [`ViewUniform`]. [`MESH_SHADER`](crate::MESH_SHADER) already
/// contains it.
pub const VIEW_SHADER: &str = include_str!("view.wgsl");

/// Where to draw from: the viewpoint that was asked for, or else the active camera.
/// `None` if there is neither.
///
/// # Arguments
///
/// * `ctx` - The world, and what was asked for.
pub fn viewpoint(ctx: &ExtractContext) -> Option<Viewpoint> {
    ctx.viewpoint
        .or_else(|| camera_viewpoint(&ctx.world.query()))
}

/// What the active camera sees: `camera_viewpoint(&world.query())`. `None` if there is
/// no camera.
///
/// # Arguments
///
/// * `cameras` - The cameras.
pub fn camera_viewpoint(cameras: &Query<(Entity, &Camera, &GlobalTransform)>) -> Option<Viewpoint> {
    let (camera, place) = Camera::active(cameras)?;
    Some(Viewpoint {
        place: place.affine,
        lens: Lens::Perspective {
            field_of_view: camera.field_of_view,
        },
        near: camera.near,
    })
}

/// Bits of the layers to draw: those of the active camera, or all of them if another
/// viewpoint was asked for or if there is no camera.
///
/// # Arguments
///
/// * `ctx` - The world, and what was asked for.
/// * `layers` - The layers of the world.
pub fn visible_layers(ctx: &ExtractContext, layers: &Layers) -> u32 {
    let camera = match ctx.viewpoint {
        Some(_) => None,
        None => Camera::active(&ctx.world.query()),
    };
    camera.map_or(u32::MAX, |(camera, _)| layers.mask(&camera.layers))
}

/// Objects that stand out in a view of the editor, along with their children. It is in the
/// settings of the view.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
#[resource(id = "scene.highlight")]
pub struct Highlight {
    pub selected: Vec<Entity>,
    pub hovered: Option<Entity>,
    /// Does not stand out, even as a child of another one: its own elements do, for instance.
    pub without: Option<Entity>,
}

/// Whether transparent objects are drawn in a view as if they hid what is behind them, so that what
/// goes over the image does the same. It is in the settings of the view, and in the inputs of the passes.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[resource(id = "scene.opaque_view")]
pub struct OpaqueView(pub bool);

/// Point of view. Absent if the scene has no camera.
#[derive(Resource)]
#[resource(id = "scene.view")]
pub struct SceneView {
    /// Holds a [`ViewUniform`].
    pub buffer: Buffer,
}

impl SceneView {
    /// Layout of a group with only the view, as [`MESH_SHADER`](crate::MESH_SHADER) reads
    /// it.
    ///
    /// # Arguments
    ///
    /// * `device` - The device.
    pub fn layout(device: &Device) -> BindGroupLayout {
        device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("scene view"),
            entries: &[Self::entry(0)],
        })
    }

    /// The view, among others in a layout.
    ///
    /// # Arguments
    ///
    /// * `binding` - Number of the binding in the shader.
    pub fn entry(binding: u32) -> BindGroupLayoutEntry {
        BindGroupLayoutEntry {
            binding,
            visibility: ShaderStages::VERTEX_FRAGMENT,
            ty: BindingType::Buffer {
                ty: BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }
    }

    /// The view, for a group with this layout.
    ///
    /// # Arguments
    ///
    /// * `device` - The device.
    /// * `layout` - Comes from [`SceneView::layout`].
    pub fn group(&self, device: &Device, layout: &BindGroupLayout) -> BindGroup {
        device.create_bind_group(&BindGroupDescriptor {
            label: Some("scene view"),
            layout,
            entries: &[BindGroupEntry {
                binding: 0,
                resource: self.buffer.as_entire_binding(),
            }],
        })
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct ViewUniform {
    /// From the world to the screen. The depth goes from 1, near, to 0, far away.
    pub projection: [[f32; 4]; 4],
    pub position: [f32; 3],
    /// 1, or 0 if everything keeps its size.
    pub is_perspective: f32,
    /// Where the eye looks.
    pub forward: [f32; 3],
    pub padding: f32,
    /// From the screen to the world.
    pub inverse: [[f32; 4]; 4],
}
