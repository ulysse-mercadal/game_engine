use crate::pivot::middle_of;
use glam::{Affine3A, Vec3};
use mesh_tools_types::in_parallel;

/// Moves, turns and resizes a sculpture, or what is free of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SculptTransform {
    /// Where a place of the mesh goes.
    pub change: Affine3A,
    /// What is on the same side of the mesh as this point goes there. The other sides do the same, seen in a mirror.
    pub pivot: Vec3,
    /// Along which axes there is another side.
    pub mirror: [bool; 3],
}

impl SculptTransform {
    /// Where each vertex goes. Those that would be nowhere stay where they are.
    ///
    /// # Arguments
    ///
    /// * `places` - Where each one is.
    /// * `free` - How much each one can move, from 0 to 1.
    pub fn places(&self, places: &[Vec3], free: &[f32]) -> Vec<Vec3> {
        let middle = middle_of(places);
        let sides = self.sides();
        in_parallel(places.len(), |vertex| {
            let place = places[vertex];
            let goal = self.goal(place, &sides, middle);
            let new = place + (goal - place) * free[vertex];
            if new.is_finite() { new } else { place }
        })
    }

    /// The signs that put each side of the mesh on the one that follows the change.
    fn sides(&self) -> Vec<Vec3> {
        let mut sides = vec![Vec3::ONE];
        for axis in (0..3).filter(|axis| self.mirror[*axis]) {
            let mut signs = Vec3::ONE;
            signs[axis] = -1.0;
            let others: Vec<_> = sides.iter().map(|side| *side * signs).collect();
            sides.extend(others);
        }
        sides
    }

    /// Where a place goes. Between two sides, it follows both, for them not to come apart.
    ///
    /// # Arguments
    ///
    /// * `place` - The place.
    /// * `sides` - See [`sides`](Self::sides).
    /// * `middle` - How close to the middle it is between them.
    fn goal(&self, place: Vec3, sides: &[Vec3], middle: f32) -> Vec3 {
        let is_of = |side: &&Vec3| {
            (0..3).filter(|axis| self.mirror[*axis]).all(|axis| {
                let is_same = (place[axis] < 0.0) == (self.pivot[axis] < -middle);
                place[axis].abs() <= middle || is_same == (side[axis] > 0.0)
            })
        };
        let goals = sides.iter().filter(is_of).map(|side| {
            let goal = self.change.transform_point3(place * *side);
            goal * *side
        });
        let (sum, count) = goals.fold((Vec3::ZERO, 0.0), |(sum, count), goal| {
            (sum + goal, count + 1.0)
        });
        sum / count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_other_side_does_the_same_in_a_mirror() {
        let transform = SculptTransform {
            change: Affine3A::from_translation(Vec3::new(1.0, 2.0, 0.0)),
            pivot: Vec3::X,
            mirror: [true, false, false],
        };
        let places = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::X];
        let moved = transform.places(&places, &[1.0, 1.0, 1.0, 0.5]);
        let goals = [
            Vec3::new(2.0, 2.0, 0.0),
            Vec3::new(-2.0, 2.0, 0.0),
            Vec3::new(0.0, 2.0, 1.0),
            Vec3::new(1.5, 1.0, 0.0),
        ];
        assert_eq!(moved, goals);
        let other = SculptTransform {
            pivot: Vec3::NEG_X,
            ..transform
        };
        assert_eq!(other.places(&places, &[1.0; 4])[1], Vec3::Y * 2.0);
        let almost_in_the_middle = SculptTransform {
            pivot: Vec3::NEG_X * 1e-7,
            ..transform
        };
        assert_eq!(almost_in_the_middle.places(&places, &[1.0; 4])[0], goals[0]);
    }

    #[test]
    fn a_vertex_stays_where_it_is_rather_than_nowhere() {
        let transform = SculptTransform {
            change: Affine3A::from_scale(Vec3::splat(f32::INFINITY)),
            pivot: Vec3::ZERO,
            mirror: [false; 3],
        };
        assert_eq!(transform.places(&[Vec3::ONE], &[1.0]), [Vec3::ONE]);
    }
}
