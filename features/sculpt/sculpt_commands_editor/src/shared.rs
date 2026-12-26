use sculpt_types::SculptInput;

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
