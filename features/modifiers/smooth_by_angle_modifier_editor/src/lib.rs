//! Shows the settings of the modifier "Smooth by angle".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{
    ComponentLook, EditorPlugin, EditorRegistrar, FieldKind, FieldLook, export_editor_plugin,
};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks};

const COMPONENT: &str = "modifier.smooth_by_angle";

#[derive(Default)]
struct SmoothByAngleEditor;

export_editor_plugin!(SmoothByAngleEditor);

impl EditorPlugin for SmoothByAngleEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("smooth_by_angle_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("smooth_by_angle_modifier")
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
    let angle = FieldLook::new("angle", "Angle").kind(FieldKind::Angle);
    ComponentLook::new(COMPONENT, Icon::ModifierSmoothByAngle)
        .named("Smooth by angle")
        .added_elsewhere()
        .field(angle.limits(0.0, 180.0).unit("°").decimals(1))
}
