use crate::ancestors;
use editor_api::WorldView;
use editor_api::ui_kit::tr;
use engine_api::ecs::Entity;
use scene_types::Layer;
use std::collections::BTreeSet;

/// The layers that objects are in, in alphabetical order. The default one is always
/// there, with an empty name.
///
/// # Arguments
///
/// * `world` - The scene.
pub fn layer_names(world: WorldView) -> Vec<String> {
    let used = world.query::<&Layer>();
    let used = used.iter().map(|layer| layer.0.clone());
    let names: BTreeSet<_> = used.chain([String::new()]).collect();
    names.into_iter().collect()
}

/// The name of the layer of an entity, which may come from one of its parents.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `entity` - The entity.
pub fn layer_of(world: WorldView, entity: Entity) -> String {
    let mut line = std::iter::once(entity).chain(ancestors(world, entity));
    let layer = line.find_map(|it| world.get::<Layer>(it).map(|layer| layer.0.clone()));
    layer.unwrap_or_default()
}

/// What the user reads for the name of a layer.
///
/// # Arguments
///
/// * `name` - The name of the layer.
pub fn layer_label(name: &str) -> &str {
    match name {
        "" => tr("Default"),
        name => name,
    }
}
