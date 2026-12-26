use glam::{Vec2, Vec3};
use std::f32::consts::TAU;

/// A number that looks random, always the same for the same element.
///
/// # Arguments
///
/// * `element` - The element.
/// * `seed` - Another one gives other numbers.
pub fn random(element: u32, seed: u32) -> u64 {
    let start = u64::from(seed) << 32 | u64::from(element);
    let mixed = start.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mixed = (mixed ^ mixed >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let mixed = (mixed ^ mixed >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
    mixed ^ mixed >> 31
}

/// The same, from 0 to 1.
///
/// # Arguments
///
/// * `element` - The element.
/// * `seed` - Another one gives other numbers.
pub fn random_part(element: u32, seed: u32) -> f32 {
    (random(element, seed) >> 40) as f32 / (1_u32 << 24) as f32
}

/// A direction that looks random, always the same for the same element. No direction is more common.
///
/// # Arguments
///
/// * `element` - The element.
/// * `seeds` - Those of its two numbers.
pub fn random_direction(element: u32, seeds: [u32; 2]) -> Vec3 {
    let [height, turn] = seeds.map(|seed| random_part(element, seed));
    let height = height * 2.0 - 1.0;
    let side = Vec2::from_angle(turn * TAU) * (1.0 - height * height).max(0.0).sqrt();
    Vec3::new(side.x, side.y, height)
}

/// A smooth number that looks random, from 0 to 1, always the same at the same place. It changes over a length
/// of 1.
///
/// # Arguments
///
/// * `place` - The place.
pub fn random_bumps(place: Vec3) -> f32 {
    let low = place.floor();
    let share = place - low;
    let share = share * share * (3.0 - 2.0 * share);
    let corners = (0..8_u32).map(|corner| {
        let step = [0, 1, 2].map(|axis| (corner >> axis & 1) as f32);
        let step = Vec3::from(step);
        let [x, y, z] = (low + step).as_ivec3().to_array().map(|it| it as u32);
        let near = share * step + (1.0 - share) * (1.0 - step);
        random_part(x, y.wrapping_mul(7919) ^ z.wrapping_mul(104_729)) * near.element_product()
    });
    corners.sum()
}
