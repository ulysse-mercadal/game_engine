use glam::{IVec3, Vec3};
use std::collections::HashMap;

/// Finds points that are at the same place, or almost.
#[derive(Clone, Debug)]
pub struct NearPoints {
    distance: f32,
    /// Points by the box of a grid where they are.
    boxes: HashMap<IVec3, Vec<(Vec3, u32)>>,
}

/// Boxes are larger than the distance, so that most points only have to look in one.
const BOX_SIZE: f32 = 8.0;
/// Further from the center than this many boxes, the step between two numbers is about as large
/// as a box.
const MOST_BOXES: f32 = (1 << 23) as f32;

impl NearPoints {
    /// Points are at the same place up to this `distance`.
    pub fn new(distance: f32) -> Self {
        Self {
            distance: distance.max(f32::MIN_POSITIVE),
            boxes: HashMap::new(),
        }
    }

    pub fn insert(&mut self, point: Vec3, index: u32) {
        let place = self.place(point);
        self.boxes.entry(place).or_default().push((point, index));
    }

    /// The closest of the points that were inserted, if one is near enough.
    pub fn find(&self, point: Vec3) -> Option<u32> {
        let low = self.place(point - self.distance);
        let high = self.place(point + self.distance);
        let boxes = (low.x..=high.x).flat_map(|x| {
            (low.y..=high.y).flat_map(move |y| (low.z..=high.z).map(move |z| IVec3::new(x, y, z)))
        });
        let points = boxes.filter_map(|place| self.boxes.get(&place)).flatten();
        let near = points.map(|(other, index)| (other.distance(point), *index));
        let near = near.filter(|(distance, _)| *distance <= self.distance);
        let closest = near.min_by(|a, b| a.0.total_cmp(&b.0));
        closest.map(|(_, index)| index)
    }

    /// The box where a point is.
    ///
    /// # Arguments
    ///
    /// * `point` - The point.
    fn place(&self, point: Vec3) -> IVec3 {
        let size = self.distance * BOX_SIZE;
        let along = |number: f32| match (number / size).floor() {
            place if place.abs() < MOST_BOXES => place as i32,
            // Two numbers are further from each other than the distance: each one has its box.
            _ if number < 0.0 => -(number.abs().to_bits() as i32),
            _ => number.to_bits() as i32,
        };
        IVec3::from_array(point.to_array().map(along))
    }
}
