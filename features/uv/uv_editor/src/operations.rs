use crate::shape::{Edited, shown_faces};
use editor_api::ui_kit::tr;
use editor_api::{ActionSettings, PanelContext, WorldView};
use engine_api::Extensions;
use modeling_editor_types::{
    KeptSettings, LastOperation, Operate, OperationEntry, OperationLook, OperationLooks,
    OperationMenu, RunningOperation, base_of, find_operation,
};

/// An operation that is done in the background, before the action that gives its result to the mesh.
pub struct Running {
    pub action: Operate,
    pub work: RunningOperation,
}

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
) -> Result<Running, String> {
    let missing = || tr("The operation is not there anymore").to_owned();
    let kind = find_operation(ctx.world, look.id()).ok_or_else(missing)?;
    let descriptor = kind.call(|kind| kind.descriptor()).ok_or_else(missing)?;
    let kept = ctx.session.get::<KeptSettings>();
    let settings = look.first_settings(&descriptor, entry, kept);
    let action = Operate {
        object: Some(edited.object),
        kind: look.id().to_owned(),
        settings: ActionSettings(settings.ok_or_else(missing)?),
        faces: Some(shown_faces(&edited.mesh)),
        ..Operate::default()
    };
    let base = base_of(&edited.mesh, action.faces.as_deref());
    let operation = LastOperation {
        settings: action.settings.0.clone(),
        label: entry.label,
        base: base.map_err(|error| error.to_string())?,
        result: edited.mesh.clone(),
        before: Some(edited.mesh.clone()),
        path: edited.path.clone(),
        look,
    };
    let work = RunningOperation::start(ctx.world, operation)?;
    Ok(Running { action, work })
}
