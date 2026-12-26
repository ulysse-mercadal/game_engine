use crate::SculptSurface;
use glam::Vec3;

/// The part of a brush, from its center, that says where the surface looks below it.
const NORMAL_SHARE: f32 = 0.5;

/// Where a brush touches the surface, in the space of the mesh.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DabPlace {
    pub center: Vec3,
    pub radius: f32,
    /// How far the brush went since the last time that it touched the surface.
    pub motion: Vec3,
    /// How far it went since the start of the stroke.
    pub drag: Vec3,
    /// Toward the eye of the user. Zero if nobody looks.
    pub view: Vec3,
}

impl DabPlace {
    /// The same on the other side of some axes.
    ///
    /// # Arguments
    ///
    /// * `side` - 1 or -1 for each axis.
    pub fn mirrored(self, side: Vec3) -> Self {
        Self {
            center: self.center * side,
            radius: self.radius,
            motion: self.motion * side,
            drag: self.drag * side,
            view: self.view * side,
        }
    }
}

/// What a brush knows when it touches the surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dab {
    pub place: DabPlace,
    /// Where the surface looks below the brush, with a length of 1. Zero if that is nowhere.
    pub normal: Vec3,
    /// The middle of what is below the center of the brush.
    pub middle: Vec3,
    /// What the user chose, from 0 to 1. Below zero for the opposite effect.
    pub strength: f32,
    /// The part of what a whole stroke does that is for this time, as a brush touches each place several times.
    pub share: f32,
}

/// A vertex below a brush.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SculptSample {
    pub position: Vec3,
    /// Where the surface looks there.
    pub normal: Vec3,
    /// The middle of its neighbors. A vertex on a border only looks at those of the border, and a corner stays there.
    pub around: Vec3,
}

/// What is around the center of a brush: where it looks, then its middle.
///
/// # Arguments
///
/// * `surface` - What is below the brush.
/// * `place` - Where the brush is.
/// * `vertices` - Those below the brush.
pub(crate) fn plane_of(surface: &SculptSurface, place: &DabPlace, vertices: &[u32]) -> [Vec3; 2] {
    let reach = place.radius * NORMAL_SHARE;
    let is_near = |vertex: &&u32| surface.position(**vertex).distance(place.center) <= reach;
    let is_seen = |vertex: &&u32| surface.normal(**vertex).dot(place.view) >= 0.0;
    let sum = |vertices: &mut dyn Iterator<Item = &u32>| {
        vertices.fold(([Vec3::ZERO; 2], 0.0), |([normal, middle], count), it| {
            let normal = normal + surface.normal(*it);
            let middle = middle + surface.position(*it);
            ([normal, middle], count + 1.0)
        })
    };
    let near = sum(&mut vertices.iter().filter(is_near).filter(is_seen));
    let ([normal, middle], count) = match near.1 > 0.0 {
        true => near,
        false => sum(&mut vertices.iter()),
    };
    [normal.normalize_or_zero(), middle / f32::max(count, 1.0)]
}
