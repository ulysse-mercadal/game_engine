use crate::paint::{field, ink, input, line_text, line_top};
use crate::{Icon, SMALL, Theme, size};
use egui::text::{CCursor, CCursorRange};
use egui::text_edit::TextEditState;
use egui::{
    Align, Align2, Color32, FontId, Frame, Id, Key, Layout, Rect, Response, Role, Sense, TextEdit,
    Ui, UiBuilder, WidgetInfo, vec2,
};

/// What became of a text that was being written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Written {
    NotYet,
    Cancelled,
    Done(String),
}

/// Whether the user is writing in this widget. It has to be asked at each frame.
pub fn is_written(ui: &Ui, id: Id) -> bool {
    ui.is_enabled()
        && ui.memory_mut(|memory| {
            memory.interested_in_focus(id, ui.layer_id());
            memory.has_focus(id)
        })
}

/// Lets the user write in an area, starting from a text that is selected. Only for the
/// frames where [`is_written`]. Returns the response, the text so far and what became of
/// it.
pub fn write(
    ui: &mut Ui,
    id: Id,
    area: Rect,
    initial: &str,
    font: FontId,
) -> (Response, String, Written) {
    let memory = id.with("written");
    let kept = ui.data(|data| data.get_temp::<String>(memory));
    let is_new = kept.is_none();
    let mut text = kept.unwrap_or_else(|| initial.to_owned());
    if is_new {
        select_all(ui, id, &text);
    }
    let area = on_line(ui, area, &font);
    let color = Theme::of(ui).text;
    let edit = TextEdit::singleline(&mut text)
        .id(id)
        .font(font)
        .text_color(color)
        .frame(Frame::NONE)
        .align(Align2::LEFT_CENTER)
        .min_size(area.size())
        .desired_width(area.width());
    let layout = Layout::left_to_right(Align::Center);
    let mut inside = ui.new_child(UiBuilder::new().max_rect(area).layout(layout));
    let response = inside.add(edit);
    if !response.lost_focus() {
        ui.data_mut(|data| data.insert_temp(memory, text.clone()));
        return (response, text, Written::NotYet);
    }
    ui.data_mut(|data| data.remove::<String>(memory));
    let is_cancelled = ui.input(|input| input.key_pressed(Key::Escape));
    let written = match is_cancelled {
        true => Written::Cancelled,
        false => Written::Done(text.clone()),
    };
    (response, text, written)
}

/// Moves the area of a field, for its text to be where [`line_text`] would draw it.
fn on_line(ui: &Ui, area: Rect, font: &FontId) -> Rect {
    let painter = ui.painter();
    let line = painter.layout_no_wrap("0".to_owned(), font.clone(), Color32::WHITE);
    let middle = area.center().y;
    let centered = middle - line.size().y / 2.0;
    area.translate(vec2(0.0, line_top(ui, &line, middle) - centered))
}

fn select_all(ui: &Ui, id: Id, text: &str) {
    let mut state = TextEditState::load(ui.ctx(), id).unwrap_or_default();
    let end = CCursor::new(text.chars().count());
    let all = CCursorRange::two(CCursor::default(), end);
    state.cursor.set_char_range(Some(all));
    state.store(ui.ctx(), id);
}

/// A text that is changed once it is complete. Escape gives it up. `problem` tells what
/// is wrong with a text, which is then refused.
pub fn text(
    ui: &mut Ui,
    name: &str,
    value: &str,
    problem: impl Fn(&str) -> Option<&'static str>,
) -> Option<String> {
    let id = ui.scope_id().with(("text", name));
    let space = vec2(ui.available_width(), size::FIELD);
    let (_, area) = ui.allocate_space(space);
    let inside = area.shrink2(vec2(12.0, 0.0));
    let font = FontId::proportional(12.0);
    if !is_written(ui, id) {
        let response = ui.interact(area, id, Sense::click());
        let enabled = ui.is_enabled();
        response.widget_info(|| {
            let mut info = WidgetInfo::text_edit(enabled, value, value, "");
            info.label = Some(name.to_owned());
            info
        });
        field(ui, area, &response);
        let shown = line_text(ui, inside, value, font, ink(ui), Align2::LEFT_CENTER);
        if response.clicked() {
            response.request_focus();
        }
        if shown.is_cut {
            response.on_hover_text(value);
        }
        return None;
    }
    let so_far = ui.data(|data| data.get_temp::<String>(id.with("written")));
    input(
        ui,
        area,
        so_far.is_some_and(|text| problem(&text).is_some()),
    );
    let (response, text, written) = write(ui, id, inside, value, font);
    if let Some(problem) = problem(&text) {
        let theme = Theme::of(ui);
        let tooltip = egui::Tooltip::always_open(
            ui.ctx().clone(),
            ui.layer_id(),
            id.with("problem"),
            response.rect.translate(vec2(-12.0, 4.0)),
        );
        tooltip.show(|ui| ui.colored_label(theme.error, problem));
        return None;
    }
    match written {
        Written::Done(text) if text != value => Some(text),
        _ => None,
    }
}

/// Lets the user write in place of something else, such as the name of a row, until they
/// leave or press Enter.
pub fn write_over(ui: &mut Ui, id: Id, area: Rect, value: &str) -> Written {
    if !is_written(ui, id) {
        ui.memory_mut(|memory| memory.request_focus(id));
    }
    input(ui, area, false);
    let inside = area.shrink2(vec2(10.0, 0.0));
    write(ui, id, inside, value, FontId::proportional(12.0)).2
}

/// A field that filters a list as the user writes.
pub fn search(ui: &mut Ui, hint: &str, wanted: &mut String) -> Response {
    let theme = Theme::of(ui);
    let space = vec2(ui.available_width(), size::SEARCH);
    let (_, area) = ui.allocate_space(space);
    let id = ui.scope_id().with(("search", hint));
    match ui.memory(|memory| memory.has_focus(id)) {
        true => input(ui, area, false),
        false => {
            let around = ui.interact(area, id.with("around"), Sense::click());
            field(ui, area, &around);
            if around.clicked() {
                ui.memory_mut(|memory| memory.request_focus(id));
            }
        }
    }
    let icon = area.left_center() + vec2(17.0, 0.0);
    Icon::Search.paint(ui, icon, SMALL, theme.muted);
    let mut inside = area.shrink2(vec2(12.0, 0.0));
    inside.min.x += 19.0;
    let edit = TextEdit::singleline(wanted)
        .id(id)
        .frame(Frame::NONE)
        .text_color(theme.text)
        .hint_text(egui::RichText::new(hint).color(theme.muted))
        .align(Align2::LEFT_CENTER)
        .min_size(inside.size())
        .desired_width(inside.width());
    let layout = Layout::left_to_right(Align::Center);
    let inside = on_line(ui, inside, &FontId::proportional(12.0));
    let mut child = ui.new_child(UiBuilder::new().max_rect(inside).layout(layout));
    let response = child.add(edit);
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::TextInput, enabled, hint));
    response
}
