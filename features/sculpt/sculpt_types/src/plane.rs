use crate::dab::DabPlace;
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use glam::{Mat3, Vec3};

/// How a brush finds the plane that it pushes the surface to, and along which it does everything else.
#[derive(Reflect, Clone, Copy, Debug, PartialEq)]
#[reflect(Default)]
pub struct SculptPlane {
    /// Where it looks.
    pub facing: Facing,
    /// The part of the brush, from its center, that says where the surface looks, from 0 to 1.
    pub normal_share: f32,
    /// The part of the brush, from its center, that says where the middle of the surface is, from 0 to 1.
    pub middle_share: f32,
    /// How far above the surface the plane is, in radiuses of the brush.
    pub offset: f32,
    /// How much it stays the one of the time before, from 0 to 1.
    pub steadiness: f32,
    /// Whether it looks the same way during the whole stroke.
    pub keeps_normal: bool,
    /// Whether it stays at the same height during the whole stroke.
    pub keeps_middle: bool,
}

/// Where the plane of a brush looks.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum Facing {
    /// The same way as the surface.
    #[default]
    Surface,
    /// Toward the user.
    View,
    /// Along the X axis of the mesh.
    X,
    /// Along the Y axis of the mesh.
    Y,
    /// Along the Z axis of the mesh.
    Z,
}

impl SculptPlane {
    /// What most brushes need.
    pub const USUAL: Self = Self {
        facing: Facing::Surface,
        normal_share: 0.5,
        middle_share: 0.5,
        offset: 0.0,
        steadiness: 0.0,
        keeps_normal: false,
        keeps_middle: false,
    };
}

impl Default for SculptPlane {
    fn default() -> Self {
        Self::USUAL
    }
}

/// The plane of a brush during a stroke, on one side of the symmetry.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Planes {
    first: [Vec3; 2],
    last: [Vec3; 2],
}

impl SculptPlane {
    /// The plane for a time that the brush touches the surface: where it looks, then its middle.
    ///
    /// # Arguments
    ///
    /// * `below` - The one of the surface.
    /// * `place` - Where the brush is.
    /// * `turn` - How the side of the symmetry is turned.
    /// * `planes` - Those of the times before. It gets this one.
    pub(crate) fn follow(
        &self,
        below: [Vec3; 2],
        place: &DabPlace,
        turn: Mat3,
        planes: &mut Option<Planes>,
    ) -> [Vec3; 2] {
        let normal = match self.facing {
            Facing::Surface => below[0],
            Facing::View if place.view == Vec3::ZERO => below[0],
            Facing::View => place.view,
            Facing::X => turn.x_axis,
            Facing::Y => turn.y_axis,
            Facing::Z => turn.z_axis,
        };
        let new = [normal, below[1]];
        let Planes { first, last } = planes.unwrap_or(Planes {
            first: new,
            last: new,
        });
        let [normal, middle] = [0, 1].map(|part| new[part].lerp(last[part], self.steadiness));
        let normal = match self.keeps_normal {
            true => first[0],
            false => normal.normalize_or(new[0]),
        };
        let last = [normal, middle];
        *planes = Some(Planes { first, last });
        let middle = match self.keeps_middle {
            true => middle + first[0] * (first[1] - middle).dot(first[0]),
            false => middle,
        };
        [normal, middle + normal * self.offset * place.radius]
    }
}
