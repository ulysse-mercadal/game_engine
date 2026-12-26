use crate::SculptSurface;
use crate::dab::DabPlace;
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use glam::{IVec3, Mat3, Quat, Vec3};
use std::f32::consts::TAU;

/// Closer than this, two sides are the same one.
const SAME: f32 = 1e-4;

/// Where a brush also touches the surface when the user touches it somewhere, and which way it can move it. Everything
/// starts from the origin of the mesh and follows its axes.
#[derive(Reflect, Clone, Copy, Debug, PartialEq)]
#[reflect(Default)]
pub struct SculptSymmetry {
    /// Along which axes the other side is sculpted too.
    pub mirror: [bool; 3],
    /// Along which axes nothing moves.
    pub locked: [bool; 3],
    /// How many times the same is done around each axis, at the same angle from each other. 1 for only once, and 64 at most.
    pub copies: [u32; 3],
    /// Along which axes the same is done again and again, all along the mesh.
    pub repeated: [bool; 3],
    /// How far from each other it is then. Where the brush would cover itself, some times are left out. In a mesh that is
    /// very large next to it, only the closest ones are done.
    pub distance: Vec3,
}

/// One of the places that a symmetry gives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Side {
    /// Turns the brush around the origin, or puts it on the other side of it.
    pub turn: Mat3,
    /// How far it is then moved.
    pub shift: Vec3,
}

/// Tells the sides of a stroke from each other: the number of the turn, then how many times it is moved along each axis.
pub(crate) type SideKey = (usize, IVec3);

/// How many places a brush can touch at once when it repeats what it does.
const MOST_SIDES: f32 = 1000.0;

/// The smallest distance between two of them along an axis, in radiuses.
const CLOSEST: f32 = 0.5;

impl SculptSymmetry {
    /// How many times the same is done around an axis.
    pub const MOST_COPIES: u32 = 64;

    /// Only what the user touches.
    pub const NONE: Self = Self {
        mirror: [false; 3],
        locked: [false; 3],
        copies: [1; 3],
        repeated: [false; 3],
        distance: Vec3::ONE,
    };

    /// Every way to turn the brush, the one of the user first.
    pub(crate) fn turns(&self) -> Vec<Mat3> {
        let mut mirrored = vec![Mat3::IDENTITY];
        for axis in (0..3).filter(|axis| self.mirror[*axis]) {
            let mut sizes = Vec3::ONE;
            sizes[axis] = -1.0;
            let others = mirrored
                .iter()
                .map(|turn| Mat3::from_diagonal(sizes) * *turn);
            mirrored.extend(others.collect::<Vec<_>>());
        }
        let around = Vec3::AXES
            .into_iter()
            .zip(self.copies.map(|it| it.min(Self::MOST_COPIES)));
        let around = around.flat_map(|(axis, count)| {
            let angles = (1..count).map(move |copy| copy as f32 / count as f32 * TAU);
            angles.map(move |angle| Mat3::from_quat(Quat::from_axis_angle(axis, angle)))
        });
        let around: Vec<_> = [Mat3::IDENTITY].into_iter().chain(around).collect();
        let mut turns: Vec<Mat3> = Vec::new();
        for turn in &mirrored {
            for around in &around {
                let turn = *around * *turn;
                if !turns.iter().any(|other| other.abs_diff_eq(turn, SAME)) {
                    turns.push(turn);
                }
            }
        }
        turns
    }

    /// The sides where a brush can touch a mesh.
    ///
    /// # Arguments
    ///
    /// * `turns` - See [`turns`](Self::turns).
    /// * `place` - Where the brush is.
    /// * `limits` - The lowest and the highest corner of the mesh.
    pub(crate) fn sides(
        &self,
        turns: &[Mat3],
        place: &DabPlace,
        limits: [Vec3; 2],
    ) -> Vec<(SideKey, Side)> {
        let axes = self.repeated.iter().filter(|it| **it).count();
        let each = MOST_SIDES / turns.len().max(1) as f32;
        let most = ((each.powf(1.0 / axes.max(1) as f32) - 1.0) / 2.0).max(0.0);
        let distance = Vec3::from([0, 1, 2].map(|axis| {
            let wanted = self.distance[axis];
            let is_used = self.repeated[axis] && wanted > 0.0;
            let times = (place.radius * CLOSEST / wanted).ceil().max(1.0);
            if is_used { wanted * times } else { 0.0 }
        }));
        let mut sides = Vec::new();
        for (index, turn) in turns.iter().enumerate() {
            let center = *turn * place.center;
            let ranges = [0, 1, 2].map(|axis| {
                let distance = distance[axis];
                if distance == 0.0 {
                    return 0..=0;
                }
                let [low, high] = limits.map(|limit| (limit - center)[axis] / distance);
                let radius = place.radius / distance;
                let low = (low - radius).ceil().max(-most.floor());
                let high = (high + radius).floor().min(most.floor());
                (low as i32)..=(high as i32)
            });
            let [across, up, deep] = ranges;
            for x in across {
                for y in up.clone() {
                    sides.extend(deep.clone().map(|z| {
                        let times = IVec3::new(x, y, z);
                        let shift = times.as_vec3() * distance;
                        ((index, times), Side { turn: *turn, shift })
                    }));
                }
            }
        }
        sides
    }

    /// Where a brush also touches a surface, for the user to see it.
    ///
    /// # Arguments
    ///
    /// * `surface` - The surface.
    /// * `place` - Where the user holds the brush.
    pub fn others(&self, surface: &SculptSurface, place: &DabPlace) -> Vec<Vec3> {
        let sides = self
            .sides(&self.turns(), place, surface.limits())
            .into_iter();
        let others = sides.filter(|(key, _)| *key != (0, IVec3::ZERO));
        others.map(|(_, side)| place.on(&side).center).collect()
    }

    /// What a move is multiplied by: 1 along the axes where the surface can move, and 0 along those that are locked.
    pub(crate) fn free(&self) -> Vec3 {
        Vec3::select(self.locked.into(), Vec3::ZERO, Vec3::ONE)
    }
}

impl Default for SculptSymmetry {
    fn default() -> Self {
        Self::NONE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirrors_and_copies_go_together() {
        let count = |mirror: [bool; 3], copies: [u32; 3]| {
            let symmetry = SculptSymmetry {
                mirror,
                copies,
                ..SculptSymmetry::NONE
            };
            symmetry.turns().len()
        };
        let x = [true, false, false];
        assert_eq!(count([false; 3], [1; 3]), 1);
        assert_eq!(count([true; 3], [1; 3]), 8);
        assert_eq!(count([false; 3], [1, 6, 1]), 6);
        assert_eq!(count(x, [1, 5, 1]), 10);
        assert_eq!(count([true, false, true], [1, 2, 1]), 4);
    }

    #[test]
    fn what_is_repeated_covers_the_mesh() {
        let symmetry = SculptSymmetry {
            repeated: [true, false, true],
            distance: Vec3::new(2.0, 1.0, 0.0),
            ..SculptSymmetry::NONE
        };
        let place = DabPlace {
            center: Vec3::new(3.0, 9.0, 0.0),
            radius: 0.5,
            ..DabPlace::default()
        };
        let limits = [Vec3::ZERO, Vec3::splat(5.4)];
        let sides = symmetry.sides(&symmetry.turns(), &place, limits);
        let shifts: Vec<_> = sides.iter().map(|(_, side)| side.shift.x).collect();
        assert_eq!(shifts, [-2.0, 0.0, 2.0]);
    }

    /// However small the distance is, a brush does not touch the same place hundreds of times.
    #[test]
    fn what_is_repeated_has_a_limit() {
        let place = DabPlace {
            radius: 1.0,
            ..DabPlace::default()
        };
        let count = |repeated: [bool; 3], distance: f32, size: f32| {
            let symmetry = SculptSymmetry {
                repeated,
                distance: Vec3::splat(distance),
                ..SculptSymmetry::NONE
            };
            let limits = [Vec3::splat(-size), Vec3::splat(size)];
            symmetry.sides(&symmetry.turns(), &place, limits).len()
        };
        let x = [true, false, false];
        assert_eq!(count(x, 1e-3, 2.0), 13);
        assert_eq!(count(x, 1.0, 100.0), 203);
        assert_eq!(count(x, 1.0, 1e9), 999);
        assert_eq!(count([true; 3], 1e-3, 1e9), 729);
        assert_eq!(count([true; 3], 0.0, 1.0), 1);
    }
}
