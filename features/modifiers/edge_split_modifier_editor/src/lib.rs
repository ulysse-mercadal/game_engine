//! Shows the settings of the modifier "Edge split".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{
    ComponentLook, EditorPlugin, EditorRegistrar, FieldKind, FieldLook, export_editor_plugin,
};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks};
use std::f64::consts::PI;

const COMPONENT: &str = "modifier.edge_split";

#[derive(Default)]
struct EdgeSplitEditor;

export_editor_plugin!(EdgeSplitEditor);

impl EditorPlugin for EdgeSplitEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("edge_split_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("edge_split_modifier")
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
    let angle = FieldLook::new("angle", "Above an angle").kind(FieldKind::Angle);
    let angle = angle.limits(0.0, 180.0).unit("°").decimals(1);
    ComponentLook::new(COMPONENT, Icon::ModifierEdgeSplit)
        .named("Edge split")
        .added_elsewhere()
        .field(angle.starts_at(PI / 6.0).absent("Never"))
        .field(FieldLook::new("cuts_sharp", "Sharp edges"))
}
