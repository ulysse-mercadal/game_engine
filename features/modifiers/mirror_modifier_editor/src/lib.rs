//! Shows the settings of the modifier "Mirror".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks};

const COMPONENT: &str = "modifier.mirror";

#[derive(Default)]
struct MirrorEditor;

export_editor_plugin!(MirrorEditor);

impl EditorPlugin for MirrorEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("mirror_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("mirror_modifier")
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
    ComponentLook::new(COMPONENT, Icon::Symmetry)
        .named("Mirror")
        .added_elsewhere()
        .field(FieldLook::new("x", "X"))
        .field(FieldLook::new("y", "Y"))
        .field(FieldLook::new("z", "Z"))
        .field(FieldLook::new("object", "Center"))
        .field(
            FieldLook::new("merge_distance", "Merge closer than")
                .unit("m")
                .at_least(0.0)
                .decimals(4)
                .starts_at(0.001),
        )
        .field(FieldLook::new("swaps_sides", "Swap left and right bones"))
        .main(&["x", "y", "z"])
        .axes("Across", &["x", "y", "z"])
        .group("Precision", &["merge_distance"])
}
