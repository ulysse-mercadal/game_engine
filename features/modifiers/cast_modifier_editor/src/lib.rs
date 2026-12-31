//! Shows the settings of the modifier "Cast".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks};

const COMPONENT: &str = "modifier.cast";

#[derive(Default)]
struct CastEditor;

export_editor_plugin!(CastEditor);

impl EditorPlugin for CastEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("cast_modifier_editor", env!("CARGO_PKG_VERSION")).depends_on("cast_modifier")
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

fn look() -> ComponentLook {
    ComponentLook::new(COMPONENT, Icon::ToSphere)
        .named("Cast to a shape")
        .added_elsewhere()
        .field(FieldLook::new("shape", "Towards").variants(&[
            ("Sphere", "Sphere"),
            ("Cylinder", "Cylinder"),
            ("Box", "Box"),
        ]))
        .field(FieldLook::new("factor", "Strength").decimals(2))
        .field(
            FieldLook::new("radius", "Radius")
                .unit("m")
                .at_least(0.0)
                .decimals(3)
                .starts_at(1.0)
                .absent("The size of the mesh"),
        )
        .main(&["shape"])
}
