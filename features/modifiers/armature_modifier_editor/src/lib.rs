//! Shows the settings of the modifier "Bones".

mod bound;
mod lesson;

use bound::BoundArmature;
use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{
    ModifierBinding, ModifierBindings, ModifierLook, ModifierLooks, group_field,
};

const COMPONENT: &str = "modifier.armature";

#[derive(Default)]
struct ArmatureEditor;

export_editor_plugin!(ArmatureEditor);

impl EditorPlugin for ArmatureEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("armature_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("armature_modifier")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        registrar.component(look());
        registrar.provide::<ModifierLooks>(Box::new(ModifierLook {
            component: COMPONENT,
            group: ModifierLook::DEFORM,
            lesson: Some(lesson::LESSON),
        }));
        registrar.provide::<ModifierBindings>(Box::new(ModifierBinding::of::<BoundArmature>()));
    }
}

/// How the settings are shown.
fn look() -> ComponentLook {
    let uses = FieldLook::new("uses", "Follow the bones by").variants(&[
        ("Groups", "Groups with their names"),
        ("Distance", "Distance"),
    ]);
    ComponentLook::new(COMPONENT, Icon::Bone)
        .named("Bones")
        .added_elsewhere()
        .field(FieldLook::new("skeleton", "Skeleton"))
        .field(FieldLook::hidden("bones"))
        .field(uses)
        .field(
            FieldLook::new("reach", "Reach of the bones")
                .unit("m")
                .at_least(0.0),
        )
        .field(FieldLook::new("keeps_volume", "Keep the volume"))
        .field(group_field())
        .main(&["skeleton"])
}
