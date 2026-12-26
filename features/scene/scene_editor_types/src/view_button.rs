use editor_api::PanelContext;
use editor_api::egui::{
    Color32, FontId, Galley, Popup, Response, Role, Sense, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use editor_api::ui_kit::{CHEVRON, Icon, Theme, line_top, semibold};
use std::sync::Arc;

engine_api::extension_point! {
    /// Buttons in the row over the view, after those of the view. They are only there while no game runs.
    pub ViewButtons("scene.view_buttons"): dyn ViewButton
}

/// Buttons over the view, such as the lists of what the user can do there.
pub trait ViewButton: Send + Sync {
    /// The one with the smallest number comes first.
    fn order(&self) -> i32;

    /// The only [`Workspace`](editor_api::Workspace) that has it, by id, with those that
    /// [have its tools](editor_api::Workspace::with_tools_of). `None` for all of them.
    fn workspace(&self) -> Option<&str> {
        None
    }

    /// Draws it, at each frame. [`action_list`] draws a button like the others.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw. Buttons go from left to right, and scroll when the view is narrow.
    /// * `ctx` - What the button can read and change.
    fn ui(&self, ui: &mut Ui, ctx: &mut PanelContext);
}

engine_api::extension_point! {
    /// Entries of the list of what is drawn over the scene, after the [overlays](crate::ViewOverlays).
    pub ViewDisplays("scene.view_displays"): dyn ViewDisplay
}

/// Entries of the list of what is drawn over the scene. The list stays open while the user clicks in it.
pub trait ViewDisplay: Send + Sync {
    /// The one with the smallest number comes first.
    fn order(&self) -> i32;

    /// See [`ViewButton::workspace`].
    fn workspace(&self) -> Option<&str> {
        None
    }

    /// Draws the entries, while the list is open.
    ///
    /// # Arguments
    ///
    /// * `ui` - The list.
    /// * `ctx` - What the entries can read and change.
    fn ui(&self, ui: &mut Ui, ctx: &mut PanelContext);
}

/// The room that what is always over the view takes, for what plugins put there.
pub struct ViewBar;

impl ViewBar {
    /// The room of the row of buttons, from the top.
    pub const HEIGHT: f32 = 46.0;
    /// The room that the axes of the view take on the right.
    pub const AXES: f32 = 80.0;
    /// The room of what [tools say](crate::view_hint) at the bottom of the view.
    pub const HINT: f32 = 44.0;
    /// The same with a line above it on the left, such as how many elements a mesh has.
    pub const LINES: f32 = 72.0;
}

/// A button over the view that opens a list of ways to see the scene, which the caller shows.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `name` - What the list is for. It is not written when the view is too narrow, if there is a choice.
/// * `value` - The current choice. Empty if the list has several ones.
pub fn view_list(ui: &mut Ui, name: &str, value: &str) -> Response {
    let fill = Theme::of(ui).panel;
    let button = list_button(ui, name, value, fill);
    button.widget_info(|| {
        let mut info = WidgetInfo::labeled(Role::ComboBox, true, name);
        info.current_text_value = (!value.is_empty()).then(|| value.to_owned());
        info
    });
    button
}

/// A button over the view that opens a list of things to do, which the caller shows.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `name` - What is written on it.
pub fn action_list(ui: &mut Ui, name: &str) -> Response {
    let fill = Theme::of(ui).button;
    let button = list_button(ui, name, "", fill);
    button.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    button
}

/// A button that opens a list.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `name` - What the list is for.
/// * `value` - The current choice, or nothing.
/// * `fill` - The color behind.
fn list_button(ui: &mut Ui, name: &str, value: &str, fill: Color32) -> Response {
    const HEIGHT: f32 = 28.0;
    const WIDE: f32 = 540.0;
    let theme = Theme::of(ui);
    let parts = list_texts(ui, name, value, ui.clip_rect().width() < WIDE);
    let texts: f32 = parts.iter().map(|(text, _)| text.size().x + GAP).sum();
    let space = vec2(texts + 36.0, HEIGHT);
    let (area, response) = ui.allocate_exact_size(space, Sense::click());
    let radius = HEIGHT / 2.0;
    let is_open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response));
    let fill = match response.hovered() || is_open {
        true => theme.hover,
        false => fill,
    };
    ui.painter().rect_filled(area, radius, fill);
    if response.has_focus() {
        ui.painter()
            .rect_stroke(area, radius, theme.focus(), StrokeKind::Inside);
    }
    if response.clicked() {
        response.scroll_to_me(None);
    }
    let mut left = area.left() + 12.0;
    for (text, ink) in parts {
        let place = pos2(left, line_top(ui, &text, area.center().y));
        left += text.size().x + GAP;
        ui.painter().galley(place, text, ink);
    }
    let chevron = area.right_center() - vec2(16.0, 0.0);
    Icon::ChevronDown.paint(ui, chevron, CHEVRON, theme.secondary);
    response
}

/// The room after each text of a button.
const GAP: f32 = 5.0;

/// What is written on a button that opens a list, with the colors.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `name` - What the list is for.
/// * `value` - The current choice, or nothing.
/// * `is_narrow` - Whether there is only room for the choice.
fn list_texts(ui: &Ui, name: &str, value: &str, is_narrow: bool) -> Vec<(Arc<Galley>, Color32)> {
    let theme = Theme::of(ui);
    let write = |text: &str, font, ink| {
        let text = ui.painter().layout_no_wrap(text.to_owned(), font, ink);
        (text, ink)
    };
    let strong = |text| write(text, semibold(12.0), theme.text);
    match (value.is_empty(), is_narrow) {
        (true, _) => vec![strong(name)],
        (false, true) => vec![strong(value)],
        (false, false) => {
            let name = write(name, FontId::proportional(12.0), theme.secondary);
            vec![name, strong(value)]
        }
    }
}
