//! Tells the engine which mesh is edited, to not draw what the user hid.

use editor_api::{Previewer, WorldView};
use engine_api::Command;
use modeling_types::MeshInEdit;

/// What tells which mesh is edited. `None` if the engine knows it already.
///
/// It is for a preview, which stays. If it was held, the hidden faces would come back while the editor changes
/// something else.
///
/// # Arguments
///
/// * `world` - The one with the mesh.
/// * `path` - The file of the mesh. `None` if the user changes none.
pub fn change(world: WorldView, path: Option<String>) -> Option<MeshInEdit> {
    let new = MeshInEdit(path);
    let known = world.resource::<MeshInEdit>()?;
    (*known != new).then_some(new)
}

/// What draws the whole mesh again. Empty if it is drawn.
///
/// # Arguments
///
/// * `world` - The one with the mesh.
pub fn take_back(world: WorldView) -> Vec<Box<dyn Command>> {
    let change = change(world, None).into_iter();
    let change = change.map(|it| Box::new(it) as Box<dyn Command>);
    change.collect()
}

/// Draws the whole mesh when the scene is saved or played.
pub struct WholeMesh;

impl Previewer for WholeMesh {
    fn take_back(&self, world: WorldView) -> Vec<Box<dyn Command>> {
        take_back(world)
    }
}
