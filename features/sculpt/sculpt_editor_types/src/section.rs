use editor_api::egui::{KeyboardShortcut, Ui};
use editor_api::ui_kit::Icon;
use editor_api::{ActionRequest, PanelContext, WorldView};
use engine_api::Extensions;
use engine_api::ecs::Entity;

engine_api::extension_point! {
    /// What the user can do to the mesh of a sculpture, besides making its faces again.
    pub SculptSections("sculpt.sections"): dyn SculptSection
}

/// A key that does something to the sculpted object, while the mouse is over the view.
#[derive(Clone, Copy, Debug)]
pub struct SectionKey {
    pub shortcut: KeyboardShortcut,
    /// What it does, in English.
    pub label: &'static str,
}

/// A part of the panel of the mesh, with its keys.
pub trait SculptSection: Send + Sync {
    /// What the user reads above it, in English.
    fn label(&self) -> &'static str;

    /// What is before its name.
    fn icon(&self) -> Icon;

    /// The one with the smallest number comes first.
    fn order(&self) -> i32;

    /// Draws it.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `ctx` - What it can read and change.
    /// * `object` - The object that the user sculpts.
    fn ui(&self, ui: &mut Ui, ctx: &mut PanelContext, object: Entity);

    /// Its keys.
    fn keys(&self) -> Vec<SectionKey> {
        Vec::new()
    }

    /// What a key does now, or `None` if it does nothing.
    ///
    /// # Arguments
    ///
    /// * `index` - The place of the key in [`keys`](Self::keys).
    /// * `world` - The scene.
    /// * `object` - The object that the user sculpts.
    fn press(&self, index: usize, world: WorldView, object: Entity) -> Option<ActionRequest> {
        _ = (index, world, object);
        None
    }
}

/// Every key of the sections, for the view to keep them.
///
/// # Arguments
///
/// * `extensions` - What the plugins provide.
pub fn section_keys(extensions: &Extensions) -> Vec<SectionKey> {
    let all = extensions.get::<SculptSections>();
    let keys = all.filter_map(|section| section.call(|section| section.keys()));
    keys.flatten().collect()
}
