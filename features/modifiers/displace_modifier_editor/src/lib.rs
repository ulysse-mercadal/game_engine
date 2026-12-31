//! Shows the settings of the modifier "Displace".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{
    ComponentLook, EditorPlugin, EditorRegistrar, FieldKind, FieldLook, export_editor_plugin,
};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks, group_field};

const COMPONENT: &str = "modifier.displace";

#[derive(Default)]
struct DisplaceEditor;

export_editor_plugin!(DisplaceEditor);

impl EditorPlugin for DisplaceEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("displace_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("displace_modifier")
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
    ComponentLook::new(COMPONENT, Icon::ModifierDisplace)
        .named("Displace")
        .added_elsewhere()
        .field(FieldLook::new("pattern", "Pattern").variants(&[
            ("Flat", "Flat"),
            ("Clouds", "Clouds"),
            ("Cells", "Cells"),
            ("Rings", "Rings"),
            ("Image", "Image"),
        ]))
        .field(FieldLook::new("image", "Image").kind(FieldKind::File("asset.image")))
        .field(FieldLook::new("direction", "Direction").variants(&[
            ("Normal", "Away from the surface"),
            ("X", "X"),
            ("Y", "Y"),
            ("Z", "Z"),
        ]))
        .field(FieldLook::new("strength", "Strength").unit("m").decimals(3))
        .field(FieldLook::new("middle", "Middle").decimals(2))
        .field(
            FieldLook::new("size", "Size")
                .unit("m")
                .at_least(0.001)
                .decimals(3),
        )
        .field(FieldLook::new("detail", "Detail").limits(0.0, 8.0))
        .field(FieldLook::new("seed", "Seed"))
        .field(group_field())
        .main(&["pattern", "image", "strength"])
        .group("Details", &["middle", "detail", "seed"])
}
