//! Shows the settings of the modifier "Project the UVs".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{
    ComponentLook, EditorPlugin, EditorRegistrar, FieldKind, FieldLook, export_editor_plugin,
};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks};

const COMPONENT: &str = "modifier.uv_project";

#[derive(Default)]
struct UvProjectEditor;

export_editor_plugin!(UvProjectEditor);

impl EditorPlugin for UvProjectEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("uv_project_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("uv_project_modifier")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        registrar.component(look());
        registrar.provide::<ModifierLooks>(Box::new(ModifierLook {
            component: COMPONENT,
            group: ModifierLook::DATA,
            lesson: Some(lesson::LESSON),
        }));
    }
}

/// How the settings are shown.
fn look() -> ComponentLook {
    let angle = FieldLook::new("angle", "Angle of view").kind(FieldKind::Angle);
    let angle = angle.limits(1.0, 179.0).unit("°").decimals(1);
    ComponentLook::new(COMPONENT, Icon::ModifierUvProject)
        .named("Project the UVs")
        .added_elsewhere()
        .field(FieldLook::new("projectors", "Projectors"))
        .field(FieldLook::new("map", "UV map"))
        .field(angle.starts_at(45.0).absent("None"))
        .field(FieldLook::new("size", "Size").decimals(3))
        .field(
            FieldLook::new("ratio", "Width / height")
                .at_least(0.001)
                .decimals(3),
        )
        .main(&["projectors"])
        .group("Image", &["angle", "size", "ratio"])
}
