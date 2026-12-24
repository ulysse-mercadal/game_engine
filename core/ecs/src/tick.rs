use std::sync::atomic::{AtomicU64, Ordering};

/// Logical date of a change. Later changes always have a greater tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Tick(pub(crate) u64);

impl Tick {
    /// Before any change.
    pub const ZERO: Self = Self(0);
}

/// A date in the life of a world, to ask it later what changed since. By default, it is before
/// any change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moment {
    pub(crate) world: Option<WorldId>,
    pub(crate) tick: Tick,
}

/// No two worlds have the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WorldId(u64);

impl Default for WorldId {
    fn default() -> Self {
        static LAST: AtomicU64 = AtomicU64::new(0);
        Self(LAST.fetch_add(1, Ordering::Relaxed))
    }
}

/// Period observed by a query: changes made after `last_run` are new, and
/// writes are dated `this_run`.
#[derive(Clone, Copy, Debug)]
pub struct Ticks {
    pub last_run: Tick,
    pub this_run: Tick,
}
