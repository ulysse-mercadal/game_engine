use crate::RenderError;
use engine_api::ecs::{Definition, Resource, Schema, World, drop_safely};
use glam::camera::rh::view::look_to_mat4;
use glam::{Affine3A, Mat4, Vec3};
use std::any::Any;
use std::collections::HashMap;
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
    pub inputs: &'a mut RenderInputs,
}

/// Data of the scene on the GPU, by type. It is shared by every pass of a frame.
#[derive(Default)]
pub struct RenderInputs {
    entries: HashMap<&'static str, Entry>,
}

struct Entry {
    schema: Schema,
    value: Box<dyn Any + Send + Sync>,
}

impl RenderInputs {
    pub fn insert<R: Resource>(&mut self, value: R) {
        let entry = Entry {
            schema: R::SCHEMA,
            value: Box::new(value),
        };
        drop_safely(self.entries.insert(R::ID, entry));
    }

    /// `None` if nobody wrote it, or if its type was compiled again since.
    pub fn get<R: Resource>(&self) -> Option<&R> {
        let entry = self.entries.get(R::ID);
        let current = entry.filter(|entry| entry.schema == R::SCHEMA)?;
        current.value.downcast_ref()
    }

    /// Takes a value out, usually to write it again.
    pub fn remove<R: Resource>(&mut self) -> Option<R> {
        self.get::<R>()?;
        let entry = self.entries.remove(R::ID)?;
        entry.value.downcast().ok().map(|value| *value)
    }

    /// Forgets the inputs whose id is refused.
    pub fn retain(&mut self, keep: impl Fn(&str) -> bool) {
        let removed = self.entries.extract_if(|id, _| !keep(id));
        removed.for_each(drop_safely);
    }
}
