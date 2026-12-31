//! Shows the settings of the modifier "Skin".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks};

const COMPONENT: &str = "modifier.skin";

#[derive(Default)]
struct SkinEditor;

export_editor_plugin!(SkinEditor);

impl EditorPlugin for SkinEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("skin_modifier_editor", env!("CARGO_PKG_VERSION")).depends_on("skin_modifier")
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
    let radius = FieldLook::new("radius", "Radius").unit("m").at_least(0.0);
    let branches = FieldLook::new("branch_smoothing", "Smooth the branches");
    ComponentLook::new(COMPONENT, Icon::ModifierSkin)
        .named("Skin")
        .added_elsewhere()
        .field(radius.decimals(3))
        .field(branches.limits(0.0, 1.0).decimals(2))
        .field(FieldLook::new("is_smooth", "Smooth shading"))
        .main(&["radius", "branch_smoothing"])
}
