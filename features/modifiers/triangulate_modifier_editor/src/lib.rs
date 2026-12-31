//! Shows the settings of the modifier "Triangulate".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks};

const COMPONENT: &str = "modifier.triangulate";

#[derive(Default)]
struct TriangulateEditor;

export_editor_plugin!(TriangulateEditor);

impl EditorPlugin for TriangulateEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("triangulate_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("triangulate_modifier")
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
    ComponentLook::new(COMPONENT, Icon::ModifierTriangulate)
        .named("Triangulate")
        .added_elsewhere()
        .field(FieldLook::new("least_vertices", "From this many sides").at_least(4.0))
}
