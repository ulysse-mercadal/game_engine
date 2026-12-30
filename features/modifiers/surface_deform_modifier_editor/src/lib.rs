//! Shows the settings of the modifier "Follow a surface".

mod bound;
mod lesson;

use bound::BoundSurface;
use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{
    ModifierBinding, ModifierBindings, ModifierLook, ModifierLooks, group_field,
};

const COMPONENT: &str = "modifier.surface_deform";

#[derive(Default)]
struct SurfaceDeformEditor;

export_editor_plugin!(SurfaceDeformEditor);

impl EditorPlugin for SurfaceDeformEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("surface_deform_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("surface_deform_modifier")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        registrar.component(look());
        registrar.provide::<ModifierLooks>(Box::new(ModifierLook {
            component: COMPONENT,
            group: ModifierLook::DEFORM,
            lesson: Some(lesson::LESSON),
        }));
        registrar.provide::<ModifierBindings>(Box::new(ModifierBinding::of::<BoundSurface>()));
    }
}

/// How the settings are shown.
fn look() -> ComponentLook {
    let strength = FieldLook::new("strength", "Strength").limits(0.0, 1.0);
    ComponentLook::new(COMPONENT, Icon::ModifierSurfaceDeform)
        .named("Follow a surface")
        .added_elsewhere()
        .field(FieldLook::new("object", "Object"))
        .field(FieldLook::hidden("rest"))
        .field(strength.decimals(2))
        .field(group_field())
        .main(&["object"])
}
