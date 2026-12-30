//! Shows the settings of the modifier "Weld".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks};

const COMPONENT: &str = "modifier.weld";

#[derive(Default)]
struct WeldEditor;

export_editor_plugin!(WeldEditor);

impl EditorPlugin for WeldEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("weld_modifier_editor", env!("CARGO_PKG_VERSION")).depends_on("weld_modifier")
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
    ComponentLook::new(COMPONENT, Icon::ModifierWeld)
        .named("Weld")
        .added_elsewhere()
        .field(
            FieldLook::new("distance", "Merge closer than")
                .unit("m")
                .at_least(0.0)
                .decimals(4),
        )
        .main(&["distance"])
}
