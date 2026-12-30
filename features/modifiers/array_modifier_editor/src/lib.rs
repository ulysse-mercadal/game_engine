//! Shows the settings of the modifier "Array".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks};

const COMPONENT: &str = "modifier.array";

#[derive(Default)]
struct ArrayEditor;

export_editor_plugin!(ArrayEditor);

impl EditorPlugin for ArrayEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("array_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("array_modifier")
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
    ComponentLook::new(COMPONENT, Icon::ModifierArray)
        .named("Array")
        .added_elsewhere()
        .field(FieldLook::new("count", "Copies").limits(1.0, 10_000.0))
        .field(FieldLook::new("relative_offset", "Offset in sizes").decimals(2))
        .field(
            FieldLook::new("constant_offset", "Offset")
                .unit("m")
                .decimals(3),
        )
        .field(FieldLook::new("object", "Follow an object"))
        .field(
            FieldLook::new("merge_distance", "Merge closer than")
                .unit("m")
                .at_least(0.0)
                .decimals(4)
                .starts_at(0.001),
        )
        .main(&["count"])
        .group("Precision", &["merge_distance"])
}
