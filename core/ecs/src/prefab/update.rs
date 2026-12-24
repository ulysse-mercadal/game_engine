//! Brings instances up to date with their prefab.

use super::changes::merge;
use super::{Members, Prefab, PrefabInstance, PrefabNode, SavedComponent};
use crate::entity::Entity;
use crate::error::EcsError;
use crate::relation::ChildOf;
use crate::world::World;
use std::collections::BTreeSet;

/// An instance during its update.
struct Update<'a> {
    name: &'a str,
    root: Entity,
    old: &'a Prefab,
    new: &'a Prefab,
    /// Nodes of the new prefab, parents first.
    order: &'a [u32],
    members: Members,
}

impl World {
    /// Both prefabs must have been checked.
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
            };
            update.run(self)?;
        }
        Ok(())
    }
}

impl Update<'_> {
    fn run(mut self, world: &mut World) -> Result<(), EcsError> {
        let removed = self.unchanged_removed_nodes(world)?;
        let added = self.spawn_added_nodes(world)?;
        self.move_nodes(world)?;
        for node in self.order {
            let (Some(entity), new) = (self.members.get(node), &self.new.nodes[node]) else {
                continue;
            };
            if added.contains(node) {
                world.fill_node(*entity, new, &self.members)?;
            } else if let Some(old) = self.old.nodes.get(node) {
                self.update_node(world, *entity, old, new)?;
            }
        }
        self.remove_nodes(world, &removed);
        Ok(())
    }

    /// Nodes that are gone from the prefab, and whose entity was not changed by hand.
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

    fn spawn_added_nodes(&mut self, world: &mut World) -> Result<BTreeSet<u32>, EcsError> {
        // A node that was there before but has no entity was removed by hand.
        let is_new =
            |node: &&u32| !self.old.nodes.contains_key(node) && !self.members.contains_key(node);
        let added: Vec<_> = self.order.iter().filter(is_new).copied().collect();
        world.spawn_nodes(self.name, self.root, &added, self.new, &mut self.members)?;
        Ok(added.into_iter().collect())
    }

    /// Gives their new parent to the entities that were still below the old one.
    fn move_nodes(&self, world: &mut World) -> Result<(), EcsError> {
        let mut moved = Vec::new();
        for node in self.order {
            let (Some(entity), Some(old)) = (self.members.get(node), self.old.nodes.get(node))
            else {
                continue;
            };
            let new_parent = self.new.nodes[node].parent;
            if old.parent == new_parent {
                continue;
            }
            let [old, new] = [old.parent, new_parent]
                .map(|parent| parent.and_then(|parent| self.members.get(&parent)).copied());
            if let (Some(old), Some(new)) = (old, new)
                && world.parent_of(*entity) == Some(old)
            {
                moved.push((*entity, old, new));
            }
        }
        // All at once, since two entities can exchange their places.
        for (entity, ..) in &moved {
            world.remove::<ChildOf>(*entity);
        }
        for (entity, old, new) in moved {
            match world.insert(entity, ChildOf(new)) {
                // Does not fit with what was moved by hand.
                Err(EcsError::RelationCycle { .. }) => {
                    world.insert(entity, ChildOf(old))?;
                }
                result => {
                    result?;
                }
            }
        }
        Ok(())
    }

    fn update_node(
        &self,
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
                    // The relation had no target here, so it was not removed by hand.
                    world.insert_saved(entity, id, new, &self.members)?;
                }
                (None, Some(new)) if !has => {
                    world.insert_saved(entity, id, new, &self.members)?;
                }
                (Some(old), None) if has && self.is_same(world, entity, id, old)? => {
                    world.remove_by_id(entity, id);
                }
                // Added, changed or removed by hand.
                _ => {}
            }
        }
        Ok(())
    }

    fn update_component(
        &self,
        world: &mut World,
        entity: Entity,
        id: &str,
        old: &SavedComponent,
        new: &SavedComponent,
    ) -> Result<(), EcsError> {
        let was_enabled = world.is_enabled_by_id(entity, id) == Some(old.enabled);
        let old_value = world.localize(id, old, &self.members)?;
        let new_value = world.localize(id, new, &self.members)?;
        if let (Some(old), Some(new)) = (old_value, new_value) {
            let current = world.current_value(entity, id)?;
            let merged = merge(&old, &new, &current);
            if merged != current {
                world.insert_if_possible(entity, id, merged)?;
            }
        }
        if was_enabled {
            world.set_enabled_by_id(entity, id, new.enabled);
        }
        Ok(())
    }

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

    /// Children first. An entity that still has some is kept, along with its
    /// ancestors, and so are those that were changed by hand.
    fn remove_nodes(&self, world: &mut World, unchanged: &BTreeSet<u32>) {
        let order = self.old.tree_order().unwrap_or_default();
        for node in order.iter().rev() {
            let (Some(entity), false) = (self.members.get(node), self.new.nodes.contains_key(node))
            else {
                continue;
            };
            if unchanged.contains(node) && world.sources::<ChildOf>(*entity).is_empty() {
                world.despawn(*entity);
            } else {
                world.remove::<PrefabInstance>(*entity);
            }
        }
    }
}
