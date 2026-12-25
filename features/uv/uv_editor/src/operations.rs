use crate::shape::{Edited, shown_faces};
use edit_mesh_types::EditMesh;
use editor_api::ui_kit::tr;
use editor_api::{PanelContext, WorldView};
use engine_api::Extensions;
use mesh_tools_types::Selection;
use modeling_editor_types::{
    KeptSettings, LastOperation, OperationEntry, OperationLook, OperationLooks, OperationMenu,
    RunningOperation, find_operation,
};
use std::sync::Arc;

/// The lines of a menu, with the operation of each one. Those whose operation is gone are left out.
///
/// # Arguments
///
/// * `world` - The scene, which has the operations.
/// * `extensions` - What the plugins bring to the editor.
/// * `menu` - The menu to fill.
pub fn entries(
    world: WorldView,
    extensions: &Extensions,
    menu: &OperationMenu,
) -> Vec<(OperationLook, OperationEntry)> {
    let looks = extensions.get::<OperationLooks>();
    let looks = looks.filter_map(|look| look.call(OperationLook::clone));
    let is_there = |entry: &OperationEntry| entry.menu.is_some_and(|it| it.id == menu.id);
    let entries = looks.flat_map(|look| {
        let entries = look.entries.clone().into_iter().filter(is_there);
        entries.map(move |entry| (look.clone(), entry))
    });
    let entries = entries.filter(|(look, _)| find_operation(world, look.id()).is_some());
    entries.collect()
}

/// Does an operation to the faces that the panel shows, with the settings of a menu line. What is
/// selected on the model stays selected.
///
/// # Arguments
///
/// * `ctx` - What the editor gives to the panel.
/// * `edited` - The mesh to change.
/// * `look` - The operation.
/// * `entry` - The line that the user chose.
///
/// # Errors
///
/// Fails if the plugin of the operation is not there.
pub fn start(
    ctx: &PanelContext,
    edited: &Edited,
    look: OperationLook,
    entry: &OperationEntry,
) -> Result<RunningOperation, String> {
    let missing = || tr("The operation is not there anymore").to_owned();
    let kind = find_operation(ctx.world, look.id()).ok_or_else(missing)?;
    let descriptor = kind.call(|kind| kind.descriptor()).ok_or_else(missing)?;
    let kept = ctx.session.get::<KeptSettings>();
    let settings = look.first_settings(&descriptor, entry, kept);
    let operation = LastOperation {
        settings: settings.ok_or_else(missing)?,
        label: entry.label,
        base: with_shown_faces(&edited.mesh),
        result: edited.mesh.clone(),
        before: Some(edited.mesh.clone()),
        path: edited.path.clone(),
        look,
    };
    RunningOperation::start(ctx.world, operation)
}

/// The mesh with the faces that the panel shows selected, for an operation to be done to them.
///
/// # Arguments
///
/// * `mesh` - The mesh as the user sees it.
fn with_shown_faces(mesh: &EditMesh) -> Arc<EditMesh> {
    let mut base = mesh.clone();
    let faces = shown_faces(mesh);
    Selection::of_faces(mesh, |face| faces.binary_search(&face).is_ok()).write(&mut base);
    Arc::new(base)
}
