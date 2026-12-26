use mesh_tools_types::random;
use sculpt_types::SculptInput;

/// A number from 0 to 1 that looks random.
///
/// # Arguments
///
/// * `element` - What it is for.
/// * `seed` - Another one gives other numbers.
pub fn chance(element: u32, seed: u32) -> f32 {
    (random(element, seed) >> 40) as f32 / (1 << 24) as f32
}

/// The group that the user points at.
///
/// # Arguments
///
/// * `input` - The mesh, with its groups.
///
/// # Errors
///
/// Fails if they point at nothing.
pub fn pointed(input: &SculptInput) -> Result<i32, &'static str> {
    input.pointed_group().ok_or("Point at a face first")
}
