use editor_api::PanelContext;
use editor_api::egui::{
    Popup, Rect, Response, Role, Sense, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use editor_api::ui_kit::{CHEVRON, Icon, SMALL, Theme, line_top, semibold};
use engine_api::ecs::Resource;

engine_api::extension_point! {
    /// Buttons over the view, after its own. They are only there while no game runs.
    pub ViewButtons("scene.view_buttons"): dyn ViewButton
}

/// A button over the view, such as the one of the options of what a plugin draws there.
pub trait ViewButton: Send + Sync {
    /// The one with the smallest number comes first.
    fn order(&self) -> i32;

    /// The only [`Workspace`](editor_api::Workspace) that has it, by id, with those that
    /// [have its tools](editor_api::Workspace::with_tools_of). `None` for all of them.
    fn workspace(&self) -> Option<&str> {
        None
    }

    /// Draws it, at each frame.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw. Buttons go from left to right.
    /// * `ctx` - What the button can read and change.
    fn ui(&self, ui: &mut Ui, ctx: &mut PanelContext);
}

/// The room that the buttons of the view take below its top, for tools that put others there. It is in the
/// session, and is the one of the frame before.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
#[resource(id = "scene.view_bar")]
pub struct ViewBar {
    pub height: f32,
}

impl ViewBar {
    /// The room that the axes of the view take on the right.
    pub const AXES: f32 = 80.0;
    /// The room of what [tools say](crate::view_hint) at the bottom of the view.
    pub const HINT: f32 = 44.0;
    /// The same with a line above it on the left, such as how many elements a mesh has.
    pub const LINES: f32 = 72.0;
}

impl Default for ViewBar {
    fn default() -> Self {
        Self { height: 46.0 }
    }
}

/// A button over the view that opens a menu or a window, which the caller shows.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `icon` - The icon.
/// * `label` - What is written on it, such as the current choice.
/// * `name` - What it is for, for screen readers.
pub fn view_menu_button(ui: &mut Ui, icon: Icon, label: &str, name: &str) -> Response {
    const HEIGHT: f32 = 28.0;
    let theme = Theme::of(ui);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), semibold(12.0), theme.text);
    let space = vec2(galley.size().x + 63.0, HEIGHT);
    let (area, response) = ui.allocate_exact_size(space, Sense::click());
    response.widget_info(|| {
        let mut info = WidgetInfo::labeled(Role::ComboBox, true, name);
        info.current_text_value = Some(label.to_owned());
        info
    });
    let radius = HEIGHT / 2.0;
    ui.painter().rect_filled(area, radius, theme.panel);
    if response.hovered() || Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response)) {
        let inside = area.shrink(2.0);
        ui.painter()
            .rect_filled(inside, inside.height() / 2.0, theme.button);
    }
    if response.has_focus() {
        ui.painter()
            .rect_stroke(area, radius, theme.focus(), StrokeKind::Inside);
    }
    icon.paint(ui, area.left_center() + vec2(20.0, 0.0), SMALL, theme.text);
    let place = pos2(area.left() + 33.0, line_top(ui, &galley, area.center().y));
    ui.painter().galley(place, galley, theme.text);
    let chevron = area.right_center() - vec2(17.0, 0.0);
    Icon::ChevronDown.paint(ui, chevron, CHEVRON, theme.secondary);
    response
}

/// Turns something on the image on and off.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `icon` - The icon.
/// * `name` - What it shows, for the user.
/// * `is_on` - Whether it is on, which a click changes.
pub fn view_toggle(ui: &mut Ui, icon: Icon, name: &str, is_on: &mut bool) {
    const HEIGHT: f32 = 28.0;
    let theme = Theme::of(ui);
    let pill =
        |ui: &Ui, area: Rect, fill| ui.painter().rect_filled(area, area.height() / 2.0, fill);
    let (area, response) = ui.allocate_exact_size(vec2(33.0, HEIGHT), Sense::click());
    if response.clicked() {
        *is_on = !*is_on;
    }
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, *is_on, name));
    pill(ui, area, theme.panel);
    let ink = match (*is_on, response.hovered()) {
        (true, _) => {
            pill(ui, area.shrink(2.0), theme.selection);
            theme.on_selection
        }
        (false, true) => {
            pill(ui, area.shrink(2.0), theme.button);
            theme.text
        }
        (false, false) => theme.secondary,
    };
    if response.has_focus() {
        let (radius, kind) = (area.height() / 2.0, StrokeKind::Inside);
        ui.painter().rect_stroke(area, radius, theme.focus(), kind);
    }
    icon.paint(ui, area.center(), SMALL, ink);
    response.on_hover_text(name);
}
