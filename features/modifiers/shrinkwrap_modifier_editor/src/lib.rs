//! Shows the settings of the modifier "Stick to a surface".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks, group_field};

const COMPONENT: &str = "modifier.shrinkwrap";

#[derive(Default)]
struct ShrinkwrapEditor;

export_editor_plugin!(ShrinkwrapEditor);

impl EditorPlugin for ShrinkwrapEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("shrinkwrap_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("shrinkwrap_modifier")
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
    let methods = &[
        ("Nearest", "The closest place"),
        ("Normals", "Straight out of the mesh"),
        ("X", "X"),
        ("Y", "Y"),
        ("Z", "Z"),
    ];
    let sides = &[
        ("Same", "Keep their side"),
        ("Above", "All outside"),
        ("Outside", "Only push outside"),
        ("Inside", "Only push inside"),
    ];
    let farthest = FieldLook::new("farthest", "Farthest").unit("m");
    ComponentLook::new(COMPONENT, Icon::ModifierShrinkwrap)
        .named("Stick to a surface")
        .added_elsewhere()
        .field(FieldLook::new("object", "Object"))
        .field(FieldLook::new("method", "Method").variants(methods))
        .field(FieldLook::new("side", "Side").variants(sides))
        .field(FieldLook::new("distance", "Distance").unit("m").decimals(3))
        .field(
            farthest
                .at_least(0.0)
                .decimals(3)
                .starts_at(1.0)
                .absent("No limit"),
        )
        .field(group_field())
        .main(&["object"])
        .group("Where to apply it", &["farthest", "group"])
}
