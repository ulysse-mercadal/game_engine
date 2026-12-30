//! Shows the settings of the modifier "Mesh cage".

mod bound;
mod lesson;

use bound::BoundCage;
use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{
    ModifierBinding, ModifierBindings, ModifierLook, ModifierLooks, group_field,
};

const COMPONENT: &str = "modifier.mesh_deform";

#[derive(Default)]
struct MeshDeformEditor;

export_editor_plugin!(MeshDeformEditor);

impl EditorPlugin for MeshDeformEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("mesh_deform_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("mesh_deform_modifier")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        registrar.component(look());
        registrar.provide::<ModifierLooks>(Box::new(ModifierLook {
            component: COMPONENT,
            group: ModifierLook::DEFORM,
            lesson: Some(lesson::LESSON),
        }));
        registrar.provide::<ModifierBindings>(Box::new(ModifierBinding::of::<BoundCage>()));
    }
}

/// How the settings are shown.
fn look() -> ComponentLook {
    let strength = FieldLook::new("strength", "Strength").limits(0.0, 1.0);
    ComponentLook::new(COMPONENT, Icon::ModifierMeshDeform)
        .named("Mesh cage")
        .added_elsewhere()
        .field(FieldLook::new("cage", "Cage"))
        .field(FieldLook::hidden("rest"))
        .field(strength.decimals(2))
        .field(group_field())
        .main(&["cage"])
}
