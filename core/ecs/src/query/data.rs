use super::layout::Layout;
use crate::access::Access;
use crate::entity::Entity;
use crate::tick::{Tick, Ticks};
use crate::world::World;
use std::ops::{Deref, DerefMut};

/// Something a query can fetch for an entity: `&T`, `&mut T`, `Entity`,
/// `Option<&T>`, a filter such as `With<T>`, or a tuple of those.
///
/// # Safety
/// `declare` must list every component that `fetch` reads or writes, `borrow`
/// must hold the matching guards, and `fetch` must return disjoint items for
/// different entities. `layout` must describe every component that is read, and
/// `fetch_aligned` must return the same item as `fetch`.
///
/// Queries rely on how the storages are laid out, so this trait can only be
/// implemented in this crate: `Layout` is not exported.
pub unsafe trait QueryData {
    type Guard<'w>;
    type Cursor: Copy;
    type Item<'q>;

    /// Whether this narrows the search to the entities of some component.
    const SELECTS_ENTITIES: bool;

    /// Adds what the query reads and writes to an access.
    ///
    /// # Arguments
    ///
    /// * `access` - Receives what the query needs.
    fn declare(access: &mut Access);

    /// Borrows the storages that the query needs.
    ///
    /// # Arguments
    ///
    /// * `world` - The world to query.
    ///
    /// # Panics
    ///
    /// Panics if one of the components is already borrowed in a way that conflicts, or
    /// changed since this code was compiled.
    fn borrow(world: &World) -> Self::Guard<'_>;

    /// Prepares the pointers that the iteration uses.
    ///
    /// # Arguments
    ///
    /// * `guard` - What holds the borrowed storages.
    /// * `ticks` - Since when a value counts as changed.
    fn cursor(guard: &mut Self::Guard<'_>, ticks: Ticks) -> Self::Cursor;

    /// How the storages are ordered relative to each other.
    ///
    /// # Arguments
    ///
    /// * `guard` - What holds the borrowed storages.
    fn layout(guard: &Self::Guard<'_>) -> Layout;

    /// Shortest list of entities that contains every match. Never repeats an entity.
    ///
    /// # Safety
    /// The guard behind `cursor` must be held for `'q`.
    ///
    /// # Arguments
    ///
    /// * `cursor` - Where the storages are.
    unsafe fn candidates<'q>(cursor: &Self::Cursor) -> Option<&'q [Entity]>;

    /// Returns `None` if the entity does not match.
    ///
    /// # Safety
    /// The guard behind `cursor` must be held for `'q`, and no other item for
    /// this entity may be alive unless `Self` is read-only.
    ///
    /// # Arguments
    ///
    /// * `cursor` - Where the storages are.
    /// * `entity` - The entity to look for.
    /// * `hint` - A likely row of the entity.
    unsafe fn fetch<'q>(
        cursor: &Self::Cursor,
        entity: Entity,
        hint: usize,
    ) -> Option<Self::Item<'q>>;

    /// Same as [`QueryData::fetch`], without any lookup.
    ///
    /// # Safety
    /// See `fetch`. `row` must also be below the `aligned_rows` of the layout, and
    /// belong to `entity`.
    ///
    /// # Arguments
    ///
    /// * `cursor` - Where the storages are.
    /// * `entity` - The entity to look for.
    /// * `row` - Row of the entity.
    unsafe fn fetch_aligned<'q>(
        cursor: &Self::Cursor,
        entity: Entity,
        row: usize,
    ) -> Option<Self::Item<'q>>;
}

/// Query data that never writes.
///
/// # Safety
/// `fetch` must only hand out shared access.
pub unsafe trait ReadOnlyQueryData: QueryData {}

/// Exclusive access to a component. Writing through it marks it as changed.
pub struct Mut<'a, T> {
    value: &'a mut T,
    changed: &'a mut Tick,
    this_run: Tick,
}

impl<'a, T> Mut<'a, T> {
    /// Watches a value, to mark it as changed when it is written.
    ///
    /// # Arguments
    ///
    /// * `value` - The value.
    /// * `changed` - When it last changed.
    /// * `this_run` - The moment to write there.
    pub(crate) fn new(value: &'a mut T, changed: &'a mut Tick, this_run: Tick) -> Self {
        Self {
            value,
            changed,
            this_run,
        }
    }

    /// Writes the value only if it differs, to avoid a needless change.
    ///
    /// # Arguments
    ///
    /// * `value` - The new value.
    pub fn set_if_neq(&mut self, value: T)
    where
        T: PartialEq,
    {
        if *self.value != value {
            **self = value;
        }
    }
}

impl<T> Deref for Mut<'_, T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        self.value
    }
}

impl<T> DerefMut for Mut<'_, T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
        *self.changed = self.this_run;
        self.value
    }
}

macro_rules! impl_tuple {
    ($($name:ident $position:tt),+) => {
        // SAFETY: every method forwards to each member, so their guarantees add up.
        unsafe impl<$($name: QueryData),+> QueryData for ($($name,)+) {
            type Guard<'w> = ($($name::Guard<'w>,)+);
            type Cursor = ($($name::Cursor,)+);
            type Item<'q> = ($($name::Item<'q>,)+);

            const SELECTS_ENTITIES: bool = $($name::SELECTS_ENTITIES)||+;

            fn declare(access: &mut Access) {
                $($name::declare(access);)+
            }

            fn borrow(world: &World) -> Self::Guard<'_> {
                ($($name::borrow(world),)+)
            }

            fn cursor(guard: &mut Self::Guard<'_>, ticks: Ticks) -> Self::Cursor {
                ($($name::cursor(&mut guard.$position, ticks),)+)
            }

            fn layout(guard: &Self::Guard<'_>) -> Layout {
                Layout::NEUTRAL$(.and($name::layout(&guard.$position)))+
            }

            #[inline]
            unsafe fn candidates<'q>(cursor: &Self::Cursor) -> Option<&'q [Entity]> {
                // SAFETY: guaranteed by the caller.
                let candidates = unsafe { [$($name::candidates(&cursor.$position)),+] };
                candidates.into_iter().flatten().min_by_key(|entities| entities.len())
            }

            #[inline]
            unsafe fn fetch<'q>(cursor: &Self::Cursor, entity: Entity, hint: usize) -> Option<Self::Item<'q>> {
                // SAFETY: guaranteed by the caller.
                unsafe { Some(($($name::fetch(&cursor.$position, entity, hint)?,)+)) }
            }

            #[inline]
            unsafe fn fetch_aligned<'q>(cursor: &Self::Cursor, entity: Entity, row: usize) -> Option<Self::Item<'q>> {
                // SAFETY: guaranteed by the caller.
                unsafe { Some(($($name::fetch_aligned(&cursor.$position, entity, row)?,)+)) }
            }
        }

        // SAFETY: a tuple of read-only members is read-only.
        unsafe impl<$($name: ReadOnlyQueryData),+> ReadOnlyQueryData for ($($name,)+) {}
    };
}

impl_tuple!(A 0);
impl_tuple!(A 0, B 1);
impl_tuple!(A 0, B 1, C 2);
impl_tuple!(A 0, B 1, C 2, D 3);
impl_tuple!(A 0, B 1, C 2, D 3, E 4);
impl_tuple!(A 0, B 1, C 2, D 3, E 4, F 5);
impl_tuple!(A 0, B 1, C 2, D 3, E 4, F 5, G 6);
impl_tuple!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7);
