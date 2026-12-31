//! Shows the settings of the modifier "Copy data".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks, group_field};

const COMPONENT: &str = "modifier.data_transfer";

#[derive(Default)]
struct DataTransferEditor;

export_editor_plugin!(DataTransferEditor);

impl EditorPlugin for DataTransferEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("data_transfer_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("data_transfer_modifier")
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
    let matches = &[
        ("Number", "The same number"),
        ("Nearest", "The closest one"),
        ("Surface", "The closest place"),
    ];
    let mixings = &[
        ("Replace", "Replace"),
        ("Add", "Add"),
        ("Subtract", "Subtract"),
        ("Multiply", "Multiply"),
    ];
    let farthest = FieldLook::new("farthest", "Farthest")
        .unit("m")
        .at_least(0.0);
    ComponentLook::new(COMPONENT, Icon::ModifierDataTransfer)
        .named("Copy data")
        .added_elsewhere()
        .field(FieldLook::new("object", "Source"))
        .field(FieldLook::new("matches", "Match with").variants(matches))
        .field(farthest.decimals(3).starts_at(0.1).absent("Any distance"))
        .field(FieldLook::new("uses_place", "Where the objects are"))
        .field(FieldLook::new("weights", "Groups of vertices"))
        .field(FieldLook::new("uvs", "UVs"))
        .field(FieldLook::new("normals", "Normals"))
        .field(FieldLook::new("smooth_faces", "Smooth faces"))
        .field(FieldLook::new("seams", "Seams"))
        .field(FieldLook::new("sharp_edges", "Sharp edges"))
        .field(FieldLook::new("creases", "Creases"))
        .field(FieldLook::new("bevel_weights", "Bevel weights"))
        .field(FieldLook::new("mixing", "Mixing").variants(mixings))
        .field(
            FieldLook::new("strength", "Strength")
                .limits(0.0, 1.0)
                .decimals(2),
        )
        .field(group_field())
        .main(&["object", "matches"])
        .group(
            "What to copy",
            &[
                "weights",
                "uvs",
                "normals",
                "smooth_faces",
                "seams",
                "sharp_edges",
                "creases",
                "bevel_weights",
            ],
        )
        .group("Where to look", &["uses_place", "farthest"])
        .group("How much", &["mixing", "strength", "group"])
}
