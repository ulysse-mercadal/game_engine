//! Shows the settings of the modifier "Decimate".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{
    ComponentLook, EditorPlugin, EditorRegistrar, FieldKind, FieldLook, export_editor_plugin,
};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks};

const COMPONENT: &str = "modifier.decimate";

#[derive(Default)]
struct DecimateEditor;

export_editor_plugin!(DecimateEditor);

impl EditorPlugin for DecimateEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("decimate_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("decimate_modifier")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        registrar.component(look());
        registrar.provide::<ModifierLooks>(Box::new(ModifierLook {
            component: COMPONENT,
            group: ModifierLook::GENERATE,
            lesson: Some(lesson::LESSON),
        }));
    }
}

/// How the settings are shown.
fn look() -> ComponentLook {
    ComponentLook::new(COMPONENT, Icon::ModifierDecimate)
        .named("Decimate")
        .added_elsewhere()
        .field(
            FieldLook::new("method", "Method")
                .variants(&[("Collapse", "Remove edges"), ("Planar", "Join flat faces")]),
        )
        .field(
            FieldLook::new("ratio", "Triangles that stay")
                .limits(0.0, 1.0)
                .decimals(3),
        )
        .field(FieldLook::new("triangulate", "Only triangles"))
        .field(
            FieldLook::new("angle", "Largest angle of flat faces")
                .kind(FieldKind::Angle)
                .limits(0.0, 180.0)
                .unit("°")
                .decimals(1),
        )
        .main(&["method"])
}
