use crate::{RenderError, SceneCounts, Sending};
use engine_api::ResourceMap;
use engine_api::ecs::{Definition, World};
use glam::camera::rh::proj::directx::{orthographic, perspective_infinite_reverse};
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
    ///
    /// # Arguments
    ///
    /// * `ctx` - The world, the card and what the input was the frame before.
    ///
    /// # Errors
    ///
    /// Fails if the input cannot be made from the world.
    fn extract(&self, ctx: &mut ExtractContext) -> Result<(), RenderError>;
}

/// How close to an eye things can be drawn in perspective. All depths are the same without it.
const CLOSEST: f32 = 1e-4;

/// Where an image is seen from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewpoint {
    /// Place of the eye in the world. It looks towards -Z, and Y is up.
    pub place: Affine3A,
    pub lens: Lens,
    /// Nothing is drawn closer than that. In perspective, it is at least a tenth of a
    /// millimeter.
    pub near: f32,
}

/// How the world becomes flat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lens {
    /// What is far looks small. There is no limit to how far the eye sees.
    Perspective {
        /// Vertical angle, in radians.
        field_of_view: f32,
    },
    /// Everything keeps its size, as on a plan.
    ///
    /// The nearest distance can be negative, to show what is behind the eye.
    Orthographic {
        /// Of what is seen, in the world.
        height: f32,
        /// Nothing is drawn further than that.
        far: f32,
    },
}

impl Viewpoint {
    /// From the world to the eye, where the image is around -Z. The scale of the place
    /// does not count, it would distort the image.
    pub fn to_eye(&self) -> Mat4 {
        let axis = |axis| self.place.transform_vector3(axis).normalize_or(axis);
        let position = self.place.translation.into();
        look_to_mat4(position, axis(Vec3::NEG_Z), axis(Vec3::Y))
    }

    /// From the world to an image whose width is `ratio` times its height. The depth goes
    /// from 1, near, to 0, far away.
    ///
    /// # Arguments
    ///
    /// * `ratio` - Width of the image for a height of 1.
    pub fn projection(&self, ratio: f32) -> Mat4 {
        let lens = match self.lens {
            Lens::Perspective { field_of_view } => {
                perspective_infinite_reverse(field_of_view, ratio, self.near.max(CLOSEST))
            }
            Lens::Orthographic { height, far } => {
                let [x, y] = [height * ratio / 2.0, height / 2.0];
                orthographic(-x, x, -y, y, far, self.near)
            }
        };
        lens * self.to_eye()
    }

    /// Where the eye looks.
    pub fn forward(&self) -> Vec3 {
        let forward = self.place.transform_vector3(Vec3::NEG_Z);
        forward.normalize_or(Vec3::NEG_Z)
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
    /// To ask before what is large is sent.
    pub sending: &'a mut Sending,
    /// What the user can read about this frame, empty at first.
    pub counts: &'a mut SceneCounts,
}

/// Data of the scene on the GPU, by type. It is shared by every pass of a frame.
pub type RenderInputs = ResourceMap;
