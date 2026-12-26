use editor_api::PanelContext;
use editor_api::egui::Ui;
use engine_api::ecs::Entity;

engine_api::extension_point! {
    /// What is below the settings of a modifier.
    pub ModifierParts("modeling.modifier_parts"): dyn ModifierPart
}

/// What a modifier needs besides its settings, such as buttons that change the mesh.
pub trait ModifierPart: Send + Sync {
    /// Id of the component of the modifier.
    fn component(&self) -> &'static str;

    /// Draws it.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `ctx` - What it can read and change.
    /// * `object` - What has the modifier.
    fn ui(&self, ui: &mut Ui, ctx: &mut PanelContext, object: Entity);
}
