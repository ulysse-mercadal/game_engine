//! Shows the settings of the modifier "Bevel".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{
    ComponentLook, EditorPlugin, EditorRegistrar, FieldKind, FieldLook, export_editor_plugin,
};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks};

const COMPONENT: &str = "modifier.bevel";

#[derive(Default)]
struct BevelEditor;

export_editor_plugin!(BevelEditor);

impl EditorPlugin for BevelEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("bevel_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("bevel_modifier")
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
    ComponentLook::new(COMPONENT, Icon::Bevel)
        .named("Bevel")
        .added_elsewhere()
        .field(
            FieldLook::new("target", "What to cut")
                .variants(&[("Vertices", "Vertices"), ("Edges", "Edges")]),
        )
        .field(
            FieldLook::new("width", "Width")
                .unit("m")
                .at_least(0.0)
                .decimals(3),
        )
        .field(FieldLook::new("segments", "Segments").limits(1.0, 100.0))
        .field(
            FieldLook::new("profile", "Roundness")
                .limits(0.0, 1.0)
                .decimals(2),
        )
        .field(FieldLook::new("limit", "Only").variants(&[
            ("Everything", "Everything"),
            ("Angle", "Above an angle"),
            ("Weight", "By the bevel weight"),
        ]))
        .field(
            FieldLook::new("angle", "Angle")
                .kind(FieldKind::Angle)
                .limits(0.0, 180.0)
                .unit("°")
                .decimals(1),
        )
        .field(FieldLook::new("clamps", "Avoid overlaps"))
        .main(&["width", "segments"])
        .group("Where to apply it", &["limit", "angle"])
        .group("Precision", &["clamps"])
}
