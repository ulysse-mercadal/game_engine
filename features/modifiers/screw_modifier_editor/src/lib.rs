//! Shows the settings of the modifier "Screw".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{
    ComponentLook, EditorPlugin, EditorRegistrar, FieldKind, FieldLook, export_editor_plugin,
};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks};

const COMPONENT: &str = "modifier.screw";

#[derive(Default)]
struct ScrewEditor;

export_editor_plugin!(ScrewEditor);

impl EditorPlugin for ScrewEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("screw_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("screw_modifier")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        registrar.component(look());
        registrar.provide::<ModifierLooks>(Box::new(ModifierLook {
            component: COMPONENT,
            group: ModifierLook::GENERATE,
            lesson: Some(lesson::LESSON),
        }));
    }
}

fn look() -> ComponentLook {
    ComponentLook::new(COMPONENT, Icon::ModifierScrew)
        .named("Screw")
        .added_elsewhere()
        .field(FieldLook::new("axis", "Axis").variants(&[("X", "X"), ("Y", "Y"), ("Z", "Z")]))
        .field(
            FieldLook::new("angle", "Angle")
                .kind(FieldKind::Angle)
                .unit("°")
                .decimals(1),
        )
        .field(FieldLook::new("steps", "Segments").limits(1.0, 1_000.0))
        .field(FieldLook::new("height", "Height").unit("m").decimals(3))
        .field(FieldLook::new("flips", "Flip the faces"))
        .main(&["angle", "height"])
}
