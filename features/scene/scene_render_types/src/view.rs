use bytemuck::{Pod, Zeroable};
use engine_api::ecs::{Entity, Query, Resource};
use render_api::wgpu::Buffer;
use render_api::{ExtractContext, Viewpoint};
use scene_types::{Camera, GlobalTransform};

/// Where to draw from: the viewpoint that was asked for, or else the active camera.
pub fn viewpoint(ctx: &ExtractContext) -> Option<Viewpoint> {
    ctx.viewpoint
        .or_else(|| camera_viewpoint(&ctx.world.query()))
}

/// What the active camera sees: `camera_viewpoint(&world.query())`.
pub fn camera_viewpoint(cameras: &Query<(Entity, &Camera, &GlobalTransform)>) -> Option<Viewpoint> {
    let (camera, place) = Camera::active(cameras)?;
    Some(Viewpoint {
        place: place.affine,
        field_of_view: camera.field_of_view,
        near: camera.near,
    })
}

/// Objects that stand out in a view of the editor, along with their children. It is in the
/// settings of the view.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
#[resource(id = "scene.highlight")]
pub struct Highlight {
    pub selected: Vec<Entity>,
    pub hovered: Option<Entity>,
}

/// Point of view. Absent if the scene has no camera.
#[derive(Resource)]
#[resource(id = "scene.view")]
pub struct SceneView {
    /// Holds a [`ViewUniform`].
    pub buffer: Buffer,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct ViewUniform {
    /// From the world to the screen. The depth goes from 1, near, to 0, far away.
    pub projection: [[f32; 4]; 4],
    pub position: [f32; 3],
    pub padding: f32,
    /// From the screen to the world.
    pub inverse: [[f32; 4]; 4],
}
