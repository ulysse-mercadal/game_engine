use super::maker::{Maker, Side};
use super::{bend, curve};
use glam::Vec3;

/// The surface that replaces a vertex where several round edges meet.
pub(super) struct Dome {
    /// The points of each curve around it.
    sides: Vec<Vec<Vec3>>,
    middles: Vec<Vec3>,
    /// Of the sphere, when it is one.
    origin: Vec3,
    pub center: Vec3,
    /// How much the lines from the middles to the center turn.
    angle: f32,
}

impl Dome {
    /// The surface for one vertex. For three edges with right angles and the round
    /// profile, it is a part of a sphere.
    ///
    ///
    /// The middle of a curve is at some part of the way from its origin to its corner.
    /// The part for the center of the same curve in three dimensions follows from it,
    /// and places the center between the origin and the vertex.
    ///
    /// # Arguments
    ///
    /// * `maker` - What makes the new mesh.
    /// * `vertex` - The vertex of the old mesh that it replaces.
    /// * `sides` - The curves around it, in the order of a face.
    pub fn new(maker: &Maker, vertex: u32, sides: &[Side]) -> Self {
        let profile = maker.plan.bevel.profile;
        let place = |vertex: &u32| maker.builder.position(*vertex);
        let points: Vec<Vec<_>> = sides
            .iter()
            .map(|side| side.arc.iter().map(place).collect())
            .collect();
        let corners = sides.iter().map(|side| side.corner.unwrap_or_default());
        let ends = points
            .iter()
            .map(|points| (points[0], points[points.len() - 1]));
        let middles = ends.clone().zip(corners.clone());
        let middles = middles.map(|((a, b), corner)| curve(a, b, corner, 0.5, profile));
        let middles = middles.collect();
        let origins = ends.zip(corners).map(|((a, b), corner)| a + b - corner);
        let origin = origins.sum::<Vec3>() / sides.len() as f32;
        let bend = bend(std::f32::consts::FRAC_1_SQRT_2, profile);
        let bend = bend.powf(3.0_f32.log2());
        let at = maker.plan.mesh.position(vertex);
        let roundness = ((profile - 0.25) / 0.25).clamp(0.0, 1.0);
        Self {
            sides: points,
            middles,
            origin,
            center: origin.lerp(at, bend),
            angle: (2.0_f32 / 3.0).sqrt().acos() * roundness,
        }
    }

    /// Where one vertex of a grid is. It fills the space between four lines: two halves
    /// of curves, and those that go from their middles to the center.
    ///
    /// # Arguments
    ///
    /// * `maker` - What makes the new mesh.
    /// * `index` - The curve that has the grid.
    /// * `along` - How many steps to go along this curve.
    /// * `away` - How many steps to go along the curve before, back from its end.
    pub fn place(&self, maker: &Maker, index: usize, along: usize, away: usize) -> Vec3 {
        let (side, last) = (&self.sides[index], maker.segments);
        let before = (index + self.sides.len() - 1) % self.sides.len();
        let [s, t] = [along, away].map(|step| step as f32 * 2.0 / last as f32);
        let near = side[along];
        let left = self.sides[before][last - away];
        let right = self.inward(self.middles[index], t);
        let far = self.inward(self.middles[before], s);
        let corners = side[0]
            .lerp(self.middles[index], s)
            .lerp(self.middles[before].lerp(self.center, s), t);
        near.lerp(far, t) + left.lerp(right, s) - corners
    }

    /// A point between the middle of a curve and the center.
    ///
    /// # Arguments
    ///
    /// * `middle` - The middle of the curve.
    /// * `part` - How far to go, 0 at the middle and 1 at the center.
    fn inward(&self, middle: Vec3, part: f32) -> Vec3 {
        if self.angle < 1e-3 {
            return middle.lerp(self.center, part);
        }
        let weight = |part: f32| (part * self.angle).sin() / self.angle.sin();
        let (middle, center) = (middle - self.origin, self.center - self.origin);
        self.origin + middle * weight(1.0 - part) + center * weight(part)
    }
}
