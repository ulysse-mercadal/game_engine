use sculpt_types::SculptInput;

/// What to say when a command needs a face and the user points at none.
pub const NO_FACE: &str = "Point at a face first";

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
    input.pointed_group().ok_or(NO_FACE)
}
