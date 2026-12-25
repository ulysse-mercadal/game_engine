//! Components kept in the same order, so that queries on them need no lookup.

use crate::component::{Component, ComponentDescriptor};
use crate::components::Components;
use crate::entity::Entity;
use crate::error::EcsError;
use crate::storage::ColumnGroup;

/// Components that can be grouped together: a tuple of two or more.
pub trait ComponentSet: 'static {
    /// Describes each component of the set.
    fn descriptors() -> Vec<ComponentDescriptor>;
}

macro_rules! impl_component_set {
    ($($name:ident),+) => {
        impl<$($name: Component),+> ComponentSet for ($($name,)+) {
            fn descriptors() -> Vec<ComponentDescriptor> {
                vec![$(ComponentDescriptor::of::<$name>()),+]
            }
        }
    };
}

impl_component_set!(A, B);
impl_component_set!(A, B, C);
impl_component_set!(A, B, C, D);
impl_component_set!(A, B, C, D, E);
impl_component_set!(A, B, C, D, E, F);
impl_component_set!(A, B, C, D, E, F, G);
impl_component_set!(A, B, C, D, E, F, G, H);

/// Handle to a group, used to remove it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GroupId(u64);

/// Entities that have every component of the group, all visible, are its members.
/// They come first in the storage of each component, in the same order.
pub(crate) struct Group {
    id: GroupId,
    /// Indices of its components, sorted.
    components: Vec<usize>,
    /// Number of member entities.
    len: usize,
    /// Number of times it was asked for.
    uses: usize,
}

#[derive(Default)]
pub(crate) struct Groups {
    all: Vec<Group>,
    next_id: u64,
}

impl Components {
    /// Asking for the same group again returns the same one.
    ///
    /// # Arguments
    ///
    /// * `descriptors` - The components to keep together.
    ///
    /// # Errors
    ///
    /// Fails if a component is there twice, belongs to another group, or cannot be
    /// registered.
    pub fn add_group(&mut self, descriptors: &[ComponentDescriptor]) -> Result<GroupId, EcsError> {
        let mut components = Vec::with_capacity(descriptors.len());
        for descriptor in descriptors {
            components.push(self.register(*descriptor)?);
        }
        components.sort_unstable();
        if let Some(pair) = components.windows(2).find(|pair| pair[0] == pair[1]) {
            return Err(EcsError::RepeatedInGroup(self.id_of(pair[0])));
        }
        if let Some(group) = self
            .groups
            .all
            .iter_mut()
            .find(|group| group.components == components)
        {
            group.uses += 1;
            return Ok(group.id);
        }
        if let Some(taken) = components
            .iter()
            .find(|component| self.group_of(**component).is_some())
        {
            return Err(EcsError::GroupConflict(self.id_of(*taken)));
        }

        let id = GroupId(self.groups.next_id);
        self.groups.next_id += 1;
        self.groups.all.push(Group {
            id,
            components,
            len: 0,
            uses: 1,
        });
        self.fill_group(self.groups.all.len() - 1);
        Ok(id)
    }

    /// Returns `false` if the group does not exist. It stays while something else
    /// asked for it.
    ///
    /// # Arguments
    ///
    /// * `id` - The group.
    pub fn remove_group(&mut self, id: GroupId) -> bool {
        let Some(index) = self.groups.all.iter().position(|group| group.id == id) else {
            return false;
        };
        self.groups.all[index].uses -= 1;
        if self.groups.all[index].uses == 0 {
            for component in self.groups.all.swap_remove(index).components {
                self.column_mut(component).set_group(None);
            }
        }
        true
    }

    /// Sorts every storage again, after some were replaced.
    pub fn refill_groups(&mut self) {
        for group in 0..self.groups.all.len() {
            self.fill_group(group);
        }
    }

    /// Makes the entity a member if it now has everything. Call it after
    /// `component` was attached or enabled.
    ///
    /// # Arguments
    ///
    /// * `component` - Index of the component.
    /// * `entity` - The entity.
    pub fn join_group(&mut self, component: usize, entity: Entity) {
        let Some(group) = self.group_of(component) else {
            return;
        };
        if self.has_all_of(group, entity) {
            self.move_to_row(group, entity, self.groups.all[group].len);
            self.set_group_len(group, self.groups.all[group].len + 1);
        }
    }

    /// Takes the entity out of the members, if it is one. Call it before
    /// `component` is detached or disabled.
    ///
    /// # Arguments
    ///
    /// * `component` - Index of the component.
    /// * `entity` - The entity.
    pub fn leave_group(&mut self, component: usize, entity: Entity) {
        let Some(group) = self.group_of(component) else {
            return;
        };
        let len = self.groups.all[group].len;
        let row = self.column_mut(component).row_of(entity);
        if row.is_some_and(|row| row < len) {
            self.move_to_row(group, entity, len - 1);
            self.set_group_len(group, len - 1);
        }
    }

    /// Finds the members of a new group.
    ///
    /// Goes through the component that has the fewest entities. An entity that joins is
    /// swapped with one that was already looked at, so none is missed.
    ///
    /// # Arguments
    ///
    /// * `group` - Position of the group in the list.
    fn fill_group(&mut self, group: usize) {
        self.set_group_len(group, 0);
        let members = self.groups.all[group].components.clone();
        let shortest = members
            .into_iter()
            .min_by_key(|component| self.column_mut(*component).len());
        let Some(shortest) = shortest else {
            return;
        };
        for row in 0..self.column_mut(shortest).len() {
            let entity = self.column_mut(shortest).entity_at(row);
            self.join_group(shortest, entity);
        }
    }

    /// Position of the group that a component belongs to.
    ///
    /// # Arguments
    ///
    /// * `component` - Index of the component.
    fn group_of(&self, component: usize) -> Option<usize> {
        self.groups
            .all
            .iter()
            .position(|group| group.components.contains(&component))
    }

    /// Whether queries see all the components of a group on an entity.
    ///
    /// # Arguments
    ///
    /// * `group` - Position of the group in the list.
    /// * `entity` - The entity.
    fn has_all_of(&mut self, group: usize, entity: Entity) -> bool {
        (0..self.groups.all[group].components.len()).all(|position| {
            let component = self.groups.all[group].components[position];
            self.column_mut(component).is_visible(entity)
        })
    }

    /// Puts an entity at the same row in every storage of a group.
    ///
    /// # Arguments
    ///
    /// * `group` - Position of the group in the list.
    /// * `entity` - The entity.
    /// * `row` - The row.
    fn move_to_row(&mut self, group: usize, entity: Entity, row: usize) {
        for position in 0..self.groups.all[group].components.len() {
            let component = self.groups.all[group].components[position];
            self.column_mut(component).move_to_row(entity, row);
        }
    }

    /// Changes how many members a group has, and tells it to its storages.
    ///
    /// # Arguments
    ///
    /// * `group` - Position of the group in the list.
    /// * `len` - The number of members.
    fn set_group_len(&mut self, group: usize, len: usize) {
        self.groups.all[group].len = len;
        let id = self.groups.all[group].id;
        let size = self.groups.all[group].components.len();
        for position in 0..size {
            let component = self.groups.all[group].components[position];
            let info = ColumnGroup {
                id: id.0,
                len,
                size,
                position,
            };
            self.column_mut(component).set_group(Some(info));
        }
    }
}
