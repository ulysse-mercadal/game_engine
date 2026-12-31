//! Shows the settings of the modifier "Solidify".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks};

const COMPONENT: &str = "modifier.solidify";

#[derive(Default)]
struct SolidifyEditor;

export_editor_plugin!(SolidifyEditor);

impl EditorPlugin for SolidifyEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("solidify_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("solidify_modifier")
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
    ComponentLook::new(COMPONENT, Icon::ModifierSolidify)
        .named("Solidify")
        .added_elsewhere()
        .field(
            FieldLook::new("thickness", "Thickness")
                .unit("m")
                .decimals(3),
        )
        .field(
            FieldLook::new("offset", "Side")
                .limits(-1.0, 1.0)
                .decimals(2),
        )
        .field(FieldLook::new("fills_rim", "Fill the rim"))
        .main(&["thickness"])
}
