use std::fmt::{Debug, Write};

/// A number that is the same for equal values, to compare them without keeping them.
/// Scenes contain it, so it is the same on every computer.
///
/// # Arguments
///
/// * `value` - The value.
pub fn digest(value: &impl Debug) -> u64 {
    let mut hash = Fnv(0xcbf2_9ce4_8422_2325);
    write!(hash, "{value:?}").expect("it only counts");
    hash.0
}

/// The FNV-1a hash.
struct Fnv(u64);

impl Write for Fnv {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        for byte in text.bytes() {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::digest;

    #[test]
    fn a_digest_never_changes() {
        assert_eq!(digest(&1), 0xaf63_ac4c_8601_9afc);
        assert_ne!(digest(&"a"), digest(&"b"));
    }
}
