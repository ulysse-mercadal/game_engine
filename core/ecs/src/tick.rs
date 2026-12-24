/// Logical date of a change. Later changes always have a greater tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Tick(pub(crate) u64);

impl Tick {
    /// Before any change.
    pub const ZERO: Self = Self(0);
}

/// Period observed by a query: changes made after `last_run` are new, and
/// writes are dated `this_run`.
#[derive(Clone, Copy, Debug)]
pub struct Ticks {
    pub last_run: Tick,
    pub this_run: Tick,
}
