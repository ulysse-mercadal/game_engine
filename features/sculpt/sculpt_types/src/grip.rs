use crate::SculptSurface;
use glam::Vec3;

/// Finds what a brush holds for a whole stroke in place of what is below it, for one that follows the shape of the surface.
/// The brush needs [`Reach::Start`](crate::Reach::Start).
pub type GripEffect = fn(&GripInput) -> Vec<Gripped>;

/// What a grip looks at, on one side of the symmetry.
#[derive(Clone, Copy)]
pub struct GripInput<'a> {
    pub surface: &'a SculptSurface,
    /// Where the brush touches the surface first.
    pub center: Vec3,
    pub radius: f32,
    /// See [`Dab::own`](crate::Dab::own).
    pub own: [f32; 2],
}

/// A vertex that a brush holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gripped {
    pub vertex: u32,
    /// Where it is between what the brush fully holds, at 0, and what it leaves, at 1. The falloff of the brush gives how
    /// strong it is there.
    pub distance: f32,
    pub hinge: Hinge,
}

/// What a vertex turns around, for a brush with a [grip](GripEffect).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hinge {
    pub center: Vec3,
    /// With a length of 1.
    pub axis: Vec3,
    /// Where the surface goes on from the center, with a length of 1.
    pub ahead: Vec3,
}
