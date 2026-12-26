use edit_mesh_types::StoredMesh;
use editor_api::ui_kit::tr;
use editor_api::{FieldLook, WorldView};
use engine_api::Assets;
use engine_api::ecs::Value;
use std::collections::BTreeSet;

/// How to choose the group of vertices that says how much a modifier does, for its field `group`.
pub fn group_field() -> FieldLook {
    FieldLook::new("group", "Group of vertices").choices(group_choices)
}

/// The groups that a setting can name, or none, for [`FieldLook::choices`].
///
/// # Arguments
///
/// * `world` - The scene.
pub fn group_choices(world: WorldView, _: &Value) -> Vec<(String, String)> {
    let nothing = (String::new(), tr("None").to_owned());
    let names = group_names(world).into_iter();
    let names = names.map(|name| (name.clone(), name));
    [nothing].into_iter().chain(names).collect()
}

/// The names of the groups of vertices of all the meshes that can be edited. Those of a single mesh would not be
/// enough: a modifier can be on several objects at once.
///
/// # Arguments
///
/// * `world` - The scene.
pub fn group_names(world: WorldView) -> BTreeSet<String> {
    let Some(assets) = world.resource::<Assets>() else {
        return BTreeSet::new();
    };
    let meshes = assets.names::<StoredMesh>().into_iter();
    let meshes = meshes.filter_map(|name| assets.get::<StoredMesh>(name));
    let names = meshes.flat_map(|mesh| mesh.0.weights().groups().to_vec());
    names.collect()
}
