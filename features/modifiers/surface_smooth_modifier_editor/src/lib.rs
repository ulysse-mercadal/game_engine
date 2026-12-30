//! Shows the settings of the modifier "Smoothing without shrinking".

mod lesson;

use editor_api::ui_kit::{Icon, Language};
use editor_api::{ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks, group_field};

const COMPONENT: &str = "modifier.surface_smooth";

#[derive(Default)]
struct SurfaceSmoothEditor;

export_editor_plugin!(SurfaceSmoothEditor);

impl EditorPlugin for SurfaceSmoothEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("surface_smooth_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("surface_smooth_modifier")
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
    let strength = |name, label| FieldLook::new(name, label).at_least(0.0).decimals(2);
    ComponentLook::new(COMPONENT, Icon::ModifierSurfaceSmooth)
        .named("Smoothing without shrinking")
        .added_elsewhere()
        .field(strength("strength", "Strength"))
        .field(strength("border_strength", "Borders"))
        .field(FieldLook::new("repeat", "Iterations").limits(0.0, 100.0))
        .field(FieldLook::new("axes", "Axes"))
        .field(FieldLook::new("keeps_volume", "Keep the volume"))
        .field(group_field())
        .main(&["strength", "repeat"])
}
