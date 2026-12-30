//! Lets the user add levels of details to a mesh, and choose the ones that they see and sculpt.

mod change;
mod choose;
mod lesson;
mod levelled;
mod part;
mod section;

use change::ChangeLevels;
use choose::ChooseLevels;
use edit_mesh_types::Relief;
use editor_api::ui_kit::{Icon, Language};
use editor_api::{
    ActionLook, ComponentLook, EditorPlugin, EditorRegistrar, FieldLook, export_editor_plugin,
};
use engine_api::Manifest;
use modeling_editor_types::{ModifierLook, ModifierLooks, ModifierParts};
use part::LevelButtons;
use sculpt_editor_types::SculptSections;
use section::LevelSection;

/// Id of the component of the modifier.
const COMPONENT: &str = "modifier.multiresolution";
/// What the user reads for the modifier.
const NAME: &str = "Multiresolution";

#[derive(Default)]
struct MultiresolutionEditor;

export_editor_plugin!(MultiresolutionEditor);

impl EditorPlugin for MultiresolutionEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("multiresolution_modifier_editor", env!("CARGO_PKG_VERSION"))
            .depends_on("multiresolution_modifier")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        registrar.component(look());
        registrar.provide::<ModifierLooks>(Box::new(ModifierLook {
            component: COMPONENT,
            group: ModifierLook::GENERATE,
            lesson: Some(lesson::LESSON),
        }));
        registrar.provide::<ModifierParts>(Box::new(LevelButtons));
        registrar.provide::<SculptSections>(Box::new(LevelSection));
        registrar.action(ActionLook::<ChangeLevels>::new("Change the levels"));
        registrar.action(ActionLook::<ChooseLevels>::new("Go to a level"));
    }
}

/// How the settings of the modifier are shown.
fn look() -> ComponentLook {
    let most = f64::from(Relief::MOST_LEVELS);
    ComponentLook::new(COMPONENT, Icon::ModifierMultiresolution)
        .named(NAME)
        .added_elsewhere()
        .field(FieldLook::new("levels", "Shown level").limits(0.0, most))
        .field(FieldLook::new("sculpt_levels", "Sculpted level").limits(0.0, most))
        .main(&["levels"])
}
