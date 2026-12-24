use bevy_reflect::Reflect;
use engine_api::ecs::{Component, Entity, World};
use glam::camera::rh::view::look_to_quat;
use glam::{Affine3A, Quat, Vec3};
use render_api::{ExtractContext, Viewpoint};

/// What the editor shows for an entity. Several can have the same.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "scene.name")]
pub struct Name(pub String);

/// Position, rotation and scale, relative to the parent if there is one. An object
/// looks towards -Z, and Y is up.
#[derive(Component, Reflect, Clone, Copy, Debug, PartialEq)]
#[component(id = "scene.transform")]
pub struct Transform {
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            translation: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        }
    }
}

impl Transform {
    pub fn at(translation: Vec3) -> Self {
        Self {
            translation,
            ..Self::default()
        }
    }

    /// Turns the object towards a point, given relative to the parent like
    /// `translation`. Does nothing if it is already on it.
    pub fn looking_at(mut self, target: Vec3) -> Self {
        let Some(forward) = (target - self.translation).try_normalize() else {
            return self;
        };
        // Any other axis works when looking straight up or down.
        let is_vertical = forward.cross(Vec3::Y).length_squared() < 1e-6;
        let up = if is_vertical { Vec3::Z } else { Vec3::Y };
        self.rotation = look_to_quat(forward, up).inverse();
        self
    }

    pub fn affine(&self) -> Affine3A {
        Affine3A::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
    }
}

/// Where an entity ends up in the world. Each update computes it from [`Transform`]
/// and the parents. Entities get it when they get a transform, and lose it when the
/// transform is removed or disabled: from then on they do not move their children.
#[derive(Component, Reflect, Clone, Copy, Debug, Default, PartialEq)]
#[component(id = "scene.global_transform")]
pub struct GlobalTransform {
    /// Not saved, since it can be computed again.
    #[reflect(ignore)]
    pub affine: Affine3A,
}

impl GlobalTransform {
    pub fn position(&self) -> Vec3 {
        self.affine.translation.into()
    }

    /// Where the entity looks.
    pub fn forward(&self) -> Vec3 {
        let forward = self.affine.transform_vector3(Vec3::NEG_Z);
        forward.normalize_or(Vec3::NEG_Z)
    }
}

/// Draws a mesh with a material. Both are names of assets.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "scene.mesh_instance")]
pub struct MeshInstance {
    pub mesh: String,
    /// Without it, or if it does not exist, the mesh is plain white.
    pub material: String,
}

/// Point of view of the image.
#[derive(Component, Reflect, Clone, Copy, Debug, PartialEq)]
#[component(id = "scene.camera")]
pub struct Camera {
    /// Vertical angle, in radians.
    pub field_of_view: f32,
    /// Nothing is drawn closer than that. There is no limit the other way.
    pub near: f32,
    /// The camera with the highest priority is used, or the last created one if
    /// several have the same.
    pub priority: i32,
}

impl Camera {
    /// Where to draw from: the viewpoint that was asked for, or else the active camera.
    pub fn viewpoint(ctx: &ExtractContext) -> Option<Viewpoint> {
        let of_scene = || {
            let (camera, place) = Self::active(ctx.world)?;
            Some(Viewpoint {
                place: place.affine,
                field_of_view: camera.field_of_view,
                near: camera.near,
            })
        };
        ctx.viewpoint.or_else(of_scene)
    }

    /// The camera that is used, and where it is.
    pub fn active(world: &World) -> Option<(Self, GlobalTransform)> {
        let cameras = world.query::<(Entity, &Self, &GlobalTransform)>();
        let cameras = cameras.iter();
        let active = cameras.max_by_key(|(entity, camera, _)| (camera.priority, *entity));
        active.map(|(_, camera, place)| (*camera, *place))
    }
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            field_of_view: 60_f32.to_radians(),
            near: 0.1,
            priority: 0,
        }
    }
}
