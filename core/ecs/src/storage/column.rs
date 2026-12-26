use super::losses::Losses;
use super::sparse_index::SparseIndex;
use crate::component::{Component, Value};
use crate::entity::Entity;
use crate::panic::drop_safely;
use crate::persist::{from_value, migrate, registry_of, to_value};
use crate::tick::Tick;
use atomic_refcell::AtomicRefCell;
use std::any::Any;
use std::ptr::NonNull;

/// All the components of one type, stored contiguously.
///
/// The vectors are parallel: row `n` of each one belongs to `entities[n]`.
pub struct Column<T> {
    index: SparseIndex,
    entities: Vec<Entity>,
    values: Vec<T>,
    added: Vec<Tick>,
    changed: Vec<Tick>,
    states: Vec<State>,
    /// Number of rows that queries do not see.
    hidden_count: usize,
    losses: Losses,
    group: Option<ColumnGroup>,
}

/// Whether queries see a component. Both have to be true.
#[derive(Clone, Copy, PartialEq, Eq)]
struct State {
    /// Chosen for this component alone. This is what is saved.
    enabled: bool,
    /// Follows the entity, see [`Inactive`](crate::Inactive).
    active: bool,
}

impl State {
    const VISIBLE: Self = Self {
        enabled: true,
        active: true,
    };
}

/// Group that a column belongs to. Its first `len` rows are the entities that have
/// every component of the group, all visible, in the same order in each column.
#[derive(Clone, Copy)]
pub struct ColumnGroup {
    pub id: u64,
    pub len: usize,
    /// Number of components in the group.
    pub size: usize,
    /// Position of this component in the group.
    pub position: usize,
}

impl<T> Default for Column<T> {
    fn default() -> Self {
        Self {
            index: SparseIndex::default(),
            entities: Vec::new(),
            values: Vec::new(),
            added: Vec::new(),
            changed: Vec::new(),
            states: Vec::new(),
            hidden_count: 0,
            losses: Losses::default(),
            group: None,
        }
    }
}

impl<T> Drop for Column<T> {
    fn drop(&mut self) {
        if std::mem::needs_drop::<T>() {
            self.values.drain(..).for_each(drop_safely);
        }
    }
}

impl<T> Column<T> {
    /// Row of an entity, visible or not.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    #[inline]
    pub fn row(&self, entity: Entity) -> Option<usize> {
        let row = self.index.get(entity.index())?;
        (self.entities[row] == entity).then_some(row)
    }

    /// Value of an entity, visible or not.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    pub fn get(&self, entity: Entity) -> Option<&T> {
        self.row(entity).map(|row| &self.values[row])
    }

    /// Value of an entity, to change it, with the moment of its last change.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    pub fn get_mut(&mut self, entity: Entity) -> Option<(&mut T, &mut Tick)> {
        let row = self.row(entity)?;
        Some((&mut self.values[row], &mut self.changed[row]))
    }

    /// Entities that have everything in the group of this column.
    pub fn members(&self) -> Option<(ColumnGroup, &[Entity])> {
        let group = self.group?;
        Some((group, &self.entities[..group.len]))
    }

    /// Exchanges two rows.
    ///
    /// # Arguments
    ///
    /// * `a` - The first row.
    /// * `b` - The second one.
    fn swap_rows(&mut self, a: usize, b: usize) {
        if a == b {
            return;
        }
        self.entities.swap(a, b);
        self.values.swap(a, b);
        self.added.swap(a, b);
        self.changed.swap(a, b);
        self.states.swap(a, b);
        self.index.set(self.entities[a].index(), a);
        self.index.set(self.entities[b].index(), b);
    }

    /// Returns the previous value if the entity already had one.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    /// * `value` - The new value.
    /// * `tick` - The current moment.
    pub fn insert(&mut self, entity: Entity, value: T, tick: Tick) -> Option<T> {
        if let Some(row) = self.row(entity) {
            self.changed[row] = tick;
            return Some(std::mem::replace(&mut self.values[row], value));
        }
        self.index.set(entity.index(), self.entities.len());
        self.entities.push(entity);
        self.values.push(value);
        self.added.push(tick);
        self.changed.push(tick);
        self.states.push(State::VISIBLE);
        None
    }

    /// Removes the value of an entity, and returns it. The last row takes its place.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    /// * `tick` - The current moment.
    pub fn remove(&mut self, entity: Entity, tick: Tick) -> Option<T> {
        let row = self.row(entity)?;
        self.losses.add(entity, tick);
        self.index.clear(entity.index());
        self.entities.swap_remove(row);
        self.added.swap_remove(row);
        self.changed.swap_remove(row);
        if self.states.swap_remove(row) != State::VISIBLE {
            self.hidden_count -= 1;
        }
        if let Some(moved) = self.entities.get(row) {
            self.index.set(moved.index(), row);
        }
        Some(self.values.swap_remove(row))
    }

    /// Returns whether queries see it differently, or `None` without this component.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    /// * `enabled` - Whether the component is enabled.
    /// * `tick` - The current moment.
    pub fn set_enabled(&mut self, entity: Entity, enabled: bool, tick: Tick) -> Option<bool> {
        let row = self.row(entity)?;
        let state = self.states[row];
        Some(self.set_state(row, State { enabled, ..state }, tick))
    }

    /// Same as [`Column::set_enabled`], for the state of the whole entity.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    /// * `active` - Whether the entity is active.
    /// * `tick` - The current moment.
    pub fn set_active(&mut self, entity: Entity, active: bool, tick: Tick) -> Option<bool> {
        let row = self.row(entity)?;
        let state = self.states[row];
        Some(self.set_state(row, State { active, ..state }, tick))
    }

    /// Changes the state of a row, and returns whether queries see it differently.
    ///
    /// # Arguments
    ///
    /// * `row` - The row.
    /// * `state` - The new state.
    /// * `tick` - The current moment.
    fn set_state(&mut self, row: usize, state: State, tick: Tick) -> bool {
        let old = std::mem::replace(&mut self.states[row], state);
        match (old == State::VISIBLE, state == State::VISIBLE) {
            (false, true) => {
                self.hidden_count -= 1;
                self.added[row] = tick;
                self.changed[row] = tick;
            }
            (true, false) => {
                self.hidden_count += 1;
                self.losses.add(self.entities[row], tick);
            }
            _ => return false,
        }
        true
    }

    /// The rows that queries stopped seeing.
    pub fn losses(&self) -> &Losses {
        &self.losses
    }

    /// Whether the component itself is enabled, even if its entity is inactive. `None`
    /// if the entity does not have it.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    pub fn is_enabled(&self, entity: Entity) -> Option<bool> {
        self.row(entity).map(|row| self.states[row].enabled)
    }

    /// A view of the storage, for the queries.
    pub fn as_ptr(&mut self) -> ColumnPtr<T> {
        ColumnPtr {
            index: NonNull::from(&self.index),
            entities: NonNull::from(self.entities.as_slice()),
            values: self.values.as_mut_ptr(),
            added: self.added.as_ptr(),
            changed: self.changed.as_mut_ptr(),
            states: self.states.as_ptr(),
            has_hidden: self.hidden_count > 0,
        }
    }

    /// Same as [`Column::as_ptr`], for a pointer that is only read through.
    pub fn as_read_ptr(&self) -> ColumnPtr<T> {
        ColumnPtr {
            index: NonNull::from(&self.index),
            entities: NonNull::from(self.entities.as_slice()),
            values: self.values.as_ptr().cast_mut(),
            added: self.added.as_ptr(),
            changed: self.changed.as_ptr().cast_mut(),
            states: self.states.as_ptr(),
            has_hidden: self.hidden_count > 0,
        }
    }
}

/// Raw view of a borrowed [`Column`], cheap to copy into iterators and threads.
///
/// It is valid as long as the borrow it was made from is held.
pub struct ColumnPtr<T> {
    index: NonNull<SparseIndex>,
    entities: NonNull<[Entity]>,
    values: *mut T,
    added: *const Tick,
    changed: *mut Tick,
    states: *const State,
    has_hidden: bool,
}

impl<T> Clone for ColumnPtr<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for ColumnPtr<T> {}

// SAFETY: the pointers target a borrowed column of `T`. Sending the view to
// another thread is like sending `&mut Column<T>` or `&Column<T>`.
unsafe impl<T: Send + Sync> Send for ColumnPtr<T> {}
// SAFETY: see `Send`, the view itself has no interior mutability.
unsafe impl<T: Send + Sync> Sync for ColumnPtr<T> {}

impl<T> ColumnPtr<T> {
    /// The entities that have the component, by row.
    ///
    /// # Safety
    ///
    /// The borrow behind this view must be held for `'a`.
    #[inline]
    pub unsafe fn entities<'a>(&self) -> &'a [Entity] {
        // SAFETY: guaranteed by the caller.
        unsafe { self.entities.as_ref() }
    }

    /// Row of an entity whose component is visible. `hint` is tried first,
    /// which skips the index when columns are in the same order.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    /// * `hint` - The row to try first.
    ///
    /// # Safety
    ///
    /// The borrow behind this view must be held.
    #[inline]
    pub unsafe fn visible_row(&self, entity: Entity, hint: usize) -> Option<usize> {
        // SAFETY: guaranteed by the caller, and rows come from the column so
        // they are in bounds of its parallel vectors.
        unsafe {
            let entities = self.entities.as_ref();
            let row = match entities.get(hint) {
                Some(candidate) if *candidate == entity => hint,
                _ => {
                    let row = self.index.as_ref().get(entity.index())?;
                    if entities[row] != entity {
                        return None;
                    }
                    row
                }
            };
            (!self.has_hidden || *self.states.add(row) == State::VISIBLE).then_some(row)
        }
    }

    /// Value at a row.
    ///
    /// # Arguments
    ///
    /// * `row` - The row.
    ///
    /// # Safety
    ///
    /// `row` must come from this view, and nothing may write this row during `'a`.
    #[inline]
    pub unsafe fn value<'a>(&self, row: usize) -> &'a T {
        // SAFETY: guaranteed by the caller.
        unsafe { &*self.values.add(row) }
    }

    /// Value at a row, to change it, with the moment of its last change.
    ///
    /// # Arguments
    ///
    /// * `row` - The row.
    ///
    /// # Safety
    ///
    /// `row` must come from this view, made from an exclusive borrow, and
    /// nothing else may access this row during `'a`.
    #[inline]
    pub unsafe fn value_mut<'a>(&self, row: usize) -> (&'a mut T, &'a mut Tick) {
        // SAFETY: guaranteed by the caller.
        unsafe { (&mut *self.values.add(row), &mut *self.changed.add(row)) }
    }

    /// When the value at a row was added.
    ///
    /// # Arguments
    ///
    /// * `row` - The row.
    ///
    /// # Safety
    ///
    /// `row` must come from this view, and nothing may write this row meanwhile.
    #[inline]
    pub unsafe fn added(&self, row: usize) -> Tick {
        // SAFETY: guaranteed by the caller.
        unsafe { *self.added.add(row) }
    }

    /// When the value at a row was last changed.
    ///
    /// # Arguments
    ///
    /// * `row` - The row.
    ///
    /// # Safety
    ///
    /// `row` must come from this view, and nothing may write this row meanwhile.
    #[inline]
    pub unsafe fn changed(&self, row: usize) -> Tick {
        // SAFETY: guaranteed by the caller.
        unsafe { *self.changed.add(row) }
    }
}

/// A component in a form that does not depend on its type.
pub struct SavedRow {
    pub entity: Entity,
    pub value: Value,
    pub enabled: bool,
}

impl<T: Component> Column<T> {
    /// Rebuilds a column from rows saved by version `from` of the component.
    ///
    /// The component counts as lost at this moment, because the new definition may have
    /// lost some of the rows.
    ///
    /// # Arguments
    ///
    /// * `rows` - The saved rows.
    /// * `from` - Version of the component that saved them.
    /// * `tick` - The current moment.
    ///
    /// # Errors
    ///
    /// Fails if a value cannot be migrated or read.
    pub fn load(rows: Vec<SavedRow>, from: u32, tick: Tick) -> Result<Self, String> {
        let registry = registry_of::<T>();
        let mut column = Self::default();
        column.losses = Losses::unknown(tick);
        for row in rows {
            let value = migrate::<T>(row.value, from)?;
            column.insert(row.entity, from_value(value, &registry)?, tick);
            column.set_enabled(row.entity, row.enabled, tick);
        }
        Ok(column)
    }

    fn save(&self) -> Result<Vec<SavedRow>, String> {
        let registry = registry_of::<T>();
        let rows = self.entities.iter().zip(&self.values).zip(&self.states);
        rows.map(|((entity, value), state)| {
            Ok(SavedRow {
                entity: *entity,
                value: to_value(value, &registry)?,
                enabled: state.enabled,
            })
        })
        .collect()
    }
}

/// Column whose component type is only known at run time.
pub trait AnyColumn: Any + Send + Sync {
    /// The storage, to find its real type.
    fn as_any(&self) -> &dyn Any;

    /// The storage, to find its real type and change it.
    fn as_any_mut(&mut self) -> &mut dyn Any;

    /// Removes the value of an entity, and returns whether it had one.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    /// * `tick` - The current moment.
    fn remove(&mut self, entity: Entity, tick: Tick) -> bool;

    /// Returns whether queries see it differently, or `None` without this component.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    /// * `enabled` - Whether the component is enabled.
    /// * `tick` - The current moment.
    fn set_enabled(&mut self, entity: Entity, enabled: bool, tick: Tick) -> Option<bool>;

    /// Same as `set_enabled`, for the state of the whole entity.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    /// * `active` - Whether the entity is active.
    /// * `tick` - The current moment.
    fn set_active(&mut self, entity: Entity, active: bool, tick: Tick) -> Option<bool>;

    /// How many entities have the component, visible or not.
    fn len(&mut self) -> usize;

    /// Row of an entity, visible or not.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    fn row_of(&mut self, entity: Entity) -> Option<usize>;

    /// The entity at a row, which must exist.
    ///
    /// # Arguments
    ///
    /// * `row` - The row.
    fn entity_at(&mut self, row: usize) -> Entity;

    /// Whether queries see the component of an entity.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    fn is_visible(&mut self, entity: Entity) -> bool;

    /// Whether the component itself is enabled, even if its entity is inactive. `None`
    /// without this component.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    ///
    /// # Panics
    ///
    /// Panics if the column is being written.
    fn is_enabled(&self, entity: Entity) -> Option<bool>;

    /// Exchanges the entity with the one at `row`. It must have this component.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    /// * `row` - The row.
    fn move_to_row(&mut self, entity: Entity, row: usize);

    /// Remembers the group that the storage belongs to.
    ///
    /// # Arguments
    ///
    /// * `group` - The group, or `None` if it leaves it.
    fn set_group(&mut self, group: Option<ColumnGroup>);

    /// Target of the entity, if this component is a relation.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    fn target_of(&mut self, entity: Entity) -> Option<Entity>;

    /// How much memory the storage takes, without what the values own elsewhere.
    fn memory_bytes(&mut self) -> usize;

    /// Copies every row, to load them in another version of the component.
    ///
    /// # Errors
    ///
    /// Fails if a value cannot be saved.
    fn save(&mut self) -> Result<Vec<SavedRow>, String>;

    /// Copies the value of an entity, in the form that is saved. `None` if it does not
    /// have one.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    ///
    /// # Panics
    ///
    /// Panics if the column is being written.
    fn value(&self, entity: Entity) -> Option<Result<Value, String>>;
}

impl<T: Component> AnyColumn for AtomicRefCell<Column<T>> {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn remove(&mut self, entity: Entity, tick: Tick) -> bool {
        let removed = self.get_mut().remove(entity, tick);
        let was_there = removed.is_some();
        drop_safely(removed);
        was_there
    }

    fn set_enabled(&mut self, entity: Entity, enabled: bool, tick: Tick) -> Option<bool> {
        self.get_mut().set_enabled(entity, enabled, tick)
    }

    fn set_active(&mut self, entity: Entity, active: bool, tick: Tick) -> Option<bool> {
        self.get_mut().set_active(entity, active, tick)
    }

    fn len(&mut self) -> usize {
        self.get_mut().entities.len()
    }

    fn row_of(&mut self, entity: Entity) -> Option<usize> {
        self.get_mut().row(entity)
    }

    fn entity_at(&mut self, row: usize) -> Entity {
        self.get_mut().entities[row]
    }

    fn is_visible(&mut self, entity: Entity) -> bool {
        let column = self.get_mut();
        let row = column.row(entity);
        row.is_some_and(|row| column.states[row] == State::VISIBLE)
    }

    fn is_enabled(&self, entity: Entity) -> Option<bool> {
        self.borrow().is_enabled(entity)
    }

    fn move_to_row(&mut self, entity: Entity, row: usize) {
        let column = self.get_mut();
        let current = column.row(entity).expect("the entity has this component");
        column.swap_rows(current, row);
    }

    fn set_group(&mut self, group: Option<ColumnGroup>) {
        self.get_mut().group = group;
    }

    fn target_of(&mut self, entity: Entity) -> Option<Entity> {
        let rule = T::RELATION?;
        self.get_mut().get(entity).map(rule.target)
    }

    fn memory_bytes(&mut self) -> usize {
        let column = self.get_mut();
        column.index.memory_bytes()
            + column.entities.capacity() * size_of::<Entity>()
            + column.values.capacity() * size_of::<T>()
            + (column.added.capacity() + column.changed.capacity()) * size_of::<Tick>()
            + column.states.capacity() * size_of::<State>()
    }

    fn save(&mut self) -> Result<Vec<SavedRow>, String> {
        self.get_mut().save()
    }

    fn value(&self, entity: Entity) -> Option<Result<Value, String>> {
        let column = self.borrow();
        let value = column.get(entity)?;
        Some(to_value(value, &registry_of::<T>()))
    }
}
