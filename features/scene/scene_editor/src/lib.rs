//! Panels that show the scene: its entities, and what it looks like.

mod actions;
mod drop;
mod hierarchy;
mod marks;
mod orbit;
mod overlay;
mod picking;
mod tools;
mod view_bar;
mod viewport;

use asset_editor_types::{AssetKind, AssetKinds};
use editor_api::ui_kit::{Icon, Language};
use editor_api::{
    Commands, ComponentLook, CountLabel, CountLabels, EditorPlugin, EditorRegistrar, FieldKind,
    FieldLook, Place, ToolbarParts, Workspace, WorkspaceGroup, WorldView, export_editor_plugin,
};
use engine_api::Manifest;
use hierarchy::Hierarchy;
use scene_editor_types::{
    ViewBoxes, ViewButtons, ViewDisplays, ViewMenuParts, ViewModes, ViewOverlays, ViewTools,
};
use scene_types::{DRAWN_OBJECTS, IMAGE_MEMORY};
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
        let workspace = Workspace::new("scene", "Scene", Icon::Scene)
            .group(WorkspaceGroup::Game)
            .order(0);
        registrar.workspace(workspace.with_common_panels());
        registrar.panel("scene.hierarchy", Place::Left, Hierarchy::default());
        registrar.panel("scene.viewport", Place::Center, SceneView::default());
        registrar.panel("scene.game", Place::Center, GameView);
        registrar.extension_point::<ViewModes>();
        registrar.extension_point::<ViewOverlays>();
        registrar.extension_point::<ViewButtons>();
        registrar.extension_point::<ViewDisplays>();
        registrar.extension_point::<ViewMenuParts>();
        registrar.extension_point::<ViewBoxes>();
        registrar.extension_point::<ViewTools>();
        registrar.provide::<ToolbarParts>(Box::new(ToolButtons));
        registrar.provide::<AssetKinds>(Box::new(SceneFiles));
        registrar.provide::<CountLabels>(Box::new(CountLabel {
            count: DRAWN_OBJECTS,
            label: "Drawn objects",
        }));
        registrar.provide::<CountLabels>(Box::new(CountLabel {
            count: IMAGE_MEMORY,
            label: "Memory of the images (KB)",
        }));
        looks()
            .into_iter()
            .for_each(|look| registrar.component(look));
        actions::register(registrar);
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

/// How the panels show the components of the scene.
///
/// Those that are hidden are shown elsewhere, or are not for the user. The name is above the
/// components, and the hierarchy shows the links. The hierarchy and the top of the properties
/// show what is hidden or inactive, and the layer.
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
        ComponentLook::hidden("scene.name"),
        ComponentLook::hidden("engine.child_of"),
        ComponentLook::hidden("scene.global_transform"),
        ComponentLook::hidden("scene.hidden"),
        ComponentLook::hidden("scene.layer"),
        ComponentLook::hidden("scene.drawn_meshes"),
        ComponentLook::hidden("engine.inactive"),
        ComponentLook::hidden("engine.scene_number"),
    ]
}
