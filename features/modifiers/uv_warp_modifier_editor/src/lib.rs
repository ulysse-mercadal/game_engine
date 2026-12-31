//! Shows the settings of the modifier "Move the UVs".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{
    ComponentLook, EditorPlugin, EditorRegistrar, FieldKind, FieldLook, export_editor_plugin,
};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks, group_field};

const COMPONENT: &str = "modifier.uv_warp";

#[derive(Default)]
struct UvWarpEditor;

export_editor_plugin!(UvWarpEditor);

impl EditorPlugin for UvWarpEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("uv_warp_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("uv_warp_modifier")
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
    let axis =
        |name, label| FieldLook::new(name, label).variants(&[("X", "X"), ("Y", "Y"), ("Z", "Z")]);
    let numbers = |name, label| FieldLook::new(name, label).decimals(3);
    let angle = FieldLook::new("angle", "Rotation").kind(FieldKind::Angle);
    ComponentLook::new(COMPONENT, Icon::ModifierUvWarp)
        .named("Move the UVs")
        .added_elsewhere()
        .field(FieldLook::new("map", "UV map"))
        .field(numbers("offset", "Offset"))
        .field(angle.unit("°").decimals(1))
        .field(numbers("scale", "Scale"))
        .field(numbers("center", "Center"))
        .field(FieldLook::new("from", "From"))
        .field(FieldLook::new("to", "To"))
        .field(axis("across", "To the right"))
        .field(axis("up", "To the top"))
        .field(group_field())
        .main(&["offset", "angle", "scale"])
        .group("Follow an object", &["from", "to", "across", "up"])
}
