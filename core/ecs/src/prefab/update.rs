//! Brings instances up to date with their prefab.

use super::changes::merge;
use super::{Members, Prefab, PrefabInstance, PrefabNode, SavedComponent};
use crate::component::Value;
use crate::entity::Entity;
use crate::error::EcsError;
use crate::relation::ChildOf;
use crate::world::World;
use std::collections::{BTreeSet, HashSet};

/// An instance during its update.
struct Update<'a> {
    name: &'a str,
    root: Entity,
    old: &'a Prefab,
    new: &'a Prefab,
    /// Nodes of the new prefab, parents first.
    order: &'a [u32],
    members: Members,
    /// Relations that would close a cycle until others are updated.
    waiting: Vec<Insertion>,
}

struct Insertion {
    entity: Entity,
    id: String,
    value: Value,
    enabled: bool,
}

impl World {
    /// Makes every instance of a prefab follow its changes. Both versions must have
    /// been checked.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the prefab.
    /// * `old` - The prefab as the instances know it.
    /// * `new` - The prefab now.
    pub(super) fn update_instances(
        &mut self,
        name: &str,
        old: &Prefab,
        new: &Prefab,
    ) -> Result<(), EcsError> {
        let order = new.tree_order().ok_or(EcsError::PrefabNotATree)?;
        let followers = self.followers(name).into_iter();
        let roots: BTreeSet<_> = followers.map(|(_, root)| root).collect();
        for root in roots {
            let update = Update {
                name,
                root,
                old,
                new,
                order: &order,
                members: self.members_of(name, root),
                waiting: Vec::new(),
            };
            update.run(self)?;
        }
        Ok(())
    }
}

impl Update<'_> {
    /// Updates the instance, and keeps what was changed by hand in it.
    ///
    /// # Arguments
    ///
    /// * `world` - The world of the instance.
    fn run(mut self, world: &mut World) -> Result<(), EcsError> {
        let removed = self.unchanged_removed_nodes(world)?;
        let added = self.spawn_added_nodes(world)?;
        self.move_nodes(world)?;
        for node in self.order {
            let new = &self.new.nodes[node];
            let old = match self.old.nodes.get(node) {
                None if added.contains(node) => &PrefabNode::default(),
                Some(old) => old,
                None => continue,
            };
            if let Some(entity) = self.members.get(node).copied() {
                self.update_node(world, entity, old, new)?;
            }
        }
        self.retry_waiting(world)?;
        self.remove_nodes(world, removed);
        Ok(())
    }

    /// Nodes that are gone from the prefab, and whose entity was not changed by hand.
    ///
    /// # Arguments
    ///
    /// * `world` - The world of the instance.
    fn unchanged_removed_nodes(&self, world: &World) -> Result<BTreeSet<u32>, EcsError> {
        let mut unchanged = BTreeSet::new();
        for (node, entity) in &self.members {
            if let (Some(old), None) = (self.old.nodes.get(node), self.new.nodes.get(node))
                && world.changes_from(old, *entity, &self.members)?.is_empty()
            {
                unchanged.insert(*node);
            }
        }
        Ok(unchanged)
    }

    /// Spawns the nodes that are new in the prefab, and returns them. A node that was
    /// there before but has no entity was removed by hand, and stays so.
    ///
    /// # Arguments
    ///
    /// * `world` - The world of the instance.
    fn spawn_added_nodes(&mut self, world: &mut World) -> Result<BTreeSet<u32>, EcsError> {
        let is_new =
            |node: &&u32| !self.old.nodes.contains_key(node) && !self.members.contains_key(node);
        let added: Vec<_> = self.order.iter().filter(is_new).copied().collect();
        world.spawn_nodes(self.name, self.root, &added, self.new, &mut self.members)?;
        Ok(added.into_iter().collect())
    }

    /// Gives their new parent to the entities that were still below the old one.
    ///
    /// Parents go first, so everything above an entity is already in place when it
    /// moves. If it closes a cycle, this is with what was moved by hand, and it stays
    /// where it was.
    ///
    /// # Arguments
    ///
    /// * `world` - The world of the instance.
    fn move_nodes(&self, world: &mut World) -> Result<(), EcsError> {
        for node in self.order {
            let (Some(entity), Some(old)) = (self.members.get(node), self.old.nodes.get(node))
            else {
                continue;
            };
            let new = &self.new.nodes[node];
            let [old_parent, new_parent] = [old, new].map(|node| {
                let parent = node.parent?;
                self.members.get(&parent).copied()
            });
            let was_moved = world.parent_of(*entity) != old_parent;
            if let Some(parent) = new_parent
                && old.parent != new.parent
                && !was_moved
            {
                match world.insert(*entity, ChildOf(parent)) {
                    Err(EcsError::RelationCycle { .. }) => {}
                    result => drop(result?),
                }
            }
        }
        Ok(())
    }

    /// Updates the components of a node. One that was added or removed by hand stays so.
    /// One that was changed by hand only keeps those changes, and stays when the prefab
    /// loses it. A relation that had no target in the instance was not removed by hand.
    ///
    /// # Arguments
    ///
    /// * `world` - The world of the instance.
    /// * `entity` - The entity of the node.
    /// * `old` - The node before.
    /// * `new` - The node now.
    fn update_node(
        &mut self,
        world: &mut World,
        entity: Entity,
        old: &PrefabNode,
        new: &PrefabNode,
    ) -> Result<(), EcsError> {
        let ids: BTreeSet<_> = old.components.keys().chain(new.components.keys()).collect();
        for id in ids {
            let (old, new) = (old.components.get(id), new.components.get(id));
            if old == new {
                continue;
            }
            let has = world.is_enabled_by_id(entity, id).is_some();
            match (old, new) {
                (Some(old), Some(new)) if has => {
                    self.update_component(world, entity, id, old, new)?;
                }
                (Some(old), Some(new)) if world.localize(id, old, &self.members)?.is_none() => {
                    self.insert_saved(world, entity, id, new)?;
                }
                (None, Some(new)) if !has => {
                    self.insert_saved(world, entity, id, new)?;
                }
                (Some(old), None) if has && self.is_same(world, entity, id, old)? => {
                    world.remove_by_id(entity, id);
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Updates a component that the prefab and the entity both have, except for the
    /// fields that were changed by hand.
    ///
    /// # Arguments
    ///
    /// * `world` - The world of the instance.
    /// * `entity` - The entity of the node.
    /// * `id` - Id of the component.
    /// * `old` - The component of the prefab before.
    /// * `new` - The component of the prefab now.
    fn update_component(
        &mut self,
        world: &mut World,
        entity: Entity,
        id: &str,
        old: &SavedComponent,
        new: &SavedComponent,
    ) -> Result<(), EcsError> {
        let old_value = world.localize(id, old, &self.members)?;
        let new_value = world.localize(id, new, &self.members)?;
        let enabled = match world.is_enabled_by_id(entity, id) {
            Some(enabled) if enabled != old.enabled => enabled,
            _ => new.enabled,
        };
        let current = world.current_value(entity, id)?;
        if let (Some(old), Some(new)) = (old_value, new_value) {
            let merged = merge(&old, &new, &current);
            if merged != current {
                return self.insert(world, entity, id, merged, enabled);
            }
        }
        world.set_enabled_by_id(entity, id, enabled);
        Ok(())
    }

    /// Inserts a component of the prefab, unless it refers to something that is not in
    /// the instance.
    ///
    /// # Arguments
    ///
    /// * `world` - The world of the instance.
    /// * `entity` - The entity of the node.
    /// * `id` - Id of the component.
    /// * `saved` - The component in the prefab.
    fn insert_saved(
        &mut self,
        world: &mut World,
        entity: Entity,
        id: &str,
        saved: &SavedComponent,
    ) -> Result<(), EcsError> {
        match world.localize(id, saved, &self.members)? {
            Some(value) => self.insert(world, entity, id, value, saved.enabled),
            None => Ok(()),
        }
    }

    /// Inserts a component, or keeps it for later if it is not possible yet. Fields of
    /// the prefab and fields changed by hand can each be valid, but not together. The
    /// entity then keeps what it had.
    ///
    /// # Arguments
    ///
    /// * `world` - The world of the instance.
    /// * `entity` - The entity of the node.
    /// * `id` - Id of the component.
    /// * `value` - Its value in this instance.
    /// * `enabled` - Whether queries find it.
    fn insert(
        &mut self,
        world: &mut World,
        entity: Entity,
        id: &str,
        value: Value,
        enabled: bool,
    ) -> Result<(), EcsError> {
        match world.insert_if_possible(entity, id, value.clone(), enabled) {
            Ok(true) => {}
            Ok(false) => self.waiting.push(Insertion {
                entity,
                id: id.to_owned(),
                value,
                enabled,
            }),
            Err(EcsError::InvalidValue { .. }) => {}
            Err(error) => return Err(error),
        }
        Ok(())
    }

    /// Inserts the components that had to wait, as long as this makes others possible.
    /// Those that are still not possible at the end clash with a change made by hand.
    ///
    /// # Arguments
    ///
    /// * `world` - The world of the instance.
    fn retry_waiting(&mut self, world: &mut World) -> Result<(), EcsError> {
        loop {
            let waiting = std::mem::take(&mut self.waiting);
            let count = waiting.len();
            for Insertion {
                entity,
                id,
                value,
                enabled,
            } in waiting
            {
                self.insert(world, entity, &id, value, enabled)?;
            }
            if self.waiting.len() == count {
                return Ok(());
            }
        }
    }

    /// Whether an entity has a component as the prefab describes it.
    ///
    /// # Arguments
    ///
    /// * `world` - The world of the instance.
    /// * `entity` - The entity of the node.
    /// * `id` - Id of the component.
    /// * `saved` - The component in the prefab.
    fn is_same(
        &self,
        world: &World,
        entity: Entity,
        id: &str,
        saved: &SavedComponent,
    ) -> Result<bool, EcsError> {
        let value = world.localize(id, saved, &self.members)?;
        Ok(value == Some(world.current_value(entity, id)?)
            && world.is_enabled_by_id(entity, id) == Some(saved.enabled))
    }

    /// Despawns the entities whose node is gone, except those that something else
    /// depends on. Children go first.
    ///
    /// # Arguments
    ///
    /// * `world` - The world of the instance.
    /// * `unchanged` - The nodes that were not changed by hand.
    fn remove_nodes(&self, world: &mut World, unchanged: BTreeSet<u32>) {
        let gone = |node: &&u32| !self.new.nodes.contains_key(node);
        let order = self.old.tree_order().unwrap_or_default();
        let gone = order.iter().rev().filter(gone);
        let gone = gone.filter_map(|node| Some((*node, *self.members.get(node)?)));
        let gone: Vec<_> = gone.collect();

        let removable = gone.iter().filter(|(node, _)| unchanged.contains(node));
        let mut removable: HashSet<_> = removable.map(|(_, entity)| *entity).collect();
        loop {
            let count = removable.len();
            for (_, entity) in &gone {
                let mut dependents = world.components.direct_dependents(*entity);
                if dependents.any(|dependent| !removable.contains(&dependent)) {
                    removable.remove(entity);
                }
            }
            if removable.len() == count {
                break;
            }
        }
        for (_, entity) in gone {
            if removable.contains(&entity) {
                world.despawn(entity);
            } else {
                world.remove::<PrefabInstance>(entity);
            }
        }
    }
}
