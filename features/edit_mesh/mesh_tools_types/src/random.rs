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
