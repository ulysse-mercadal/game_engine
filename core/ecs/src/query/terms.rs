use super::data::{Mut, QueryData, ReadOnlyQueryData};
use super::layout::Layout;
use crate::access::Access;
use crate::component::Component;
use crate::entity::Entity;
use crate::storage::{Column, ColumnPtr};
use crate::tick::{Tick, Ticks};
use crate::world::World;
use atomic_refcell::{AtomicRef, AtomicRefMut};
use std::marker::PhantomData;

type ReadGuard<'w, T> = Option<AtomicRef<'w, Column<T>>>;
type WriteGuard<'w, T> = Option<AtomicRefMut<'w, Column<T>>>;

/// Cursor on one component. The column is `None` while it is not registered,
/// in which case no entity has it.
pub struct Fetch<T> {
    column: Option<ColumnPtr<T>>,
    ticks: Ticks,
}

impl<T> Clone for Fetch<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Fetch<T> {}

impl<T: Component> Fetch<T> {
    /// Prepares to read a storage.
    ///
    /// # Arguments
    ///
    /// * `guard` - What holds the borrowed storage.
    /// * `ticks` - Since when a value counts as changed.
    fn read(guard: &ReadGuard<'_, T>, ticks: Ticks) -> Self {
        let column = guard.as_ref().map(|column| column.as_read_ptr());
        Self { column, ticks }
    }

    /// Prepares to change a storage.
    ///
    /// # Arguments
    ///
    /// * `guard` - What holds the borrowed storage.
    /// * `ticks` - Since when a value counts as changed.
    fn write(guard: &mut WriteGuard<'_, T>, ticks: Ticks) -> Self {
        let column = guard.as_mut().map(|column| column.as_ptr());
        Self { column, ticks }
    }

    /// # Safety
    /// The guard must be held for `'q`.
    #[inline]
    unsafe fn entities<'q>(&self) -> &'q [Entity] {
        match &self.column {
            // SAFETY: guaranteed by the caller.
            Some(column) => unsafe { column.entities() },
            None => &[],
        }
    }

    /// Finds the row of an entity. `None` if it is not there, or hidden from queries.
    ///
    /// # Safety
    /// The guard must be held.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity to look for.
    /// * `hint` - A likely row of the entity.
    #[inline]
    unsafe fn locate(&self, entity: Entity, hint: usize) -> Option<(&ColumnPtr<T>, usize)> {
        let column = self.column.as_ref()?;
        // SAFETY: guaranteed by the caller.
        let row = unsafe { column.visible_row(entity, hint)? };
        Some((column, row))
    }

    /// # Safety
    /// The column must exist, which is the case if the layout has aligned rows.
    #[inline]
    unsafe fn aligned_column(&self) -> &ColumnPtr<T> {
        debug_assert!(self.column.is_some());
        // SAFETY: guaranteed by the caller.
        unsafe { self.column.as_ref().unwrap_unchecked() }
    }
}

/// Matches entities that have `T`, without reading it.
pub struct With<T>(PhantomData<T>);

/// Matches entities that do not have `T`, or have it disabled.
pub struct Without<T>(PhantomData<T>);

/// Matches entities whose `T` was attached or enabled since the last run.
pub struct Added<T>(PhantomData<T>);

/// Matches entities whose `T` was attached, enabled or written since the last run.
///
/// This reads `T`, so it cannot be combined with `&mut T` in the same query.
pub struct Changed<T>(PhantomData<T>);

/// Implements the parts shared by every term that only reads a component.
macro_rules! read_term {
    () => {
        type Guard<'w> = ReadGuard<'w, T>;
        type Cursor = Fetch<T>;

        fn declare(access: &mut Access) {
            access.read_component::<T>();
        }

        fn borrow(world: &World) -> Self::Guard<'_> {
            world.components.borrow::<T>()
        }

        fn cursor(guard: &mut Self::Guard<'_>, ticks: Ticks) -> Self::Cursor {
            Fetch::read(guard, ticks)
        }
    };
}

/// Limits the search to the entities of the component.
macro_rules! selects_entities {
    () => {
        const SELECTS_ENTITIES: bool = true;

        fn layout(guard: &Self::Guard<'_>) -> Layout {
            Layout::of_column(guard.as_deref())
        }

        #[inline]
        unsafe fn candidates<'q>(cursor: &Self::Cursor) -> Option<&'q [Entity]> {
            // SAFETY: guaranteed by the caller.
            Some(unsafe { cursor.entities() })
        }
    };
}

/// Leaves the choice of the entities to the other terms.
macro_rules! selects_nothing {
    () => {
        const SELECTS_ENTITIES: bool = false;

        #[inline]
        unsafe fn candidates<'q>(_cursor: &Self::Cursor) -> Option<&'q [Entity]> {
            None
        }
    };
}

// SAFETY: declares and guards a read of `T`, and only hands out `&T`.
unsafe impl<T: Component> QueryData for &T {
    type Item<'q> = &'q T;

    read_term!();
    selects_entities!();

    #[inline]
    unsafe fn fetch<'q>(cursor: &Fetch<T>, entity: Entity, hint: usize) -> Option<Self::Item<'q>> {
        // SAFETY: guaranteed by the caller.
        unsafe {
            let (column, row) = cursor.locate(entity, hint)?;
            Some(column.value(row))
        }
    }

    #[inline]
    unsafe fn fetch_aligned<'q>(
        cursor: &Fetch<T>,
        _entity: Entity,
        row: usize,
    ) -> Option<Self::Item<'q>> {
        // SAFETY: guaranteed by the caller.
        Some(unsafe { cursor.aligned_column().value(row) })
    }
}

// SAFETY: only hands out `&T`.
unsafe impl<T: Component> ReadOnlyQueryData for &T {}

// SAFETY: declares and guards a write of `T`. An entity has a single row, so
// different entities give disjoint references.
unsafe impl<T: Component> QueryData for &mut T {
    type Guard<'w> = WriteGuard<'w, T>;
    type Cursor = Fetch<T>;
    type Item<'q> = Mut<'q, T>;

    selects_entities!();

    fn declare(access: &mut Access) {
        access.write_component::<T>();
    }

    fn borrow(world: &World) -> Self::Guard<'_> {
        const {
            assert!(
                T::RELATION.is_none(),
                "insert a relation again to change it"
            )
        };
        world.components.borrow_mut::<T>()
    }

    fn cursor(guard: &mut Self::Guard<'_>, ticks: Ticks) -> Self::Cursor {
        Fetch::write(guard, ticks)
    }

    #[inline]
    unsafe fn fetch<'q>(cursor: &Fetch<T>, entity: Entity, hint: usize) -> Option<Self::Item<'q>> {
        // SAFETY: guaranteed by the caller, and the cursor comes from an
        // exclusive guard.
        unsafe {
            let (column, row) = cursor.locate(entity, hint)?;
            let (value, changed) = column.value_mut(row);
            Some(Mut::new(value, changed, cursor.ticks.this_run))
        }
    }

    #[inline]
    unsafe fn fetch_aligned<'q>(
        cursor: &Fetch<T>,
        _entity: Entity,
        row: usize,
    ) -> Option<Self::Item<'q>> {
        // SAFETY: guaranteed by the caller, see `fetch`.
        let (value, changed) = unsafe { cursor.aligned_column().value_mut(row) };
        Some(Mut::new(value, changed, cursor.ticks.this_run))
    }
}

// SAFETY: forwards to `D`, and `None` accesses nothing.
unsafe impl<D: QueryData> QueryData for Option<D> {
    type Guard<'w> = D::Guard<'w>;
    type Cursor = D::Cursor;
    type Item<'q> = Option<D::Item<'q>>;

    selects_nothing!();

    fn declare(access: &mut Access) {
        D::declare(access);
    }

    fn borrow(world: &World) -> Self::Guard<'_> {
        D::borrow(world)
    }

    fn cursor(guard: &mut Self::Guard<'_>, ticks: Ticks) -> Self::Cursor {
        D::cursor(guard, ticks)
    }

    #[inline]
    unsafe fn fetch<'q>(cursor: &D::Cursor, entity: Entity, hint: usize) -> Option<Self::Item<'q>> {
        // SAFETY: guaranteed by the caller.
        Some(unsafe { D::fetch(cursor, entity, hint) })
    }

    fn layout(guard: &Self::Guard<'_>) -> Layout {
        D::layout(guard).optional()
    }

    #[inline]
    unsafe fn fetch_aligned<'q>(
        cursor: &D::Cursor,
        entity: Entity,
        row: usize,
    ) -> Option<Self::Item<'q>> {
        // SAFETY: guaranteed by the caller.
        Some(unsafe { D::fetch_aligned(cursor, entity, row) })
    }
}

// SAFETY: forwards to read-only data.
unsafe impl<D: ReadOnlyQueryData> ReadOnlyQueryData for Option<D> {}

// SAFETY: accesses no component.
unsafe impl QueryData for Entity {
    type Guard<'w> = ();
    type Cursor = ();
    type Item<'q> = Entity;

    selects_nothing!();

    fn declare(_access: &mut Access) {}

    fn borrow(_world: &World) {}

    fn cursor(_guard: &mut (), _ticks: Ticks) {}

    #[inline]
    unsafe fn fetch<'q>(_cursor: &(), entity: Entity, _hint: usize) -> Option<Self::Item<'q>> {
        Some(entity)
    }

    fn layout(_guard: &()) -> Layout {
        Layout::NEUTRAL
    }

    #[inline]
    unsafe fn fetch_aligned<'q>(
        _cursor: &(),
        entity: Entity,
        _row: usize,
    ) -> Option<Self::Item<'q>> {
        Some(entity)
    }
}

// SAFETY: accesses no component.
unsafe impl ReadOnlyQueryData for Entity {}

// SAFETY: declares and guards a read of `T`.
unsafe impl<T: Component> QueryData for With<T> {
    type Item<'q> = ();

    read_term!();
    selects_entities!();

    #[inline]
    unsafe fn fetch<'q>(cursor: &Fetch<T>, entity: Entity, hint: usize) -> Option<Self::Item<'q>> {
        // SAFETY: guaranteed by the caller.
        unsafe { cursor.locate(entity, hint) }.map(|_| ())
    }

    #[inline]
    unsafe fn fetch_aligned<'q>(
        _cursor: &Fetch<T>,
        _entity: Entity,
        _row: usize,
    ) -> Option<Self::Item<'q>> {
        Some(())
    }
}

// SAFETY: only reads.
unsafe impl<T: Component> ReadOnlyQueryData for With<T> {}

// SAFETY: declares and guards a read of `T`.
unsafe impl<T: Component> QueryData for Without<T> {
    type Item<'q> = ();

    read_term!();
    selects_nothing!();

    #[inline]
    unsafe fn fetch<'q>(cursor: &Fetch<T>, entity: Entity, hint: usize) -> Option<Self::Item<'q>> {
        // SAFETY: guaranteed by the caller.
        unsafe { cursor.locate(entity, hint) }
            .is_none()
            .then_some(())
    }

    /// Excludes entities that the group says nothing about.
    fn layout(_guard: &Self::Guard<'_>) -> Layout {
        Layout::UNKNOWN
    }

    #[inline]
    unsafe fn fetch_aligned<'q>(
        cursor: &Fetch<T>,
        entity: Entity,
        row: usize,
    ) -> Option<Self::Item<'q>> {
        // SAFETY: guaranteed by the caller.
        unsafe { Self::fetch(cursor, entity, row) }
    }
}

// SAFETY: only reads.
unsafe impl<T: Component> ReadOnlyQueryData for Without<T> {}

/// Implements a filter that compares one of the component's ticks to the last run.
macro_rules! tick_filter {
    ($filter:ident, $tick:ident) => {
        // SAFETY: declares and guards a read of `T`.
        unsafe impl<T: Component> QueryData for $filter<T> {
            type Item<'q> = ();

            read_term!();
            selects_entities!();

            #[inline]
            unsafe fn fetch<'q>(
                cursor: &Fetch<T>,
                entity: Entity,
                hint: usize,
            ) -> Option<Self::Item<'q>> {
                // SAFETY: guaranteed by the caller.
                let tick: Tick = unsafe {
                    let (column, row) = cursor.locate(entity, hint)?;
                    column.$tick(row)
                };
                (tick > cursor.ticks.last_run).then_some(())
            }

            #[inline]
            unsafe fn fetch_aligned<'q>(
                cursor: &Fetch<T>,
                _entity: Entity,
                row: usize,
            ) -> Option<Self::Item<'q>> {
                // SAFETY: guaranteed by the caller.
                let tick: Tick = unsafe { cursor.aligned_column().$tick(row) };
                (tick > cursor.ticks.last_run).then_some(())
            }
        }

        // SAFETY: only reads.
        unsafe impl<T: Component> ReadOnlyQueryData for $filter<T> {}
    };
}

tick_filter!(Added, added);
tick_filter!(Changed, changed);
