//! Shows the settings of the modifier "Edit the normals".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks, group_field};

const COMPONENT: &str = "modifier.normal_edit";

#[derive(Default)]
struct NormalEditEditor;

export_editor_plugin!(NormalEditEditor);

impl EditorPlugin for NormalEditEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("normal_edit_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("normal_edit_modifier")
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
    let shapes = &[("Round", "A ball"), ("Flat", "Flat, towards the object")];
    let mixing = &[
        ("Replace", "Replace"),
        ("Add", "Add"),
        ("Subtract", "Subtract"),
        ("Multiply", "Multiply"),
    ];
    let strength = FieldLook::new("strength", "Strength").limits(0.0, 1.0);
    ComponentLook::new(COMPONENT, Icon::ModifierNormalEdit)
        .named("Edit the normals")
        .added_elsewhere()
        .field(FieldLook::new("shape", "Light sees").variants(shapes))
        .field(FieldLook::new("object", "Object"))
        .field(FieldLook::new("mixing", "Mixing").variants(mixing))
        .field(strength.decimals(2))
        .field(group_field())
        .main(&["shape", "object", "strength"])
}
