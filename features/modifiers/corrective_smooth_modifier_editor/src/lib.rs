//! Shows the settings of the modifier "Corrective smoothing".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks, group_field};

const COMPONENT: &str = "modifier.corrective_smooth";

#[derive(Default)]
struct CorrectiveSmoothEditor;

export_editor_plugin!(CorrectiveSmoothEditor);

impl EditorPlugin for CorrectiveSmoothEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new(
            "corrective_smooth_modifier_editor",
            env!("CARGO_PKG_VERSION"),
        )
        .depends_on("corrective_smooth_modifier")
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
    let strength = FieldLook::new("factor", "Strength").limits(0.0, 1.0);
    ComponentLook::new(COMPONENT, Icon::ModifierCorrectiveSmooth)
        .named("Corrective smoothing")
        .added_elsewhere()
        .field(strength.decimals(2))
        .field(FieldLook::new("repeat", "Iterations").limits(0.0, 1_000.0))
        .field(FieldLook::new("keeps_borders", "Keep the borders"))
        .field(group_field())
        .main(&["factor", "repeat"])
}
