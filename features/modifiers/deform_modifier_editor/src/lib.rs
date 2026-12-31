//! Shows the settings of the modifier "Deform".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{
    ComponentLook, EditorPlugin, EditorRegistrar, FieldKind, FieldLook, export_editor_plugin,
};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks};

const COMPONENT: &str = "modifier.deform";

#[derive(Default)]
struct DeformEditor;

export_editor_plugin!(DeformEditor);

impl EditorPlugin for DeformEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("deform_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("deform_modifier")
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

fn look() -> ComponentLook {
    ComponentLook::new(COMPONENT, Icon::ModifierDeform)
        .named("Deform")
        .added_elsewhere()
        .field(FieldLook::new("kind", "How").variants(&[
            ("Twist", "Twist"),
            ("Bend", "Bend"),
            ("Taper", "Taper"),
            ("Stretch", "Stretch"),
        ]))
        .field(FieldLook::new("axis", "Axis").variants(&[("X", "X"), ("Y", "Y"), ("Z", "Z")]))
        .field(
            FieldLook::new("angle", "Angle")
                .kind(FieldKind::Angle)
                .unit("°")
                .decimals(1),
        )
        .field(FieldLook::new("factor", "Factor").decimals(2))
        .main(&["kind"])
}
