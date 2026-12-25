//! Patterns that look like chance, but are always the same at the same place.

use glam::{IVec3, Vec3};

/// The corners of a cell of the grid.
const CORNERS: [IVec3; 8] = [
    IVec3::new(0, 0, 0),
    IVec3::new(1, 0, 0),
    IVec3::new(0, 1, 0),
    IVec3::new(1, 1, 0),
    IVec3::new(0, 0, 1),
    IVec3::new(1, 0, 1),
    IVec3::new(0, 1, 1),
    IVec3::new(1, 1, 1),
];

/// Soft shapes with a size of about 1, from 0 to 1.
///
/// # Arguments
///
/// * `place` - Where to look.
/// * `layers` - How many times the same is added, each time twice smaller and weaker.
/// * `seed` - Chooses one of the patterns.
pub fn clouds(place: Vec3, layers: u32, seed: u32) -> f32 {
    let (mut sum, mut total, mut strength, mut scale) = (0.0, 0.0, 1.0, 1.0);
    for layer in 0..=layers {
        sum += slopes(place * scale, seed.wrapping_add(layer)) * strength;
        total += strength;
        strength *= 0.5;
        scale *= 2.0;
    }
    (0.5 + sum / total).clamp(0.0, 1.0)
}

/// How close the nearest of some scattered points is: 1 on the point, and 0 far from it.
///
/// # Arguments
///
/// * `place` - Where to look.
/// * `seed` - Chooses one of the patterns.
pub fn cells(place: Vec3, seed: u32) -> f32 {
    let cell = place.floor().as_ivec3();
    let around = (0..27).map(|index| IVec3::new(index % 3, index / 3 % 3, index / 9) - 1);
    let distances = around.map(|offset| {
        let other = cell.wrapping_add(offset);
        let point = Vec3::from_array([0, 1, 2].map(|axis| chance(other, seed ^ axis << 30)));
        (offset.as_vec3() + point).distance(place - place.floor())
    });
    let nearest = distances.fold(f32::INFINITY, f32::min);
    (1.0 - nearest).max(0.0)
}

/// Goes up and down around 0, at most to 0.5.
///
/// # Arguments
///
/// * `place` - Where to look.
/// * `seed` - Chooses one of the patterns.
fn slopes(place: Vec3, seed: u32) -> f32 {
    let cell = place.floor().as_ivec3();
    let inside = place - place.floor();
    let eased = inside * inside * inside * (inside * (inside * 6.0 - 15.0) + 10.0);
    let corners = CORNERS.iter().map(|corner| {
        let from_corner = inside - corner.as_vec3();
        let part = Vec3::select(corner.cmpeq(IVec3::ONE), eased, 1.0 - eased);
        slope(cell.wrapping_add(*corner), seed).dot(from_corner) * part.element_product()
    });
    corners.sum::<f32>().clamp(-0.5, 0.5)
}

/// A direction for each corner of the grid.
///
/// # Arguments
///
/// * `corner` - The corner.
/// * `seed` - Chooses one of the patterns.
fn slope(corner: IVec3, seed: u32) -> Vec3 {
    let height = chance(corner, seed) * 2.0 - 1.0;
    let turn = chance(corner, !seed) * std::f32::consts::TAU;
    let across = (1.0 - height * height).max(0.0).sqrt();
    Vec3::new(across * turn.cos(), height, across * turn.sin())
}

/// A number from 0 to 1 that seems to have no link with those next to it.
///
/// # Arguments
///
/// * `corner` - A corner of the grid.
/// * `seed` - Chooses one of the patterns.
fn chance(corner: IVec3, seed: u32) -> f32 {
    let [x, y, z] = corner.as_uvec3().to_array();
    let mix = |hash: u32, value: u32| {
        let hash = (hash ^ value).wrapping_mul(0x9e37_79b1);
        hash ^ hash >> 15
    };
    let hash = [x, y, z, 0x5bd1_e995].into_iter().fold(seed, mix);
    (hash >> 8) as f32 / (1 << 24) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Places all around the origin, close to each other.
    fn places() -> impl Iterator<Item = Vec3> {
        (0..8000).map(|index| {
            let place = IVec3::new(index % 20, index / 20 % 20, index / 400);
            (place.as_vec3() - 10.0) * 0.137
        })
    }

    #[test]
    fn patterns_are_smooth_and_use_most_of_their_range() {
        let clouds: fn(Vec3) -> f32 = |place| super::clouds(place, 0, 3);
        let cells: fn(Vec3) -> f32 = |place| super::cells(place, 3);
        for pattern in [clouds, cells] {
            let values: Vec<_> = places().map(pattern).collect();
            assert!(values.iter().all(|value| (0.0..=1.0).contains(value)));
            let lowest = values.iter().copied().fold(1.0, f32::min);
            let highest = values.iter().copied().fold(0.0, f32::max);
            assert!(lowest < 0.3 && highest > 0.7, "{lowest} to {highest}");
            let jumps = places().map(|it| (pattern(it) - pattern(it + Vec3::X * 1e-3)).abs());
            assert!(jumps.fold(0.0, f32::max) < 1e-2);
        }
    }

    #[test]
    fn far_places_have_a_value_too() {
        let place = Vec3::new(1e12, -3e10, 0.5);
        assert!((0.0..=1.0).contains(&clouds(place, 8, 1)));
        assert!((0.0..=1.0).contains(&cells(place, 1)));
    }

    #[test]
    fn a_seed_gives_another_pattern() {
        let place = Vec3::new(0.3, 1.7, -2.4);
        assert_eq!(clouds(place, 2, 1), clouds(place, 2, 1));
        assert_ne!(clouds(place, 2, 1), clouds(place, 2, 2));
        assert_ne!(cells(place, 1), cells(place, 2));
    }
}
