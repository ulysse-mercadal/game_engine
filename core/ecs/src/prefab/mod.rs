//! Models that entities are made from, and that they keep following.

mod changes;
mod instance;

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
}

impl Prefab {
    /// Number of the node at the top of the tree.
    pub const ROOT: u32 = 0;

    /// What stands for a node inside of the components of a prefab.
    pub fn reference(node: u32) -> Entity {
        Entity::new(node, 0)
    }
}

/// Components of a node, by id.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PrefabNode {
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
/// the entity independent.
#[derive(Component, Reflect, Default, Clone, Debug, PartialEq)]
#[component(id = "engine.prefab_instance")]
pub struct PrefabInstance {
    pub prefab: String,
    pub node: u32,
    /// Entity made from the root of the prefab, the same for the whole instance.
    pub root: Entity,
}

/// Entity of each node in one instance.
type Members = HashMap<u32, Entity>;
