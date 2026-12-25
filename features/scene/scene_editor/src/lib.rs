//! Panels that show the scene: its entities, and what it looks like.

mod drop;
mod edits;
mod hierarchy;
mod marks;
mod orbit;
mod overlay;
mod picking;
mod tools;
mod viewport;

use asset_editor_types::{AssetKind, AssetKinds};
use editor_api::egui::{Key, KeyboardShortcut, Modifiers};
use editor_api::ui_kit::{Icon, Language};
use editor_api::{
    Action, ActionContext, Commands, ComponentLook, CountLabel, CountLabels, EditorPlugin,
    EditorRegistrar, FieldKind, FieldLook, Place, ToolbarParts, Workspace, WorldView,
    export_editor_plugin,
};
use edits::Axis;
use engine_api::Manifest;
use hierarchy::Hierarchy;
use scene_editor_types::{ViewModes, ViewOverlays, ViewTools, is_any_visible, set_hidden};
use scene_types::DRAWN_OBJECTS;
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
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        let workspace = Workspace::new("scene", "Scene", Icon::Scene).order(0);
        registrar.workspace(workspace.with_common_panels());
        registrar.panel("scene.hierarchy", Place::Left, Hierarchy::default());
        registrar.panel("scene.viewport", Place::Center, SceneView::default());
        registrar.panel("scene.game", Place::Center, GameView);
        registrar.extension_point::<ViewModes>();
        registrar.extension_point::<ViewOverlays>();
        registrar.extension_point::<ViewTools>();
        registrar.provide::<ToolbarParts>(Box::new(ToolButtons));
        registrar.provide::<AssetKinds>(Box::new(SceneFiles));
        registrar.provide::<CountLabels>(Box::new(CountLabel {
            count: DRAWN_OBJECTS,
            label: "Drawn objects",
        }));
        looks()
            .into_iter()
            .for_each(|look| registrar.component(look));
        actions()
            .into_iter()
            .for_each(|action| registrar.action(action));
    }
}

/// The scenes of the project, among its files.
struct SceneFiles;

impl AssetKind for SceneFiles {
    fn id(&self) -> &'static str {
        "scene.file"
    }

    fn label(&self) -> &'static str {
        "Scenes"
    }

    fn icon(&self) -> Icon {
        Icon::Scene
    }

    fn extensions(&self, _: WorldView) -> Vec<String> {
        vec!["scene".to_owned()]
    }

    fn can_open(&self) -> bool {
        true
    }

    fn open(&self, path: &str, commands: &mut Commands) {
        commands.open_scene(path);
    }
}

fn looks() -> [ComponentLook; 11] {
    let layers = FieldLook::new("layers", "Visible layers")
        .kind(FieldKind::Layer)
        .absent("All layers")
        .closed();
    let angle = FieldLook::new("field_of_view", "Field of view")
        .kind(FieldKind::Angle)
        .limits(1.0, 179.0)
        .unit("°")
        .decimals(1);
    [
        ComponentLook::new("scene.transform", Icon::Transform)
            .named("Placement")
            .always_on()
            .without_object_icon()
            .field(FieldLook::new("translation", "Position").decimals(3))
            .field(FieldLook::new("rotation", "Rotation"))
            .field(FieldLook::new("scale", "Scale").kind(FieldKind::Scale)),
        ComponentLook::new("scene.mesh_instance", Icon::Mesh)
            .named("Mesh")
            .field(FieldLook::new("mesh", "Mesh"))
            .field(FieldLook::new("material", "Material")),
        ComponentLook::new("scene.camera", Icon::Camera)
            .named("Camera")
            .field(angle)
            .field(FieldLook::new("near", "Near plane").unit("m"))
            .field(FieldLook::new("priority", "Priority"))
            .field(layers),
        // The name is above the components, and the hierarchy shows the links.
        ComponentLook::hidden("scene.name"),
        ComponentLook::hidden("engine.child_of"),
        ComponentLook::hidden("scene.global_transform"),
        // The hierarchy and the top of the properties show these.
        ComponentLook::hidden("scene.hidden"),
        ComponentLook::hidden("scene.layer"),
        ComponentLook::hidden("scene.drawn_meshes"),
        ComponentLook::hidden("engine.inactive"),
        ComponentLook::hidden("engine.scene_number"),
    ]
}

fn actions() -> Vec<Action> {
    let has_selection: fn(&ActionContext) -> bool = |ctx| ctx.selection.main().is_some();
    let has_several: fn(&ActionContext) -> bool = |ctx| ctx.selection.entities().len() > 1;
    let align = |id, label, run| Action {
        id,
        label,
        icon: None,
        shortcut: None,
        workspace: None,
        is_enabled: has_several,
        run,
    };
    vec![
        Action {
            id: "scene.add_entity",
            label: "New object",
            icon: Some(Icon::Add),
            shortcut: Some(KeyboardShortcut::new(
                Modifiers::COMMAND.plus(Modifiers::SHIFT),
                Key::N,
            )),
            workspace: None,
            is_enabled: |_| true,
            run: |ctx| edits::add_entity(ctx.commands, None),
        },
        Action {
            id: "scene.duplicate",
            label: "Duplicate",
            icon: Some(Icon::Duplicate),
            shortcut: Some(edits::DUPLICATE),
            workspace: None,
            is_enabled: has_selection,
            run: |ctx| edits::duplicate(ctx.commands, ctx.selection.entities()),
        },
        Action {
            id: "scene.group",
            label: "Make a group",
            icon: Some(Icon::Group),
            shortcut: Some(edits::GROUP),
            workspace: None,
            is_enabled: has_selection,
            run: |ctx| edits::group(ctx.world, ctx.commands, ctx.selection.entities()),
        },
        align("scene.align_x", Axis::X.label(), |ctx| {
            align_to_main(ctx, Axis::X)
        }),
        align("scene.align_y", Axis::Y.label(), |ctx| {
            align_to_main(ctx, Axis::Y)
        }),
        align("scene.align_z", Axis::Z.label(), |ctx| {
            align_to_main(ctx, Axis::Z)
        }),
        Action {
            id: "scene.hide",
            label: "Hide or show",
            icon: Some(Icon::Hidden),
            shortcut: Some(KeyboardShortcut::new(Modifiers::NONE, Key::H)),
            workspace: None,
            is_enabled: has_selection,
            run: |ctx| {
                let entities = ctx.selection.entities();
                let hides = is_any_visible(ctx.world, entities);
                set_hidden(ctx.world, ctx.commands, entities, hides);
            },
        },
        Action {
            id: "scene.delete",
            label: "Delete",
            icon: Some(Icon::Delete),
            shortcut: Some(KeyboardShortcut::new(Modifiers::NONE, Key::Delete)),
            workspace: None,
            is_enabled: has_selection,
            run: |ctx| edits::delete(ctx.commands, ctx.selection.entities()),
        },
    ]
}

fn align_to_main(ctx: &mut ActionContext, axis: Axis) {
    edits::align(ctx.world, ctx.commands, ctx.selection.entities(), axis);
}
