//! Shows the settings of the modifier "Free deformation".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks, group_choices};

const COMPONENT: &str = "modifier.free_deform";

#[derive(Default)]
struct FreeDeformEditor;

export_editor_plugin!(FreeDeformEditor);

impl EditorPlugin for FreeDeformEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("free_deform_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("free_deform_modifier")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        registrar.component(look());
        registrar.provide::<ModifierLooks>(Box::new(ModifierLook {
            component: COMPONENT,
            group: ModifierLook::DEFORM,
            lesson: Some(lesson::LESSON),
        }));
    }
}

/// How the settings are shown.
fn look() -> ComponentLook {
    ComponentLook::new(COMPONENT, Icon::ModifierFreeDeform)
        .named("Free deformation")
        .added_elsewhere()
        .field(FieldLook::new("anchors", "Group of the anchors").choices(group_choices))
        .field(FieldLook::new("repeat", "Iterations").limits(1.0, 200.0))
        .main(&["anchors"])
}
