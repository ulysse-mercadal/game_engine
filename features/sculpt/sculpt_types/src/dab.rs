use crate::SculptSurface;
use crate::grip::Hinge;
use crate::plane::SculptPlane;
use crate::symmetry::Side;
use glam::{Mat3, Vec3};

/// Where a brush touches the surface, in the space of the mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DabPlace {
    pub center: Vec3,
    pub radius: f32,
    /// How far the brush went since the last time that it touched the surface.
    pub motion: Vec3,
    /// How far it went since the start of the stroke.
    pub drag: Vec3,
    /// How far it turned around where it started, in radians, counterclockwise for who looks at the surface.
    pub turn: f32,
    /// Toward the eye of the user, with a length of 1. Zero if nobody looks.
    pub view: Vec3,
    /// How hard the user pushes the pen, from 0 to 1. 1 for a mouse.
    pub pressure: f32,
}

impl Default for DabPlace {
    fn default() -> Self {
        Self {
            center: Vec3::ZERO,
            radius: 0.0,
            motion: Vec3::ZERO,
            drag: Vec3::ZERO,
            turn: 0.0,
            view: Vec3::ZERO,
            pressure: 1.0,
        }
    }
}

impl DabPlace {
    /// The same on one side of a symmetry.
    ///
    /// # Arguments
    ///
    /// * `side` - The side.
    pub(crate) fn on(self, side: &Side) -> Self {
        let turn = side.turn;
        Self {
            center: turn * self.center + side.shift,
            radius: self.radius,
            motion: turn * self.motion,
            drag: turn * self.drag,
            turn: self.turn * turn.determinant().signum(),
            view: turn * self.view,
            pressure: self.pressure,
        }
    }
}

/// What a brush knows when it touches the surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dab {
    pub place: DabPlace,
    /// Where the surface looks below the brush, with a length of 1. Zero if that is nowhere. See [`SculptPlane`].
    pub normal: Vec3,
    /// Where the brush goes along the surface, with a length of 1. Any direction there while it does not move.
    pub ahead: Vec3,
    /// The middle of what is below the center of the brush.
    pub middle: Vec3,
    /// What the user chose, from 0 to 1. Below zero for the opposite effect.
    pub strength: f32,
    /// The part of what a whole stroke does that is for this time, as a brush touches each place several times.
    pub share: f32,
    /// What only this brush has, in the order that it chose.
    pub own: [f32; 2],
    /// 1 along the axes of the mesh where the surface can move, and 0 along those that are locked. What an effect gives
    /// is multiplied by it, so it is only for those that measure what is already done.
    pub free: Vec3,
    /// Goes from the directions of the side where the user is to those of this side of the symmetry. An effect that
    /// changes from place to place uses it to be the same on all of them.
    pub turn: Mat3,
}

impl Dab {
    /// How far a point is above the plane of the brush. Below zero if it is below it.
    ///
    /// # Arguments
    ///
    /// * `point` - The point.
    pub fn height(&self, point: Vec3) -> f32 {
        (point - self.middle).dot(self.normal)
    }

    /// The part of a direction that goes along the surface.
    ///
    /// # Arguments
    ///
    /// * `direction` - The direction.
    pub fn along(&self, direction: Vec3) -> Vec3 {
        direction - self.normal * direction.dot(self.normal)
    }

    /// How far the brush turned around where it started, counterclockwise for who looks from the tip of an axis. The one
    /// that is seen from the side goes toward the user, and the same way for all the sides of a symmetry.
    ///
    /// # Arguments
    ///
    /// * `axis` - The axis, with a length of 1.
    pub fn turn_around(&self, axis: Vec3) -> f32 {
        /// How far an axis has to go away from the user to be seen from behind, as the cosine of an angle.
        const BEHIND: f32 = -0.1;
        match axis.dot(self.place.view) < BEHIND {
            true => -self.place.turn,
            false => self.place.turn,
        }
    }

    /// What is on the left of the way of the brush, along the surface, with a length of 1.
    pub fn left(&self) -> Vec3 {
        self.normal.cross(self.ahead)
    }
}

/// Where a brush goes along the surface, with a length of 1. The other direction while it does not move, and zero if the
/// surface looks nowhere.
///
/// # Arguments
///
/// * `motion` - How far it just went.
/// * `normal` - Where the surface looks.
/// * `other` - Any direction.
pub(crate) fn way_along(motion: Vec3, normal: Vec3, other: Vec3) -> Vec3 {
    let along = |direction: Vec3| {
        let along = direction - normal * direction.dot(normal);
        along.normalize_or_zero()
    };
    let ways = [motion, other, normal.any_orthogonal_vector()].map(along);
    let known = ways.into_iter().find(|way| *way != Vec3::ZERO);
    known.filter(|_| normal != Vec3::ZERO).unwrap_or_default()
}

/// A vertex below a brush.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SculptSample {
    pub now: VertexShape,
    /// What it was at the start of the stroke. The same as now for a brush that does not ask for it.
    pub first: VertexShape,
    /// How strong the brush is there, from 0 to 1. What an effect gives is already made weaker by this, so it is only
    /// for those that are not in proportion.
    pub weight: f32,
    /// Which way the [texture](crate::SculptTexture) of the brush moves it, in place of the one of the brush: 1 for all
    /// that the brush can do. `None` if it does not say.
    pub relief: Option<Vec3>,
    /// The middle of the neighbors along the border between two groups of faces. `None` if the vertex is not on it, or for
    /// a brush that does not ask for it.
    pub along_groups: Option<Vec3>,
    /// Where the vertex should be. `None` if it is right, or for a stroke without a [goal](crate::SculptGoal).
    pub goal: Option<Vec3>,
    /// What the vertex turns around. Only for a brush with a [grip](crate::GripEffect).
    pub hinge: Hinge,
}

/// The mask at a vertex below a brush.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaskSample {
    /// How much the vertex is kept from being sculpted, from 0 to 1.
    pub now: f32,
    /// The mean of its neighbors.
    pub around: f32,
}

/// The surface at a vertex.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VertexShape {
    pub position: Vec3,
    /// Where the surface looks there.
    pub normal: Vec3,
    /// The middle of its neighbors. A vertex on a border only looks at those of the border, and a corner stays there.
    pub around: Vec3,
}

/// What is around the center of a brush: where it looks, then its middle. Where no vertex is that close, it is the face
/// below. `None` if nothing is there.
///
/// # Arguments
///
/// * `surface` - What is below the brush.
/// * `place` - Where the brush is.
/// * `plane` - How to look at it.
pub(crate) fn plane_of(
    surface: &SculptSurface,
    place: &DabPlace,
    plane: &SculptPlane,
) -> Option<[Vec3; 2]> {
    let vertices = surface.within(place.center, place.radius);
    let is_seen = |vertex: &u32| surface.normal(*vertex).dot(place.view) >= 0.0;
    let seen: Vec<_> = vertices.iter().copied().filter(is_seen).collect();
    let vertices = if seen.is_empty() { vertices } else { seen };
    let distance = |vertex: &u32| surface.position(*vertex).distance_squared(place.center);
    let nearest = vertices.iter().map(|it| (distance(it), *it));
    let Some((_, nearest)) = nearest.min_by(|a, b| a.0.total_cmp(&b.0)) else {
        let face = surface.nearest_face(place.center, place.radius)?;
        return Some([surface.face_normal(face), place.center]);
    };
    let mean = |share: f32, value: &dyn Fn(u32) -> Vec3| {
        let reach = (place.radius * share).powi(2);
        let near = vertices.iter().filter(|vertex| distance(vertex) <= reach);
        let nothing = (Vec3::ZERO, 0.0);
        let (sum, count) = near.fold(nothing, |(sum, count), it| (sum + value(*it), count + 1.0));
        if count > 0.0 {
            sum / count
        } else {
            value(nearest)
        }
    };
    let normal = mean(plane.normal_share, &|vertex| surface.normal(vertex));
    let middle = mean(plane.middle_share, &|vertex| surface.position(vertex));
    Some([normal.normalize_or_zero(), middle])
}
