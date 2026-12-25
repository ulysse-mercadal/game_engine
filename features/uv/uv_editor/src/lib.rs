//! Shows and changes the texture coordinates of the mesh that is edited, over its image.

mod actions;
mod changes;
mod draw;
mod gesture;
mod looks;
mod motion;
mod operations;
mod panel;
mod shape;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{EditorPlugin, EditorRegistrar, Place, Workspace, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{MODELING, OperationLooks};
use panel::UvPanel;

/// Id of the workspace, and of its panel.
const WORKSPACE: &str = "uv.editing";
const PANEL: &str = "uv.map";

#[derive(Default)]
struct UvEditor;

export_editor_plugin!(UvEditor);

impl EditorPlugin for UvEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("uv_editor", env!("CARGO_PKG_VERSION")).depends_on("uv")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        actions::register(registrar);
        for look in looks::looks() {
            registrar.provide::<OperationLooks>(Box::new(look));
        }
        registrar.workspace(
            Workspace::new(WORKSPACE, "UV", Icon::Grid)
                .order(15)
                .with_tools_of(MODELING)
                .with_common_actions()
                .panel("scene.viewport", Place::Center)
                .split_panel(PANEL, Place::Left, 0.5)
                .panel("scene.hierarchy", Place::Right)
                .split_panel("modeling.operation", Place::Below("scene.hierarchy"), 0.45)
                .panel("material.material", Place::Right),
        );
        registrar.workspace_panel(PANEL, UvPanel::default());
    }
}
