//! Shows the settings of the modifier "Build".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks};

const COMPONENT: &str = "modifier.build";

#[derive(Default)]
struct BuildEditor;

export_editor_plugin!(BuildEditor);

impl EditorPlugin for BuildEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("build_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("build_modifier")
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
    let seconds = |name, label| FieldLook::new(name, label).unit("s").decimals(2);
    ComponentLook::new(COMPONENT, Icon::ModifierBuild)
        .named("Build")
        .added_elsewhere()
        .field(seconds("moment", "Moment"))
        .field(seconds("starts_at", "Start"))
        .field(seconds("duration", "Duration").at_least(0.0))
        .field(FieldLook::new("is_reversed", "Reversed"))
        .field(FieldLook::new("is_random", "Random order"))
        .field(FieldLook::new("seed", "Seed"))
        .main(&["moment", "starts_at", "duration"])
        .group("Order", &["is_reversed", "is_random", "seed"])
}
