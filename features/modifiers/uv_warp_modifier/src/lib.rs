//! Moves the image on a mesh.

use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh};
use engine_api::ecs::{Component, Entity};
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use glam::{Affine3A, Vec2, Vec3};
use mesh_tools_types::{group_weights, uv_map};
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct UvWarpPlugin;

export_plugin!(UvWarpPlugin);

impl LogicPlugin for UvWarpPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("uv_warp_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<UvWarp>(registrar);
    }
}

/// Moves, turns and resizes the image on a mesh. Its settings can be animated, or follow how an object is
/// placed from another one.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.uv_warp")]
pub struct UvWarp {
    /// The texture coordinates to change. If it is empty, they are the ones that are drawn.
    pub map: String,
    /// What stays at the same place of the image when it turns or changes size. The image goes from 0 to 1.
    pub center: Vec2,
    /// How far the coordinates move. 1 is a whole image.
    pub offset: Vec2,
    /// How much larger the coordinates are.
    pub scale: Vec2,
    /// How much they turn, in radians.
    pub angle: f32,
    /// With `to`, coordinates also move like this object as `to` sees it.
    pub from: Option<Entity>,
    /// See `from`.
    pub to: Option<Entity>,
    /// The axis of `to` that goes to the right of the image.
    pub across: Axis,
    /// The axis of `to` that goes to the top of the image.
    pub up: Axis,
    /// The group of vertices whose weights say how much each one changes. All of them do if it is empty
    /// or does not exist.
    pub group: String,
}

/// An axis of an object.
#[derive(Reflect, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// To the right.
    X,
    /// Up.
    Y,
    /// Towards the back.
    Z,
}

impl Axis {
    fn direction(self) -> Vec3 {
        match self {
            Self::X => Vec3::X,
            Self::Y => Vec3::Y,
            Self::Z => Vec3::Z,
        }
    }
}

impl Default for UvWarp {
    fn default() -> Self {
        Self {
            map: String::new(),
            center: Vec2::splat(0.5),
            offset: Vec2::ZERO,
            scale: Vec2::ONE,
            angle: 0.0,
            from: None,
            to: None,
            across: Axis::X,
            up: Axis::Y,
            group: String::new(),
        }
    }
}

impl Modifier for UvWarp {
    fn objects(&self) -> Vec<Entity> {
        self.from.into_iter().chain(self.to).collect()
    }

    fn apply(&self, mesh: &EditMesh, places: &Places) -> Result<EditMesh, ModifierError> {
        let map = uv_map(mesh, &self.map);
        if mesh.values::<Vec2>(Domain::Corner, &map).is_none() {
            return Ok(mesh.clone());
        }
        let follows = self.follows(places)?;
        let weights = group_weights(mesh, &self.group);
        let vertices = mesh.corner_vertices().into_iter();
        let mut warped = mesh.clone();
        let uvs = warped.values_mut::<Vec2>(Domain::Corner, &map).iter_mut();
        for (uv, vertex) in uvs.zip(vertices) {
            let end = self.warp(*uv, follows);
            *uv = uv.lerp(end, weights[vertex as usize]);
        }
        Ok(warped)
    }
}

impl UvWarp {
    /// Where `from` is for `to`. Nothing moves without both.
    ///
    /// # Arguments
    ///
    /// * `places` - Where they are.
    ///
    /// # Errors
    ///
    /// Fails if `to` is flat.
    fn follows(&self, places: &Places) -> Result<Affine3A, ModifierError> {
        let place = |object: Option<Entity>| object.and_then(|object| places.get(object));
        let Some((from, to)) = place(self.from).zip(place(self.to)) else {
            return Ok(Affine3A::IDENTITY);
        };
        let follows = to.inverse() * from;
        match follows.is_finite() {
            true => Ok(follows),
            false => Err(ModifierError::new("the other object is flat")),
        }
    }

    /// The new texture coordinates of a corner.
    ///
    /// # Arguments
    ///
    /// * `uv` - The old ones.
    /// * `follows` - Where `from` is for `to`.
    fn warp(&self, uv: Vec2, follows: Affine3A) -> Vec2 {
        let [across, up] = [self.across, self.up].map(Axis::direction);
        let from_center = uv - self.center;
        let place = follows.transform_point3(across * from_center.x - up * from_center.y);
        let place = Vec2::new(place.dot(across), -place.dot(up));
        let turned = Vec2::from_angle(-self.angle).rotate(place * self.scale);
        turned + self.center + self.offset
    }
}
