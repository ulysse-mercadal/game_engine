use crate::entity::Entity;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum EcsError {
    #[error("entity {0:?} does not exist")]
    DeadEntity(Entity),
    #[error(
        "component `{id}` is already registered with another definition ({registered}), got {given}"
    )]
    ComponentConflict {
        id: &'static str,
        registered: &'static str,
        given: &'static str,
    },
}
