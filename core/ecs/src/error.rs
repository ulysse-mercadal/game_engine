use crate::entity::Entity;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum EcsError {
    #[error("entity {0:?} does not exist")]
    DeadEntity(Entity),
    #[error("entity {0:?} cannot be restored, its index is in use")]
    IndexInUse(Entity),
    #[error("entity {0:?} cannot be restored, it is out of range")]
    InvalidEntity(Entity),
    #[error("component `{id}` is already registered by another type ({registered}), got {given}")]
    ComponentConflict {
        id: &'static str,
        registered: &'static str,
        given: &'static str,
    },
    /// Only happens while the world is closed, see
    /// [`World::set_closed`](crate::World::set_closed).
    #[error("component `{0}` was not declared by any plugin")]
    Undeclared(&'static str),
    #[error("component `{0}` already belongs to another group")]
    GroupConflict(&'static str),
    #[error("component `{0}` is listed twice in the same group")]
    RepeatedInGroup(&'static str),
    #[error("the target {0:?} of the relation does not exist")]
    DeadTarget(Entity),
    #[error("entity {source_entity:?} cannot depend on {target:?}, which already depends on it")]
    RelationCycle {
        source_entity: Entity,
        target: Entity,
    },
    #[error("component `{0}` is unknown")]
    UnknownComponent(String),
    #[error("prefab `{0}` does not exist")]
    UnknownPrefab(String),
    #[error("the nodes of a prefab must form a single tree, from node 0")]
    PrefabNotATree,
    #[error("prefab `{0}` cannot be made from a part of one of its instances")]
    PrefabInsideItself(String),
    #[error("the value of component `{id}` is not valid: {message}")]
    InvalidValue { id: String, message: String },
    #[error("the data of component `{id}` cannot be kept: {message}")]
    Migration { id: &'static str, message: String },
    /// The same type with other fields or another version, after a plugin reload.
    #[error(
        "component `{id}` changed, its data must be migrated first (from version {registered} to {given})"
    )]
    ComponentOutdated {
        id: &'static str,
        registered: u32,
        given: u32,
    },
}
