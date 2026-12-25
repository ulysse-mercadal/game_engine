//! Models that entities are made from, and that they keep following.

mod changes;
mod instance;
mod update;

use crate::Component;
use crate::component::Value;
use crate::entity::Entity;
use bevy_reflect::Reflect;
pub use changes::Change;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// Saved tree of entities, to spawn as many times as needed.
///
/// Each entity of the tree is a node. An [`Entity`] stored in a component of the
/// prefab is a node too, made by [`Prefab::reference`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Prefab {
    /// Nodes by number. A number is never given to another node, since this is how
    /// instances find theirs when the prefab changes.
    pub nodes: BTreeMap<u32, PrefabNode>,
    /// First number that was never used.
    #[serde(default)]
    pub next_node: u32,
}

impl Prefab {
    /// Number of the node at the top of the tree.
    pub const ROOT: u32 = 0;

    /// What stands for a node inside of the components of a prefab.
    ///
    /// # Arguments
    ///
    /// * `node` - Number of the node in the prefab.
    pub fn reference(node: u32) -> Entity {
        Entity::new(node, 0)
    }

    /// Follows components that got a new id. Each old id comes with the new one.
    ///
    /// # Arguments
    ///
    /// * `renamed` - New ids, by old id.
    pub(crate) fn rename_components(&mut self, renamed: &HashMap<&str, &str>) {
        if renamed.is_empty() {
            return;
        }
        for node in self.nodes.values_mut() {
            let components = std::mem::take(&mut node.components).into_iter();
            let components = components.map(|(id, saved)| match renamed.get(&*id) {
                Some(new) => ((*new).to_owned(), saved),
                None => (id, saved),
            });
            node.components = components.collect();
        }
    }

    /// Number for a new node.
    fn free_node(&self) -> u32 {
        let last = self.nodes.keys().last().copied().unwrap_or(Self::ROOT);
        self.next_node.max(last + 1)
    }

    /// Nodes in an order where parents come before their children. `None` if some
    /// cannot be reached from the root.
    fn tree_order(&self) -> Option<Vec<u32>> {
        let mut children = BTreeMap::<_, Vec<_>>::new();
        for (node, content) in &self.nodes {
            children.entry(content.parent).or_default().push(*node);
        }
        let mut order = children.remove(&None)?;
        if order != [Self::ROOT] {
            return None;
        }
        let mut position = 0;
        while let Some(node) = order.get(position).copied() {
            order.extend(children.remove(&Some(node)).unwrap_or_default());
            position += 1;
        }
        children.is_empty().then_some(order)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PrefabNode {
    /// `None` for the root only. It replaces [`ChildOf`](crate::ChildOf), which is
    /// not among the components.
    pub parent: Option<u32>,
    /// Components by id.
    pub components: BTreeMap<String, SavedComponent>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedComponent {
    /// Version of the component when it was saved, see [`Component::migrate`].
    pub version: u32,
    pub enabled: bool,
    pub value: Value,
}

/// Links an entity to the node of the prefab it was made from. Remove it to make
/// the entity independent. If several entities have the same one, after a copy for
/// instance, only the first follows the prefab.
#[derive(Component, Reflect, Default, Clone, Debug, PartialEq)]
#[component(id = "engine.prefab_instance", relation = "detach", always_active)]
pub struct PrefabInstance {
    /// Entity made from the root of the prefab, the same for the whole instance.
    pub root: Entity,
    pub prefab: String,
    pub node: u32,
}

/// Entity of each node in one instance.
type Members = HashMap<u32, Entity>;
