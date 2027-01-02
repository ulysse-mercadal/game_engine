use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use engine_api::ecs::{Component, Entity, Query, Resource, With, World};
use glam::camera::rh::view::look_to_quat;
use glam::{Affine3A, Mat3, Quat, Vec3};
use std::collections::HashSet;
use std::sync::Arc;

/// What the editor shows for an entity. Several can have the same.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "scene.name", always_active)]
pub struct Name(pub String);

/// Nothing below this entity is drawn, itself included, and its lights are off. Systems
/// still see it: to stop them too, use [`Inactive`](engine_api::ecs::Inactive).
#[derive(Component, Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[component(id = "scene.hidden")]
pub struct Hidden;

impl Hidden {
    /// Every entity that is not drawn, from those that have the component.
    ///
    /// # Arguments
    ///
    /// * `hidden` - Those that have it.
    /// * `children` - Gives the children of an entity.
    pub fn spread<'a>(
        hidden: &Query<(Entity, With<Self>)>,
        children: impl Fn(Entity) -> &'a [Entity],
    ) -> HashSet<Entity> {
        let mut found = HashSet::new();
        let mut waiting: Vec<_> = hidden.iter().map(|(entity, _)| entity).collect();
        while let Some(entity) = waiting.pop() {
            if found.insert(entity) {
                waiting.extend_from_slice(children(entity));
            }
        }
        found
    }
}

/// Objects that a view does not draw, for the user to only see the other ones. Nothing changes in the scene, and those
/// that are added later are drawn. It is in the settings of the view, and in the session of the editor.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
#[resource(id = "scene.left_out")]
pub struct LeftOut(pub Arc<HashSet<Entity>>);

/// Position, rotation and scale, relative to the parent if there is one. An object
/// looks towards -Z, and Y is up.
#[derive(Component, Reflect, Clone, Copy, Debug, PartialEq)]
#[component(id = "scene.transform", always_active)]
#[reflect(Default)]
pub struct Transform {
    /// Its place, in meters.
    pub translation: Vec3,
    /// How it is turned, as a quaternion: x, y, z, then w.
    pub rotation: Quat,
    /// What multiplies its size, along its own axes.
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
    /// A place without a rotation or a scale.
    ///
    /// # Arguments
    ///
    /// * `translation` - The place.
    pub fn at(translation: Vec3) -> Self {
        Self {
            translation,
            ..Self::default()
        }
    }

    /// Turns the object towards a point, given relative to the parent like
    /// `translation`. Does nothing if it is already on it.
    ///
    /// Y stays above it, except when it looks straight up or down: Z takes its place,
    /// since an axis along the view cannot be above it.
    ///
    /// # Arguments
    ///
    /// * `target` - The point.
    pub fn looking_at(mut self, target: Vec3) -> Self {
        let Some(forward) = (target - self.translation).try_normalize() else {
            return self;
        };
        let is_vertical = forward.cross(Vec3::Y).length_squared() < 1e-6;
        let up = if is_vertical { Vec3::Z } else { Vec3::Y };
        self.rotation = look_to_quat(forward, up).inverse();
        self
    }

    /// What puts something at a place, from its parent. `None` if the place is endless.
    ///
    /// # Arguments
    ///
    /// * `place` - From the parent.
    pub fn from_affine(place: &Affine3A) -> Option<Self> {
        let (scale, rotation, translation) = place.to_scale_rotation_translation();
        let (scale, rotation) = match rotation.is_normalized() {
            true => (scale, rotation),
            false => closest(place),
        };
        let is_valid = place.is_finite() && rotation.is_finite();
        is_valid.then_some(Self {
            translation,
            rotation,
            scale,
        })
    }

    /// The same place, as a matrix.
    pub fn affine(&self) -> Affine3A {
        Affine3A::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
    }
}

/// The size and the closest rotation of a place that is flat, or whose axes are skewed by a turned
/// and stretched parent. The first axis that has a length is kept, and the next one is turned to a
/// right angle. Those without a length can go anywhere, as long as they are across the others.
///
/// # Arguments
///
/// * `place` - the place
fn closest(place: &Affine3A) -> (Vec3, Quat) {
    let mut axes = Mat3::from(place.matrix3).to_cols_array_2d().map(Vec3::from);
    let side = match place.matrix3.determinant() < 0.0 {
        true => Vec3::new(-1.0, 1.0, 1.0),
        false => Vec3::ONE,
    };
    axes[0] *= side.x;
    let scale = Vec3::from_array(axes.map(Vec3::length));
    let [x, y, z] = axes.map(Vec3::try_normalize);
    let [x, y, z] = match (x, y, z) {
        (Some(x), None, Some(z)) => {
            let z = across(x, Some(z));
            [x, z.cross(x), z]
        }
        (Some(x), y, _) => {
            let y = across(x, y);
            [x, y, x.cross(y)]
        }
        (None, Some(y), z) => {
            let z = across(y, z);
            [y.cross(z), y, z]
        }
        (None, None, Some(z)) => {
            let x = across(z, None);
            [x, z.cross(x), z]
        }
        (None, None, None) => [Vec3::X, Vec3::Y, Vec3::Z],
    };
    (scale * side, Quat::from_mat3(&Mat3::from_cols(x, y, z)))
}

/// The direction at a right angle of an axis that is the closest to another one, or any if the
/// other one is missing or along the axis.
///
/// # Arguments
///
/// * `axis` - The axis, of length 1.
/// * `other` - The other one, of length 1.
fn across(axis: Vec3, other: Option<Vec3>) -> Vec3 {
    let part = other.map(|other| other.reject_from_normalized(axis));
    let part = part.filter(|part| part.length_squared() > 1e-6);
    let direction = part.and_then(Vec3::try_normalize);
    direction.unwrap_or_else(|| axis.any_orthonormal_vector())
}

/// An animation shows the object somewhere for a moment, in the editor. This is where it really
/// is: what is saved, and what comes back afterwards.
#[derive(Component, Reflect, Clone, Copy, Debug, Default, PartialEq)]
#[component(id = "scene.previewed", always_active, transient)]
pub struct Previewed {
    pub place: Transform,
    /// Where the animation put it. The user can move it from there.
    pub shown: Transform,
}

impl Previewed {
    /// Where the object is, with what the user moved since it is shown.
    ///
    /// # Arguments
    ///
    /// * `current` - The transform that the object has now.
    pub fn real_place(&self, current: &Transform) -> Transform {
        /// What the user changed, or else the real one.
        ///
        /// # Arguments
        ///
        /// * `real` - Where it really is.
        /// * `shown` - Where the animation put it.
        /// * `current` - Where it is now.
        fn pick<T: PartialEq>(real: T, shown: T, current: T) -> T {
            if shown == current { real } else { current }
        }
        let (place, shown) = (&self.place, &self.shown);
        Transform {
            translation: pick(place.translation, shown.translation, current.translation),
            rotation: pick(place.rotation, shown.rotation, current.rotation),
            scale: pick(place.scale, shown.scale, current.scale),
        }
    }

    /// Puts an object back where it really is.
    ///
    /// # Arguments
    ///
    /// * `world` - The world.
    /// * `entity` - The object.
    pub fn take_back(world: &mut World, entity: Entity) {
        let Some(previewed) = world.remove::<Self>(entity) else {
            return;
        };
        if let Some(mut transform) = world.get_mut::<Transform>(entity) {
            *transform = previewed.real_place(&transform);
        }
    }
}

/// Where an entity ends up in the world. Each update computes it from [`Transform`]
/// and the parents. Entities get it when they get a transform, and lose it when the
/// transform is removed or disabled: from then on they do not move their children.
#[derive(Component, Reflect, Clone, Copy, Debug, Default, PartialEq)]
#[component(id = "scene.global_transform", always_active, transient)]
pub struct GlobalTransform {
    /// Not saved, since it can be computed again.
    #[reflect(ignore)]
    pub affine: Affine3A,
}

impl GlobalTransform {
    /// Where it is in the world.
    pub fn position(&self) -> Vec3 {
        self.affine.translation.into()
    }

    /// Where the entity looks.
    pub fn forward(&self) -> Vec3 {
        let forward = self.affine.transform_vector3(Vec3::NEG_Z);
        forward.normalize_or(Vec3::NEG_Z)
    }

    /// Where it is turned, without the scale, which parents that are turned can bend.
    /// It keeps [`forward`](Self::forward). It is the identity if what is above the
    /// entity is along its forward direction, which can happen when it is flat.
    pub fn rotation(&self) -> Quat {
        let up = self.affine.transform_vector3(Vec3::Y);
        let rotation = look_to_quat(self.forward(), up.normalize_or(Vec3::Y)).inverse();
        Some(rotation)
            .filter(|it| it.is_finite())
            .unwrap_or_default()
    }
}

/// Draws a mesh with a material. Both are names of assets.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "scene.mesh_instance")]
#[reflect(Default)]
pub struct MeshInstance {
    pub mesh: String,
    /// Without it, or if it does not exist, the mesh is plain white.
    pub material: String,
}

/// What draws an object whose mesh is computed, along with its [`MeshInstance`] if it has one.
/// Each update can compute it again, so it is not saved.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "scene.drawn_meshes", transient)]
pub struct DrawnMeshes(pub Vec<MeshInstance>);

/// Point of view of the image.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "scene.camera")]
pub struct Camera {
    /// Vertical angle, in radians.
    pub field_of_view: f32,
    /// Nothing is drawn closer than that. There is no limit the other way.
    pub near: f32,
    /// The camera with the highest priority is used. If several have the same, it is the one with the
    /// highest [index](Entity::index), which is not always the last created one: the index of an entity that is gone is
    /// used again.
    pub priority: i32,
    /// The [`Layer`](crate::Layer)s that it sees, all of them if there is none.
    pub layers: Vec<String>,
}

impl Camera {
    /// The one of these cameras that is used, and its place:
    /// `Camera::active(&world.query())`. `None` if there is none.
    ///
    /// # Arguments
    ///
    /// * `cameras` - The cameras.
    pub fn active(
        cameras: &Query<(Entity, &Self, &GlobalTransform)>,
    ) -> Option<(Self, GlobalTransform)> {
        let cameras = cameras.iter();
        let active = cameras.max_by_key(|(entity, camera, _)| (camera.priority, *entity));
        active.map(|(_, camera, place)| (camera.clone(), *place))
    }
}

impl Camera {
    /// A camera that sees a whole sphere, and its place.
    ///
    /// # Arguments
    ///
    /// * `center` - Center of the sphere.
    /// * `radius` - Its radius.
    /// * `from` - The direction to look from.
    /// * `ratio` - Width of the image for a height of 1.
    pub fn around(center: Vec3, radius: f32, from: Vec3, ratio: f32) -> (Self, Transform) {
        let camera = Self {
            near: radius * 0.01,
            ..Self::default()
        };
        let narrowest = (camera.field_of_view / 2.0).tan() * ratio.min(1.0);
        let distance = radius / narrowest.atan().sin();
        let place = center + from.normalize_or(Vec3::Z) * distance;
        (camera, Transform::at(place).looking_at(center))
    }
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            field_of_view: 60_f32.to_radians(),
            near: 0.1,
            priority: 0,
            layers: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_place_is_kept() {
        let rotation = Quat::from_euler(glam::EulerRot::YXZ, 0.7, -0.4, 1.2);
        for scale in [
            Vec3::new(2.0, 3.0, 4.0),
            Vec3::new(2.0, 0.0, 4.0),
            Vec3::new(0.0, 3.0, -4.0),
            Vec3::new(0.0, 0.0, 4.0),
            Vec3::ZERO,
        ] {
            let place = Affine3A::from_scale_rotation_translation(scale, rotation, Vec3::X);
            let found = Transform::from_affine(&place).expect("it has a place");
            assert!(found.affine().abs_diff_eq(place, 1e-5), "{scale}");
            assert!(found.rotation.is_normalized(), "{scale}");
        }
        let endless = Affine3A::from_scale(Vec3::splat(f32::INFINITY));
        assert_eq!(Transform::from_affine(&endless), None);
    }

    /// A parent that is turned and stretched gives such axes to its child.
    #[test]
    fn a_place_with_skewed_axes_has_a_rotation() {
        let (skewed, zero) = (Vec3::new(0.8, 0.6, 0.0), Vec3::ZERO);
        let skewed_axes = [
            [Vec3::X, skewed, zero],
            [Vec3::X, zero, skewed],
            [zero, Vec3::X, skewed],
            [Vec3::X, skewed, Vec3::Y],
            [Vec3::X, Vec3::X * 2.0, zero],
            [Vec3::X, zero, -Vec3::X],
            [zero, Vec3::X, Vec3::X],
            [Vec3::X, skewed, Vec3::Z],
            [Vec3::X, skewed, -Vec3::Z],
        ];
        for [x, y, z] in skewed_axes {
            let place = Affine3A::from_mat3(Mat3::from_cols(x, y, z));
            let found = Transform::from_affine(&place).expect("it has a place");
            assert!(found.rotation.is_normalized(), "{x} {y} {z}: {found:?}");
            let first = [x, y, z].iter().position(|axis| *axis != zero);
            let first = first.expect("one axis has a length");
            let shown = found.affine().matrix3.col(first);
            assert!(shown.abs_diff_eq(place.matrix3.col(first), 1e-5));
        }
    }
}
