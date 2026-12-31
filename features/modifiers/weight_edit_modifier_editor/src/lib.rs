//! Shows the settings of the modifier "Edit the weights".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks, fade_field, group_choices, group_field};

const COMPONENT: &str = "modifier.weight_edit";

#[derive(Default)]
struct WeightEditEditor;

export_editor_plugin!(WeightEditEditor);

impl EditorPlugin for WeightEditEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("weight_edit_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("weight_edit_modifier")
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
    ComponentLook::new(COMPONENT, Icon::ModifierWeightEdit)
        .named("Edit the weights")
        .added_elsewhere()
        .field(group_field())
        .field(fade_field())
        .field(FieldLook::new("is_inverted", "Invert"))
        .field(part("outside", "Weight outside of the group"))
        .field(part("adds_from", "Add from").starts_at(0.5).absent("Never"))
        .field(
            part("removes_below", "Remove below")
                .starts_at(0.1)
                .absent("Never"),
        )
        .field(part("strength", "Strength"))
        .field(FieldLook::new("mask", "Mask").choices(group_choices))
        .main(&["group", "fade", "is_inverted"])
        .group(
            "Who is in the group",
            &["outside", "adds_from", "removes_below"],
        )
        .group("How much", &["strength", "mask"])
}
