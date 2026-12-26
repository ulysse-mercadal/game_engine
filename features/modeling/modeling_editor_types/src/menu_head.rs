use crate::OperationMenu;
use editor_api::PanelContext;
use editor_api::egui::Ui;

engine_api::extension_point! {
    /// What is at the top of the lists of the workspace, before their lines.
    pub MenuHeads("modeling.menu_heads"): dyn MenuHead
}

/// Entries at the top of a list of the workspace that a [`MenuAction`](crate::MenuAction) cannot do, such as a choice
/// that shows what is chosen now.
pub trait MenuHead: Send + Sync {
    /// The list that has them.
    fn menu(&self) -> &'static OperationMenu;

    /// Draws them, while the list is open. What the workspace keeps in the session about its tool is not there
    /// meanwhile.
    ///
    /// # Arguments
    ///
    /// * `ui` - The list.
    /// * `ctx` - What the entries can read and change.
    fn ui(&self, ui: &mut Ui, ctx: &mut PanelContext);
}
