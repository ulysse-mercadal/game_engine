//! Shows the settings of the modifier "Subdivision".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks};

const COMPONENT: &str = "modifier.subdivision";

#[derive(Default)]
struct SubdivisionEditor;

export_editor_plugin!(SubdivisionEditor);

impl EditorPlugin for SubdivisionEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("subdivision_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("subdivision_modifier")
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

fn look() -> ComponentLook {
    ComponentLook::new(COMPONENT, Icon::ModifierSubdivision)
        .named("Subdivision")
        .added_elsewhere()
        .field(FieldLook::new("levels", "Levels").limits(0.0, 6.0))
        .field(FieldLook::new("is_simple", "Keep the shape"))
        .main(&["levels"])
}
