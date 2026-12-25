//! What Windows keeps of a program that crashes.

// SAFETY: this is how Windows declares it, and it takes any value.
unsafe extern "system" {
    safe fn SetErrorMode(mode: u32) -> u32;
}

/// Lets Windows save the memory of this program if it crashes. The CI and CMake turn that off for
/// the programs that they start.
pub fn keep() {
    SetErrorMode(0);
}
