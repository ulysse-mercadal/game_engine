//! Which objects an action changes.

use edit_mesh_types::EditableMesh;
use editor_api::ui_kit::tr;
use editor_api::{ActionContext, ActionError};
use engine_api::ecs::{Entity, World};
use scene_types::MeshInstance;
use std::collections::HashSet;

/// The objects that an action is for, without those that have no mesh. Each one is there once.
///
/// # Arguments
///
/// * `ctx` - What the action knows.
/// * `given` - Those of its settings. The selected ones if there is none.
///
/// # Errors
///
/// Fails if none has a mesh, or if one is gone.
pub fn with_mesh(ctx: &ActionContext, given: &[Entity]) -> Result<Vec<Entity>, ActionError> {
    let mut objects = ctx.objects(given)?;
    let mut known = HashSet::new();
    objects.reverse();
    objects.retain(|object| {
        let is_edited = ctx.world.get::<EditableMesh>(*object).is_some();
        let has_mesh = is_edited || ctx.world.get::<MeshInstance>(*object).is_some();
        has_mesh && known.insert(*object)
    });
    objects.reverse();
    match objects.is_empty() {
        true => Err(ActionError::new(tr("The object has no mesh"))),
        false => Ok(objects),
    }
}

/// The objects that have a mesh.
///
/// # Arguments
///
/// * `world` - Where they are.
/// * `path` - The one of the mesh.
pub fn users(world: &World, path: &str) -> Vec<Entity> {
    let objects = world.query::<(Entity, &EditableMesh)>();
    let users = objects.iter().filter(|(_, mesh)| mesh.path == path);
    users.map(|(user, _)| user).collect()
}

/// The same as [`with_mesh`] for an action between the last object and the others.
///
/// # Arguments
///
/// * `ctx` - What the action knows.
/// * `given` - Those of its settings. The selected ones if there is none.
///
/// # Errors
///
/// Fails if the last one has no mesh, if it is alone, or if one is gone.
pub fn several_with_mesh(
    ctx: &ActionContext,
    given: &[Entity],
) -> Result<Vec<Entity>, ActionError> {
    let objects = with_mesh(ctx, given)?;
    if ctx.objects(given)?.last() != objects.last() {
        return Err(ActionError::new(tr("The object has no mesh")));
    }
    match objects.len() {
        1 => Err(ActionError::new(tr("Select several objects first"))),
        _ => Ok(objects),
    }
}
