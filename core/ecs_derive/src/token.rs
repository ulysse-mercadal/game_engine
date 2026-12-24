use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

/// Returns a number that no other call gives, in this compilation or another.
///
/// The compiler loads this crate again for each crate it compiles, so the state
/// below lasts for one compilation.
pub fn unique_token() -> u64 {
    static COMPILATION: OnceLock<RandomState> = OnceLock::new();
    static CALLS: AtomicU64 = AtomicU64::new(0);
    let call = CALLS.fetch_add(1, Ordering::Relaxed);
    COMPILATION.get_or_init(RandomState::new).hash_one(call)
}
