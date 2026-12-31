//! Shows the settings of the modifier "Wave".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks, group_field};

const COMPONENT: &str = "modifier.wave";

#[derive(Default)]
struct WaveEditor;

export_editor_plugin!(WaveEditor);

impl EditorPlugin for WaveEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("wave_modifier_editor", env!("CARGO_PKG_VERSION")).depends_on("wave_modifier")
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
    let meters = |name, label| FieldLook::new(name, label).unit("m").decimals(3);
    let seconds = |name, label| FieldLook::new(name, label).unit("s").decimals(2);
    let shapes = &[("Rings", "Rings"), ("X", "X"), ("Z", "Z")];
    let ends = seconds("ends_at", "End").starts_at(5.0).absent("Never");
    ComponentLook::new(COMPONENT, Icon::ModifierWave)
        .named("Wave")
        .added_elsewhere()
        .field(FieldLook::new("shape", "Shape").variants(shapes))
        .field(meters("height", "Height"))
        .field(meters("length", "Length").at_least(0.001))
        .field(
            FieldLook::new("sharpness", "Sharpness")
                .limits(0.0, 10.0)
                .decimals(2),
        )
        .field(meters("speed", "Speed").unit("m/s").at_least(0.0))
        .field(seconds("moment", "Moment"))
        .field(seconds("starts_at", "Start"))
        .field(ends)
        .field(FieldLook::new("follows_normals", "Away from the surface"))
        .field(group_field())
        .main(&["height", "length"])
        .group("Time", &["speed", "moment", "starts_at", "ends_at"])
}
