use editor_api::PanelContext;
use editor_api::egui::{
    Color32, Popup, Rect, Response, Role, Sense, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use editor_api::ui_kit::{CHEVRON, Icon, Theme, line_top, semibold};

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

    /// Whether it changes how the user sees the scene. It is then on the right of the row, instead of with the lists
    /// of what to do.
    fn is_for_sight(&self) -> bool {
        false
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

/// A small button over the view that opens a list of ways to see the scene, which the caller shows.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `icon` - What it shows before its arrow, if other buttons do not show the choice already.
/// * `name` - What the list is for. It is not written.
/// * `value` - The current choice. Empty if the list has several ones.
pub fn view_list(ui: &mut Ui, icon: Option<Icon>, name: &str, value: &str) -> Response {
    const ARROW: f32 = 22.0;
    const ICON: f32 = 22.0;
    const PICTURE: f32 = 16.0;
    let width = ARROW + icon.map_or(0.0, |_| ICON);
    let (area, button) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::click());
    let ink = background(ui, area, &button);
    let arrow = area.right_center() - vec2(ARROW / 2.0, 0.0);
    Icon::ChevronDown.paint(ui, arrow, CHEVRON, Theme::of(ui).secondary);
    if let Some(icon) = icon {
        let place = area.left_center() + vec2(ICON / 2.0 + 3.0, 0.0);
        icon.paint(ui, place, PICTURE, ink);
    }
    describe(&button, name, value);
    button.on_hover_text(name)
}

/// A name over the view that opens a list of ways to see the scene, which the caller shows.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `name` - What is written on it.
/// * `value` - The current choice, for screen readers.
pub fn view_menu(ui: &mut Ui, name: &str, value: &str) -> Response {
    let button = named_button(ui, name);
    describe(&button, name, value);
    button
}

/// A name over the view that opens a list of things to do, which the caller shows.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `name` - What is written on it.
pub fn action_list(ui: &mut Ui, name: &str) -> Response {
    let button = named_button(ui, name);
    button.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    button
}

/// The height of a button.
const HEIGHT: f32 = 28.0;

/// Tells screen readers what a list is for.
///
/// # Arguments
///
/// * `button` - What opens the list.
/// * `name` - What it is for.
/// * `value` - The current choice, or nothing.
fn describe(button: &Response, name: &str, value: &str) {
    button.widget_info(|| {
        let mut info = WidgetInfo::labeled(Role::ComboBox, true, name);
        info.current_text_value = (!value.is_empty()).then(|| value.to_owned());
        info
    });
}

/// A name that is a button.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `name` - The name.
fn named_button(ui: &mut Ui, name: &str) -> Response {
    const PADDING: f32 = 12.0;
    let ink = Theme::of(ui).text;
    let text = ui
        .painter()
        .layout_no_wrap(name.to_owned(), semibold(12.0), ink);
    let space = vec2(text.size().x + 2.0 * PADDING, HEIGHT);
    let (area, button) = ui.allocate_exact_size(space, Sense::click());
    background(ui, area, &button);
    if button.clicked() {
        button.scroll_to_me(None);
    }
    let place = pos2(area.left() + PADDING, line_top(ui, &text, area.center().y));
    ui.painter().galley(place, text, ink);
    button
}

/// Draws what is behind a button that opens a list. Returns the color to write with.
///
/// # Arguments
///
/// * `ui` - Where the button is.
/// * `area` - Its area.
/// * `button` - What the user does with it.
fn background(ui: &Ui, area: Rect, button: &Response) -> Color32 {
    let theme = Theme::of(ui);
    let is_open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(button));
    if button.hovered() || is_open {
        ui.painter().rect_filled(area, HEIGHT / 2.0, theme.hover);
    }
    if button.has_focus() {
        let ring = (HEIGHT / 2.0, theme.focus(), StrokeKind::Inside);
        ui.painter().rect_stroke(area, ring.0, ring.1, ring.2);
    }
    theme.text
}
