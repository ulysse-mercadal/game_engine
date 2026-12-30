//! Shows the settings of the modifier "Weighted normals".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks, group_field};

const COMPONENT: &str = "modifier.weighted_normals";

#[derive(Default)]
struct WeightedNormalsEditor;

export_editor_plugin!(WeightedNormalsEditor);

impl EditorPlugin for WeightedNormalsEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new(
            "weighted_normals_modifier_editor",
            env!("CARGO_PKG_VERSION"),
        )
        .depends_on("weighted_normals_modifier")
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
    let weights = &[
        ("Area", "Area"),
        ("Angle", "Angle of the corner"),
        ("AreaAndAngle", "Area and angle"),
    ];
    let ratio = FieldLook::new("ratio", "Weight of the main faces").limits(0.01, 1000.0);
    let closer = FieldLook::new("closer_than", "Same size closer than").at_least(0.0);
    ComponentLook::new(COMPONENT, Icon::ModifierWeightedNormals)
        .named("Weighted normals")
        .added_elsewhere()
        .field(FieldLook::new("by", "Faces count by").variants(weights))
        .field(ratio.decimals(2))
        .field(closer.decimals(3))
        .field(FieldLook::new("keeps_sharp", "Keep the sharp edges"))
        .field(FieldLook::new(
            "uses_strength",
            "Use the strength of the faces",
        ))
        .field(group_field())
        .main(&["by", "ratio", "keeps_sharp"])
        .group("Precision", &["closer_than"])
}
