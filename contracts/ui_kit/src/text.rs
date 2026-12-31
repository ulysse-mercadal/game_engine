use crate::paint::{field, ink, input, line_text, line_top};
use crate::tr;
use crate::{Icon, SEVERAL, SMALL, Theme, size};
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

/// A text that is not complete.
#[derive(Clone)]
struct Draft {
    /// The text that the user started from.
    first: String,
    text: String,
    /// The last frame where it was shown.
    frame: u64,
}

impl Draft {
    /// Where the draft of a field is kept.
    ///
    /// # Arguments
    ///
    /// * `id` - The id of the field.
    fn id(id: Id) -> Id {
        id.with("draft")
    }

    /// The draft of a field. `None` if the field was away since, such as in a closed
    /// panel: the user does not expect the text to come back.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the field is.
    /// * `id` - The id of the field.
    fn load(ui: &Ui, id: Id) -> Option<Self> {
        let draft = ui.data(|data| data.get_temp::<Self>(Self::id(id)))?;
        let is_recent = draft.frame + 1 >= ui.ctx().cumulative_frame_nr();
        is_recent.then_some(draft)
    }

    /// The draft of a field where the user starts to write.
    ///
    /// # Arguments
    ///
    /// * `text` - The text to start from.
    fn new(text: &str) -> Self {
        Self {
            first: text.to_owned(),
            text: text.to_owned(),
            frame: 0,
        }
    }

    /// Keeps what the user has written so far.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the field is.
    /// * `id` - The id of the field.
    fn store(mut self, ui: &Ui, id: Id) {
        self.frame = ui.ctx().cumulative_frame_nr();
        ui.data_mut(|data| data.insert_temp(Self::id(id), self));
    }

    /// Forgets the draft, once the user has left.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the field is.
    /// * `id` - The id of the field.
    fn remove(ui: &Ui, id: Id) {
        ui.data_mut(|data| data.remove::<Self>(Self::id(id)));
    }
}

/// Whether the user is writing in a widget, or has just left it. It has to be asked at
/// each frame.
///
/// # Arguments
///
/// * `ui` - Where the field is.
/// * `id` - The id of the widget.
pub fn is_written(ui: &Ui, id: Id) -> bool {
    if !ui.is_enabled() {
        return false;
    }
    let has_focus = ui.memory_mut(|memory| {
        memory.interested_in_focus(id, ui.layer_id());
        memory.has_focus(id)
    });
    has_focus || Draft::load(ui, id).is_some()
}

/// Lets the user write in an area, starting from a text that is selected. Only for the
/// frames where [`is_written`]. Returns the response, the text so far and what became of
/// it.
///
/// The keys that leave a field take the focus away before it is drawn: the text then
/// comes from the draft. A text that is the same as at the start is cancelled, because
/// what it stands for may have changed meanwhile.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `id` - The id of the field.
/// * `area` - Where the text is.
/// * `initial` - The text to start from.
/// * `font` - The font of the text.
pub fn write(
    ui: &mut Ui,
    id: Id,
    area: Rect,
    initial: &str,
    font: FontId,
) -> (Response, String, Written) {
    let draft = Draft::load(ui, id);
    if draft.is_none() {
        select_all(ui, id, initial);
    }
    let mut draft = draft.unwrap_or_else(|| Draft::new(initial));
    let has_focus = ui.memory(|memory| memory.has_focus(id));
    let response = match has_focus {
        true => edit(ui, id, area, &mut draft.text, font),
        false => ui.interact(area, id.with("left"), Sense::hover()),
    };
    if has_focus && !response.lost_focus() {
        let text = draft.text.clone();
        draft.store(ui, id);
        return (response, text, Written::NotYet);
    }
    Draft::remove(ui, id);
    let is_given_up = ui.input(|input| input.key_pressed(Key::Escape));
    let written = match is_given_up || draft.text == draft.first {
        true => Written::Cancelled,
        false => Written::Done(draft.text.clone()),
    };
    (response, draft.text, written)
}

/// Draws the text that has the focus.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `id` - The id of the field.
/// * `area` - Where the text is.
/// * `text` - What the user writes.
/// * `font` - The font of the text.
fn edit(ui: &mut Ui, id: Id, area: Rect, text: &mut String, font: FontId) -> Response {
    let area = on_line(ui, area, &font);
    let edit = TextEdit::singleline(text)
        .id(id)
        .font(font)
        .text_color(Theme::of(ui).text)
        .frame(Frame::NONE)
        .align(Align2::LEFT_CENTER)
        .min_size(area.size())
        .desired_width(area.width());
    let layout = Layout::left_to_right(Align::Center);
    let mut inside = ui.new_child(UiBuilder::new().max_rect(area).layout(layout));
    inside.add(edit)
}

/// Moves the area of a field, for its text to be where [`line_text`] would draw it.
///
/// # Arguments
///
/// * `ui` - Where the field is.
/// * `area` - The field.
/// * `font` - The font of the text.
fn on_line(ui: &Ui, area: Rect, font: &FontId) -> Rect {
    let painter = ui.painter();
    let line = painter.layout_no_wrap("0".to_owned(), font.clone(), Color32::WHITE);
    let middle = area.center().y;
    let centered = middle - line.size().y / 2.0;
    area.translate(vec2(0.0, line_top(ui, &line, middle) - centered))
}

/// Selects a whole text, for what the user writes to replace it.
///
/// # Arguments
///
/// * `ui` - Where the field is.
/// * `id` - The id of the field.
/// * `text` - The text.
fn select_all(ui: &Ui, id: Id, text: &str) {
    let mut state = TextEditState::load(ui.ctx(), id).unwrap_or_default();
    let end = CCursor::new(text.chars().count());
    let all = CCursorRange::two(CCursor::default(), end);
    state.cursor.set_char_range(Some(all));
    state.store(ui.ctx(), id);
}

/// A text that is changed once it is complete. Escape gives it up.
///
/// If several things differ, an empty text changes nothing.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `name` - What the text is.
/// * `value` - The text now. `None` if several things differ.
/// * `problem` - Tells what is wrong with a text, which is then refused.
pub fn text<'a>(
    ui: &mut Ui,
    name: &str,
    value: impl Into<Option<&'a str>>,
    problem: impl Fn(&str) -> Option<&'static str>,
) -> Option<String> {
    let id = text_id(ui, name);
    let space = vec2(ui.available_width(), size::FIELD);
    let (_, area) = ui.allocate_space(space);
    let inside = area.shrink2(vec2(12.0, 0.0));
    let font = FontId::proportional(12.0);
    let value = value.into();
    if !is_written(ui, id) {
        at_rest(ui, id, area, name, value.unwrap_or(tr(SEVERAL)));
        return None;
    }
    let draft = Draft::load(ui, id);
    let is_refused = draft.is_some_and(|draft| problem(&draft.text).is_some());
    input(ui, area, is_refused);
    let (response, text, written) = write(ui, id, inside, value.unwrap_or_default(), font);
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
        Written::Done(text) if text != value.unwrap_or_default() => Some(text),
        _ => None,
    }
}

/// What the user is writing in a [`text`], whether it would be refused or not. `None` if they
/// are not writing in it.
///
/// Before the field is drawn, it is the text of the last frame, even if the user is about to leave it.
/// After, it has what they just wrote.
///
/// # Arguments
///
/// * `ui` - What the field is drawn in.
/// * `name` - What the text is, as the field has it.
pub fn text_being_written(ui: &Ui, name: &str) -> Option<String> {
    Draft::load(ui, text_id(ui, name)).map(|draft| draft.text)
}

/// The id of a [`text`].
///
/// # Arguments
///
/// * `ui` - What the field is drawn in.
/// * `name` - What the text is.
fn text_id(ui: &Ui, name: &str) -> Id {
    ui.scope_id().with(("text", name))
}

/// Draws the text while nobody writes it. A click starts to.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `id` - The id of the field.
/// * `area` - The field.
/// * `name` - What the text is.
/// * `value` - What to show.
fn at_rest(ui: &Ui, id: Id, area: Rect, name: &str, value: &str) {
    let inside = area.shrink2(vec2(12.0, 0.0));
    let font = FontId::proportional(12.0);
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
}

/// Lets the user write in place of something else, such as the name of a row, until they
/// leave or press Enter.
///
/// It asks for the focus only once, because the user may leave later.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `id` - The id of the field.
/// * `area` - What to write over.
/// * `value` - The text to start from.
pub fn write_over(ui: &mut Ui, id: Id, area: Rect, value: &str) -> Written {
    if !is_written(ui, id) {
        ui.memory_mut(|memory| memory.request_focus(id));
    }
    input(ui, area, false);
    let inside = area.shrink2(vec2(10.0, 0.0));
    write(ui, id, inside, value, FontId::proportional(12.0)).2
}

/// A field that filters a list as the user writes.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `hint` - What the empty field shows.
/// * `wanted` - What the user looks for.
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

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event, Modifiers, RawInput};

    /// Fields in a window, driven by keys.
    struct Form {
        ctx: Context,
        values: Vec<String>,
        /// The one that cannot be used.
        disabled: Option<usize>,
    }

    impl Form {
        /// The first field has the focus.
        fn new() -> Self {
            let mut form = Self {
                ctx: Context::default(),
                values: vec!["one".to_owned(), "two".to_owned()],
                disabled: None,
            };
            form.frame(Vec::new());
            form.focus_first();
            form
        }

        fn focus_first(&mut self) {
            self.press(Key::Tab);
        }

        /// Draws the form.
        ///
        /// # Arguments
        ///
        /// * `events` - What the user does.
        fn frame(&mut self, events: Vec<Event>) {
            let input = RawInput {
                events,
                ..RawInput::default()
            };
            let (values, disabled) = (&mut self.values, self.disabled);
            let mut output = self.ctx.run_ui(input, |ui| {
                for (index, value) in values.iter_mut().enumerate() {
                    let field = |ui: &mut Ui| text(ui, &index.to_string(), &**value, |_| None);
                    let new = ui.add_enabled_ui(disabled != Some(index), field).inner;
                    *value = new.unwrap_or(std::mem::take(value));
                }
            });
            output.textures_delta.clear();
        }

        /// Presses a key, then releases it.
        ///
        /// # Arguments
        ///
        /// * `key` - The key.
        fn press(&mut self, key: Key) {
            let event = |pressed| Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            };
            self.frame(vec![event(true)]);
            self.frame(vec![event(false)]);
        }

        /// Writes a text where the focus is.
        ///
        /// # Arguments
        ///
        /// * `text` - The text.
        fn write(&mut self, text: &str) {
            self.frame(vec![Event::Text(text.to_owned())]);
        }
    }

    #[test]
    fn tab_keeps_a_text_and_goes_to_the_next_field() {
        let mut form = Form::new();
        form.write("first");
        form.press(Key::Tab);
        form.write("second");
        form.press(Key::Enter);
        assert_eq!(form.values, ["first", "second"]);
    }

    #[test]
    fn a_text_that_was_given_up_does_not_come_back() {
        let mut form = Form::new();
        form.write("first");
        form.press(Key::Escape);
        assert_eq!(form.values[0], "one");
        form.focus_first();
        form.press(Key::Enter);
        assert_eq!(form.values[0], "one");
    }

    #[test]
    fn a_text_left_as_it_was_keeps_what_changed_meanwhile() {
        for key in [Key::Enter, Key::Tab] {
            let mut form = Form::new();
            form.frame(Vec::new());
            form.values[0] = "changed".to_owned();
            form.frame(Vec::new());
            form.press(key);
            assert_eq!(form.values[0], "changed", "{key:?}");
        }
    }

    #[test]
    fn tab_goes_over_a_field_that_cannot_be_used() {
        let mut form = Form::new();
        form.values.push("three".to_owned());
        form.disabled = Some(1);
        form.press(Key::Tab);
        form.write("x");
        form.press(Key::Enter);
        assert_eq!(form.values, ["one", "two", "x"]);
    }
}
