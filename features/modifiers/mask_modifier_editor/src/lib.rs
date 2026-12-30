//! Shows the settings of the modifier "Mask".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks, group_field};

const COMPONENT: &str = "modifier.mask";

#[derive(Default)]
struct MaskEditor;

export_editor_plugin!(MaskEditor);

impl EditorPlugin for MaskEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("mask_modifier_editor", env!("CARGO_PKG_VERSION")).depends_on("mask_modifier")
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
    let threshold = FieldLook::new("threshold", "Threshold");
    ComponentLook::new(COMPONENT, Icon::ModifierMask)
        .named("Mask")
        .added_elsewhere()
        .field(group_field())
        .field(threshold.limits(0.0, 1.0).decimals(2))
        .field(FieldLook::new("is_inverted", "Invert"))
        .field(FieldLook::new("is_smooth", "Cut the faces"))
}
