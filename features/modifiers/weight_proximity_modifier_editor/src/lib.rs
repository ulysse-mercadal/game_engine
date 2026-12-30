//! Shows the settings of the modifier "Weights from the distance".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks, fade_field, group_choices, group_field};

const COMPONENT: &str = "modifier.weight_proximity";

#[derive(Default)]
struct WeightProximityEditor;

export_editor_plugin!(WeightProximityEditor);

impl EditorPlugin for WeightProximityEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new(
            "weight_proximity_modifier_editor",
            env!("CARGO_PKG_VERSION"),
        )
        .depends_on("weight_proximity_modifier")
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
    let meters = |name, label| {
        FieldLook::new(name, label)
            .unit("m")
            .at_least(0.0)
            .decimals(3)
    };
    let measures = &[
        ("Object", "Object"),
        ("Vertices", "Vertices"),
        ("Edges", "Edges"),
        ("Surface", "Surface"),
    ];
    ComponentLook::new(COMPONENT, Icon::ModifierWeightProximity)
        .named("Weights from the distance")
        .added_elsewhere()
        .field(group_field())
        .field(FieldLook::new("object", "Object"))
        .field(FieldLook::new("measures", "Distance to").variants(measures))
        .field(meters("lowest", "Weight 0 at"))
        .field(meters("highest", "Weight 1 at"))
        .field(fade_field())
        .field(FieldLook::new("is_inverted", "Invert"))
        .field(
            FieldLook::new("strength", "Strength")
                .limits(0.0, 1.0)
                .decimals(2),
        )
        .field(FieldLook::new("mask", "Mask").choices(group_choices))
        .main(&["group", "object", "lowest", "highest"])
        .group("How much", &["is_inverted", "strength", "mask"])
}
