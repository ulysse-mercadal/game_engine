//! Shows the settings of the modifier "Mix the weights".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks, group_choices, group_field};

const COMPONENT: &str = "modifier.weight_mix";

#[derive(Default)]
struct WeightMixEditor;

export_editor_plugin!(WeightMixEditor);

impl EditorPlugin for WeightMixEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("weight_mix_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("weight_mix_modifier")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        registrar.component(look());
        registrar.provide::<ModifierLooks>(Box::new(ModifierLook {
            component: COMPONENT,
            group: ModifierLook::DATA,
            lesson: Some(lesson::LESSON),
        }));
    }
}

/// How the settings are shown.
fn look() -> ComponentLook {
    let part = |name, label| FieldLook::new(name, label).limits(0.0, 1.0).decimals(2);
    let mixes = &[
        ("Replace", "Replace"),
        ("Add", "Add"),
        ("Subtract", "Subtract"),
        ("Multiply", "Multiply"),
        ("Divide", "Divide"),
        ("Difference", "Difference"),
        ("Average", "Average"),
        ("Lowest", "The lowest"),
        ("Highest", "The highest"),
    ];
    let which = &[
        ("All", "All"),
        ("First", "Those of the first group"),
        ("Other", "Those of the other group"),
        ("Any", "Those of at least one group"),
        ("Both", "Those of both groups"),
    ];
    ComponentLook::new(COMPONENT, Icon::ModifierWeightMix)
        .named("Mix the weights")
        .added_elsewhere()
        .field(group_field())
        .field(FieldLook::new("other", "Other group").choices(group_choices))
        .field(FieldLook::new("mix", "Mix").variants(mixes))
        .field(FieldLook::new("vertices", "Vertices").variants(which))
        .field(part("outside", "Weight outside of the group"))
        .field(part("other_outside", "Weight outside of the other group"))
        .field(FieldLook::new("normalizes", "Normalize"))
        .field(part("strength", "Strength"))
        .field(FieldLook::new("mask", "Mask").choices(group_choices))
        .main(&["group", "other", "mix"])
        .group(
            "Who is in the group",
            &["vertices", "outside", "other_outside"],
        )
        .group("How much", &["normalizes", "strength", "mask"])
}
