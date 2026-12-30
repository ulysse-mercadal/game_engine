//! Shows the settings of the modifier "Wireframe".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks};

const COMPONENT: &str = "modifier.wireframe";

#[derive(Default)]
struct WireframeEditor;

export_editor_plugin!(WireframeEditor);

impl EditorPlugin for WireframeEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("wireframe_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("wireframe_modifier")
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
    ComponentLook::new(COMPONENT, Icon::ModifierWireframe)
        .named("Wireframe")
        .added_elsewhere()
        .field(
            FieldLook::new("thickness", "Thickness")
                .unit("m")
                .at_least(0.0)
                .decimals(3),
        )
        .field(FieldLook::new("replaces", "Remove the faces"))
        .main(&["thickness"])
}
