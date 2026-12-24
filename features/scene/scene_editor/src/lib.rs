//! Panels that show the scene: its entities, and what it looks like.

mod edits;
mod hierarchy;
mod orbit;
mod overlay;
mod picking;
mod tools;
mod viewport;

use editor_api::egui::{Key, KeyboardShortcut, Modifiers};
use editor_api::ui_kit::Icon;
use editor_api::{
    Action, ComponentLook, EditorPlugin, EditorRegistrar, FieldKind, FieldLook, Place,
    ToolbarParts, export_editor_plugin,
};
use engine_api::Manifest;
use hierarchy::Hierarchy;
use scene_editor_types::{ViewModes, ViewOverlays, ViewTools};
use tools::ToolButtons;
use viewport::{GameView, SceneView};

#[derive(Default)]
struct SceneEditor;

export_editor_plugin!(SceneEditor);

impl EditorPlugin for SceneEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("scene_editor", env!("CARGO_PKG_VERSION")).depends_on("scene")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.panel("scene.hierarchy", Place::Left, Hierarchy::default());
        registrar.panel("scene.viewport", Place::Center, SceneView::default());
        registrar.panel("scene.game", Place::Center, GameView);
        registrar.extension_point::<ViewModes>();
        registrar.extension_point::<ViewOverlays>();
        registrar.extension_point::<ViewTools>();
        registrar.provide::<ToolbarParts>(Box::new(ToolButtons));
        looks()
            .into_iter()
            .for_each(|look| registrar.component(look));
        actions()
            .into_iter()
            .for_each(|action| registrar.action(action));
    }
}

fn looks() -> [ComponentLook; 6] {
    let angle = FieldLook::new("field_of_view", "Champ")
        .kind(FieldKind::Angle)
        .limits(1.0, 179.0)
        .unit("°")
        .decimals(1);
    [
        ComponentLook::new("scene.transform", Icon::Transform)
            .always_on()
            .field(FieldLook::new("translation", "Position").decimals(3))
            .field(FieldLook::new("rotation", "Rotation"))
            .field(FieldLook::new("scale", "Échelle")),
        ComponentLook::new("scene.mesh_instance", Icon::Mesh)
            .field(FieldLook::new("mesh", "Maillage"))
            .field(FieldLook::new("material", "Matériau")),
        ComponentLook::new("scene.camera", Icon::Camera)
            .field(angle)
            .field(FieldLook::new("near", "Plan proche").unit("m"))
            .field(FieldLook::new("priority", "Priorité")),
        // The name is above the components, and the hierarchy shows the links.
        ComponentLook::hidden("scene.name"),
        ComponentLook::hidden("engine.child_of"),
        ComponentLook::hidden("scene.global_transform"),
    ]
}

fn actions() -> [Action; 2] {
    [
        Action {
            id: "scene.add_entity",
            label: "Nouvel objet",
            icon: Some(Icon::Add),
            shortcut: Some(KeyboardShortcut::new(Modifiers::COMMAND, Key::N)),
            is_enabled: |_| true,
            run: |ctx| edits::add_entity(ctx.commands, None),
        },
        Action {
            id: "scene.delete",
            label: "Supprimer",
            icon: Some(Icon::Delete),
            shortcut: Some(KeyboardShortcut::new(Modifiers::NONE, Key::Delete)),
            is_enabled: |ctx| ctx.selection.main().is_some(),
            run: |ctx| edits::delete(ctx.commands, ctx.selection.entities()),
        },
    ]
}
