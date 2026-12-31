use editor_api::egui::{
    Align, Color32, Frame, Id, Label, Layout, Margin, Rect, RichText, Ui, UiBuilder, vec2,
};
use editor_api::ui_kit::{Theme, semibold};

const MARGIN: f32 = 10.0;
/// Above what is in the corner.
const GAP: f32 = 6.0;

/// The room of what is in the corner of the view, and the pass that drew it.
#[derive(Clone, Copy)]
struct Corner {
    height: f32,
    pass: u64,
}

/// Where the view keeps its [`Corner`] between two passes.
///
/// # Arguments
///
/// * `area` - The whole view.
fn corner_id(area: Rect) -> Id {
    let place = [area.left(), area.top()].map(f32::to_bits);
    Id::unique(("view_corner", place))
}

/// How high what is in the [corner](view_corner) goes, with the margin around it.
///
/// # Arguments
///
/// * `ui` - What draws in the view.
/// * `area` - The whole view.
pub fn corner_height(ui: &Ui, area: Rect) -> f32 {
    let pass = ui.ctx().cumulative_pass_nr();
    let corner = ui.data(|data| data.get_temp::<Corner>(corner_id(area)));
    let corner = corner.filter(|corner| corner.pass + 1 >= pass);
    MARGIN + corner.map_or(0.0, |corner| corner.height + GAP)
}

/// Writes lines in the bottom left corner of the view, such as how many elements a mesh has.
///
/// # Arguments
///
/// * `ui` - What draws them.
/// * `area` - The whole view.
/// * `text` - The lines. Nothing is drawn without any.
pub fn view_corner(ui: &mut Ui, area: Rect, text: &str) {
    if text.is_empty() {
        return;
    }
    let id = corner_id(area);
    let frame = Frame::new()
        .fill(Color32::from_black_alpha(120))
        .corner_radius(8)
        .inner_margin(Margin::symmetric(8, 4));
    let layout = Layout::bottom_up(Align::Min);
    let place = area.shrink(MARGIN);
    let mut ui = ui.new_child(UiBuilder::new().max_rect(place).layout(layout));
    let drawn = frame.show(&mut ui, |ui| {
        let text = RichText::new(text).monospace().size(11.0);
        ui.add(Label::new(text.color(Color32::WHITE)).selectable(false));
    });
    let height = drawn.response.rect.height();
    let pass = ui.ctx().cumulative_pass_nr();
    ui.data_mut(|data| data.insert_temp(id, Corner { height, pass }));
}

/// Tells what a tool is doing, at the bottom of the view and above [what is in the corner](view_corner).
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `area` - The whole view.
/// * `text` - What happens.
/// * `help` - What the user can do next.
/// * `ink` - The color of `help`, for errors to be seen.
pub fn view_hint(ui: &mut Ui, area: Rect, text: &str, help: &str, ink: Color32) {
    const HEIGHT: f32 = 26.0;
    let theme = Theme::of(ui);
    let below = corner_height(ui, area);
    let space = vec2(area.width() - 2.0 * MARGIN, HEIGHT);
    let place = area.left_bottom() + vec2(MARGIN, -below - HEIGHT);
    let place = Rect::from_min_size(place, space);
    let mut ui = ui.new_child(UiBuilder::new().max_rect(place));
    let frame = Frame::new()
        .fill(theme.panel)
        .corner_radius(13)
        .inner_margin(Margin::symmetric(12, 5));
    frame.show(&mut ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(text).font(semibold(12.0)).color(theme.text));
            ui.label(RichText::new(help).size(12.0).color(ink));
        });
    });
}
