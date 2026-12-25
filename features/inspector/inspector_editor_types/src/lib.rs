//! Lets other panels show values as the properties of an object are shown, and what can be done to
//! the components of an object.

mod actions;

pub use actions::{AddComponent, EnableComponents, RemoveComponents, SetComponents, completed};

use editor_api::egui::{Id, Ui};
use editor_api::{ComponentLook, PanelContext};
use engine_api::ecs::{ComponentDescriptor, Entity, Value};

engine_api::extension_point! {
    /// Shows any value. The plugin of the properties provides it.
    pub ValueEditors("inspector.value_editors"): dyn ValueEditor
}

engine_api::extension_point! {
    /// Shows which objects a panel is about. The plugin of the properties provides it.
    pub ObjectTitles("inspector.object_titles"): dyn ObjectTitle
}

/// The first line of a panel that is about objects.
pub trait ObjectTitle: Send + Sync {
    /// Shows whether they are on, their name and their layer, and lets the user change them.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    /// * `ctx` - What the editor gives to the panel.
    /// * `objects` - Those that the panel is about.
    fn show(&self, ui: &mut Ui, ctx: &mut PanelContext, objects: &[Entity]);
}

/// Controls for a value whose type is only known by its description.
pub trait ValueEditor: Send + Sync {
    /// Shows every field, and returns how the user changed the value, if they did.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `ctx` - What the panel can read and change.
    /// * `value` - The value to show, and to change.
    /// * `about` - What is known about the value.
    fn edit(
        &self,
        ui: &mut Ui,
        ctx: &mut PanelContext,
        value: &mut Value,
        about: About,
    ) -> Option<ValueChange>;

    /// The [values that tell the most](ComponentLook::main), as a short text for the user.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it will be drawn.
    /// * `ctx` - What the editor gives to the panel.
    /// * `value` - The whole value.
    /// * `about` - What is known about it.
    fn summary(&self, ui: &Ui, ctx: &mut PanelContext, value: &Value, about: About) -> String;
}

/// What is known about a value.
#[derive(Clone, Copy)]
pub struct About<'a> {
    /// Its type. It does not have to be on an entity.
    pub component: &'a ComponentDescriptor,
    /// Without it, the fields have the names of the code.
    pub look: Option<&'a ComponentLook>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ValueChange {
    /// The control that the mouse holds, when more changes are likely to follow. See
    /// [`Commands::drag`](editor_api::Commands::drag).
    pub gesture: Option<Id>,
}

/// Shows a value with what provides [`ValueEditors`]. Nothing if no plugin does.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `ctx` - What the panel can read and change.
/// * `value` - The value to show, and to change.
/// * `about` - What is known about the value.
pub fn edit_value(
    ui: &mut Ui,
    ctx: &mut PanelContext,
    value: &mut Value,
    about: About,
) -> Option<ValueChange> {
    let editor = ctx.extensions.get::<ValueEditors>().next()?;
    editor.call(|editor| editor.edit(ui, ctx, value, about))?
}

/// The [values that tell the most](ComponentLook::main), with what provides [`ValueEditors`].
/// Empty if no plugin does.
///
/// # Arguments
///
/// * `ui` - Where it will be drawn.
/// * `ctx` - What the editor gives to the panel.
/// * `value` - The whole value.
/// * `about` - What is known about it.
pub fn value_summary(ui: &Ui, ctx: &mut PanelContext, value: &Value, about: About) -> String {
    let editor = ctx.extensions.get::<ValueEditors>().next();
    let text =
        editor.and_then(|editor| editor.call(|editor| editor.summary(ui, ctx, value, about)));
    text.unwrap_or_default()
}

/// Shows which objects a panel is about, with what provides [`ObjectTitles`]. Nothing if no plugin
/// does.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `ctx` - What the editor gives to the panel.
/// * `objects` - Those that the panel is about.
pub fn object_title(ui: &mut Ui, ctx: &mut PanelContext, objects: &[Entity]) {
    if let Some(title) = ctx.extensions.get::<ObjectTitles>().next() {
        title.call(|title| title.show(ui, ctx, objects));
    }
}
