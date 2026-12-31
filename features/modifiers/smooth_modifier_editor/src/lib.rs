//! Shows the settings of the modifier "Smoothing".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks};

const COMPONENT: &str = "modifier.smooth";

#[derive(Default)]
struct SmoothEditor;

export_editor_plugin!(SmoothEditor);

impl EditorPlugin for SmoothEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("smooth_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("smooth_modifier")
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

fn look() -> ComponentLook {
    ComponentLook::new(COMPONENT, Icon::ModifierSmooth)
        .named("Smoothing")
        .added_elsewhere()
        .field(
            FieldLook::new("factor", "Strength")
                .limits(0.0, 1.0)
                .decimals(2),
        )
        .field(FieldLook::new("repeat", "Iterations").limits(0.0, 1_000.0))
        .main(&["factor", "repeat"])
}
