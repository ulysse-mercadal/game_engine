//! Shows the settings of the modifier "Boolean".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks};

const COMPONENT: &str = "modifier.boolean";

#[derive(Default)]
struct BooleanEditor;

export_editor_plugin!(BooleanEditor);

impl EditorPlugin for BooleanEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("boolean_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("boolean_modifier")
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
    ComponentLook::new(COMPONENT, Icon::ModifierBoolean)
        .named("Boolean")
        .added_elsewhere()
        .field(FieldLook::new("operation", "Operation").variants(&[
            ("Difference", "Difference"),
            ("Union", "Union"),
            ("Intersection", "Intersection"),
        ]))
        .field(FieldLook::new("object", "Other object"))
        .main(&["operation"])
}
