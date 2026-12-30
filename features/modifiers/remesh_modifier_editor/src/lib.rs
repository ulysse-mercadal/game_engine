//! Shows the settings of the modifier "Remesh".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{
    ComponentLook, EditorPlugin, EditorRegistrar, FieldKind, FieldLook, export_editor_plugin,
};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks};

const COMPONENT: &str = "modifier.remesh";

#[derive(Default)]
struct RemeshEditor;

export_editor_plugin!(RemeshEditor);

impl EditorPlugin for RemeshEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("remesh_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("remesh_modifier")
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

/// How the settings are shown.
fn look() -> ComponentLook {
    let shapes = &[
        ("Blocks", "Blocks"),
        ("Smooth", "Smooth"),
        ("Sharp", "Sharp"),
    ];
    let part = |name, label| FieldLook::new(name, label).limits(0.0, 1.0).decimals(2);
    let size = FieldLook::new("size", "Size").unit("m").at_least(0.001);
    let angle = FieldLook::new("flattens", "Merge flat faces").kind(FieldKind::Angle);
    let angle = angle.limits(0.0, 90.0).unit("°").decimals(1);
    ComponentLook::new(COMPONENT, Icon::ModifierRemesh)
        .named("Remesh")
        .added_elsewhere()
        .field(FieldLook::new("shape", "Shape").variants(shapes))
        .field(size.decimals(3))
        .field(part("sharpness", "Sharpness of the corners"))
        .field(angle.starts_at(0.02).absent("Never"))
        .field(
            part("smallest_part", "Smallest part")
                .starts_at(0.1)
                .absent("Keep everything"),
        )
        .field(FieldLook::new("is_smooth", "Smooth shading"))
        .main(&["shape", "size"])
        .group("Precision", &["flattens", "smallest_part"])
}
