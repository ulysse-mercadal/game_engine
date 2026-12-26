//! What an operation that is a tool would do to the edge under the mouse, before the user presses it.

use crate::operations::{Choice, apply, set};
use crate::pick::{Cage, Picker};
use crate::state::Edited;
use edit_mesh_types::{Domain, EditMesh};
use editor_api::WorldView;
use editor_api::egui::Ui;
use engine_api::ecs::{Resource, Value};
use glam::Vec3;
use mesh_tools_types::Selection;
use modeling_editor_types::{Sketch, Target};
use scene_editor_types::ToolContext;
use std::sync::Arc;

/// What the last frame showed. Doing the operation at each frame would be slow. It is in the session.
#[derive(Resource)]
#[resource(id = "modeling_editor.aimed")]
struct Aimed {
    mesh: Arc<EditMesh>,
    operation: &'static str,
    /// The settings with the edge.
    settings: Value,
    /// The edges that the operation would leave selected, in the mesh.
    lines: Vec<[Vec3; 2]>,
}

/// Shows the lines that an operation would leave if the user clicked. Does nothing for an operation that takes
/// no edge.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `cage` - What the mouse can touch.
/// * `sees_through` - Whether what is behind the mesh can be found.
/// * `edited` - The mesh that the user changes.
/// * `held` - The operation.
pub fn show_aimed(
    ui: &Ui,
    ctx: &mut ToolContext,
    cage: &mut Cage,
    sees_through: bool,
    edited: &Edited,
    held: &Choice,
) {
    let Some(Target::Edge(setting)) = held.entry.target else {
        return;
    };
    let picker = Picker::new(cage, edited, ctx.projection, sees_through);
    let pointer = ctx.view.hover_pos();
    let edge = pointer.and_then(|pointer| picker.at(Domain::Edge, pointer));
    let Some((edge, mut settings)) = edge.zip(held.settings(ctx.world, None)) else {
        return;
    };
    set(&mut settings, setting, edge.into());
    let known = ctx.session.remove::<Aimed>();
    let operation = held.look.id();
    let is_it = |it: &Aimed| {
        Arc::ptr_eq(&it.mesh, &edited.mesh) && it.operation == operation && it.settings == settings
    };
    let aimed = known.filter(is_it).unwrap_or_else(|| Aimed {
        mesh: edited.mesh.clone(),
        operation,
        lines: lines(ctx.world, operation, &settings, &edited.mesh),
        settings,
    });
    let sketch = Sketch::new(ui, ctx, Sketch::DRAWN);
    for line in &aimed.lines {
        sketch.line(line.map(|end| edited.place.transform_point3(end)));
    }
    ctx.session.insert(aimed);
}

/// The edges that an operation would leave selected. Nothing if it cannot be done.
///
/// # Arguments
///
/// * `world` - The scene, which has the operations.
/// * `operation` - The operation.
/// * `settings` - Its settings.
/// * `mesh` - The mesh.
fn lines(world: WorldView, operation: &str, settings: &Value, mesh: &EditMesh) -> Vec<[Vec3; 2]> {
    let Ok(done) = apply(world, operation, settings, mesh) else {
        return Vec::new();
    };
    let selection = Selection::of(&done);
    let edges = selection.elements(Domain::Edge);
    let lines = edges.map(|edge| done.edges()[edge as usize].map(|end| done.position(end)));
    lines.collect()
}
