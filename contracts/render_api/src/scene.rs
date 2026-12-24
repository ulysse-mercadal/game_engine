use crate::RenderError;
use engine_api::ResourceMap;
use engine_api::ecs::{Definition, World};
use glam::camera::rh::view::look_to_mat4;
use glam::{Affine3A, Mat4, Vec3};
use wgpu::{Device, Queue};

engine_api::extension_point! {
    /// What plugins take out of the world for the passes that draw it.
    pub Extractors("render.extractors"): dyn Extractor
}

/// Turns components into data for the GPU, such as "all the lights".
///
/// Passes never read the world. An extractor only runs if a pass asks for what it
/// provides, once per frame.
pub trait Extractor: Send + Sync {
    /// The input that it writes: `Definition::resource::<SceneLights>()`.
    fn provides(&self) -> Definition;

    /// Updates its input. It finds there what it wrote the frame before, so it can
    /// keep buffers and send only what changed.
    fn extract(&self, ctx: &mut ExtractContext) -> Result<(), RenderError>;
}

/// Where an image is seen from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewpoint {
    /// Place of the eye in the world. It looks towards -Z, and Y is up.
    pub place: Affine3A,
    /// Vertical angle, in radians.
    pub field_of_view: f32,
    /// Nothing is drawn closer than that.
    pub near: f32,
}

impl Viewpoint {
    /// From the world to the eye, where the image is around -Z. The scale of the place
    /// does not count, it would distort the image.
    pub fn to_eye(&self) -> Mat4 {
        let axis = |axis| self.place.transform_vector3(axis).normalize_or(axis);
        let position = self.place.translation.into();
        look_to_mat4(position, axis(Vec3::NEG_Z), axis(Vec3::Y))
    }
}

pub struct ExtractContext<'a> {
    pub world: &'a World,
    pub device: &'a Device,
    pub queue: &'a Queue,
    /// Size of the final image.
    pub size: [u32; 2],
    /// Replaces the camera of the scene, for an editor.
    pub viewpoint: Option<Viewpoint>,
    /// What else is only for this view, such as "outline this object".
    pub settings: &'a ResourceMap,
    pub inputs: &'a mut RenderInputs,
}

/// Data of the scene on the GPU, by type. It is shared by every pass of a frame.
pub type RenderInputs = ResourceMap;
