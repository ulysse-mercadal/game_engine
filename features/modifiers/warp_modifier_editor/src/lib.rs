//! Shows the settings of the modifier "Pull between two objects".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks, fade_field, group_field};

const COMPONENT: &str = "modifier.warp";

#[derive(Default)]
struct WarpEditor;

export_editor_plugin!(WarpEditor);

impl EditorPlugin for WarpEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("warp_modifier_editor", env!("CARGO_PKG_VERSION")).depends_on("warp_modifier")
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
    let radius = FieldLook::new("radius", "Radius").unit("m").at_least(0.0);
    ComponentLook::new(COMPONENT, Icon::ModifierWarp)
        .named("Pull between two objects")
        .added_elsewhere()
        .field(FieldLook::new("from", "From"))
        .field(FieldLook::new("to", "To"))
        .field(radius.decimals(3))
        .field(fade_field())
        .field(FieldLook::new("strength", "Strength").decimals(2))
        .field(group_field())
        .main(&["from", "to"])
}
