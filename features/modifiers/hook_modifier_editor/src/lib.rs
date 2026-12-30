//! Shows the settings of the modifier "Hook".

mod add;
mod bound;
mod lesson;
mod marks;

use bound::BoundHook;
use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{
    ModifierBinding, ModifierBindings, ModifierLook, ModifierLooks, fade_field, group_field,
};
use scene_editor_types::ViewMarks;

const COMPONENT: &str = "modifier.hook";

#[derive(Default)]
struct HookEditor;

export_editor_plugin!(HookEditor);

impl EditorPlugin for HookEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("hook_modifier_editor", env!("CARGO_PKG_VERSION")).depends_on("hook_modifier")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        registrar.component(look());
        registrar.provide::<ModifierLooks>(Box::new(ModifierLook {
            component: COMPONENT,
            group: ModifierLook::DEFORM,
            lesson: Some(lesson::LESSON),
        }));
        registrar.provide::<ModifierBindings>(Box::new(ModifierBinding::of::<BoundHook>()));
        registrar.provide::<ViewMarks>(Box::new(marks::HookMarks));
        add::register(registrar);
    }
}

/// How the settings are shown.
fn look() -> ComponentLook {
    let radius = FieldLook::new("radius", "Radius").unit("m").at_least(0.0);
    let strength = FieldLook::new("strength", "Strength").limits(0.0, 1.0);
    ComponentLook::new(COMPONENT, Icon::ModifierHook)
        .named("Hook")
        .added_elsewhere()
        .field(FieldLook::new("object", "Object"))
        .field(FieldLook::hidden("rest"))
        .field(radius.starts_at(1.0).absent("No limit"))
        .field(fade_field())
        .field(strength.decimals(2))
        .field(group_field())
        .main(&["object"])
}
