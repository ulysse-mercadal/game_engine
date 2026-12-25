//! What the user turns off without removing it.

use editor_api::ui_kit::tr;
use editor_api::{Commands, WorldView};
use engine_api::ecs::{Component, Entity, Inactive};
use engine_api::{Batch, Command, EnableComponent, RemoveComponent, SetComponent};
use scene_types::Hidden;

/// Whether the entity itself is hidden, rather than one of its parents.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `entity` - The entity.
pub fn is_hidden(world: WorldView, entity: Entity) -> bool {
    world.is_enabled(entity, Hidden::ID) == Some(true)
}

/// Whether one of some entities is not hidden itself.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `entities` - The entities.
pub fn is_any_visible(world: WorldView, entities: &[Entity]) -> bool {
    entities.iter().any(|entity| !is_hidden(world, *entity))
}

/// Hides entities, or shows them again.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `commands` - What makes the change.
/// * `entities` - The entities.
/// * `hidden` - Whether to hide them.
pub fn set_hidden(world: WorldView, commands: &mut Commands, entities: &[Entity], hidden: bool) {
    let label = if hidden { tr("Hide") } else { tr("Show") };
    mark(world, commands, label, entities, &Hidden, hidden);
}

/// Whether the entity itself is inactive, rather than one of its parents.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `entity` - The entity.
pub fn is_inactive(world: WorldView, entity: Entity) -> bool {
    world.is_enabled(entity, Inactive::ID) == Some(true)
}

/// Whether one of some entities is active itself.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `entities` - The entities.
pub fn is_any_active(world: WorldView, entities: &[Entity]) -> bool {
    entities.iter().any(|entity| !is_inactive(world, *entity))
}

/// Turns entities on or off.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `commands` - What makes the change.
/// * `entities` - The entities.
/// * `active` - Whether to turn them on.
pub fn set_active(world: WorldView, commands: &mut Commands, entities: &[Entity], active: bool) {
    let label = if active { tr("Enable") } else { tr("Disable") };
    mark(world, commands, label, entities, &Inactive, !active);
}

/// Adds a component without content to the entities that need it, or removes it.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `commands` - What makes the change.
/// * `label` - What the user reads for the change.
/// * `entities` - The entities.
/// * `marker` - The component.
/// * `is_marked` - Whether to add it.
fn mark<T: Component>(
    world: WorldView,
    commands: &mut Commands,
    label: &str,
    entities: &[Entity],
    marker: &T,
    is_marked: bool,
) {
    let has = |entity: &Entity| world.is_enabled(*entity, T::ID) == Some(true);
    let changed = entities.iter().filter(|entity| has(entity) != is_marked);
    let changes = changed.map(|entity| -> Box<dyn Command> {
        let is_there = world.is_enabled(*entity, T::ID).is_some();
        match (is_marked, is_there) {
            (true, false) => Box::new(SetComponent::new(*entity, marker)),
            (true, true) => Box::new(EnableComponent {
                entity: *entity,
                component: T::ID.to_owned(),
                enabled: true,
            }),
            (false, _) => Box::new(RemoveComponent::new::<T>(*entity)),
        }
    });
    let changes: Vec<_> = changes.collect();
    if !changes.is_empty() {
        commands.run(label, Batch(changes));
    }
}
