//! Values inside of blocks. Each one can be written, chosen, or replaced by another block.

use super::canvas::{Canvas, word};
use super::library::{Function, Library, message_argument, values_argument};
use super::{Dragged, Item};
use editor_api::egui::{
    Align, CornerRadius, FontId, Frame, Layout, Margin, Rect, Role, ScrollArea, Sense, Ui,
    UiBuilder, WidgetInfo, vec2,
};
use editor_api::ui_kit::{
    CHEVRON, Category, Entry, Icon, Theme, icon_button, menu, size, small_choice, text, text_width,
    tr,
};
use network_script_types::{Call, Edit, Expression, ExpressionKind, is_name, text_literal};
use network_types::ParameterKind;
use std::ops::Range;

/// Of a menu before it scrolls.
const HIGHEST: f32 = 400.0;

/// As Lua writes them, then as the user reads them.
const OPERATORS: [(&str, &str); 13] = [
    ("+", "+"),
    ("-", "−"),
    ("*", "×"),
    ("/", "÷"),
    ("==", "="),
    ("~=", "≠"),
    ("<", "<"),
    ("<=", "≤"),
    (">", ">"),
    (">=", "≥"),
    ("and", "and"),
    ("or", "or"),
    ("..", "then"),
];

/// What a value is for.
#[derive(Clone, Copy)]
pub struct Slot<'a> {
    kind: ParameterKind,
    name: &'a str,
    /// The arguments that come before.
    before: &'a [Expression],
}

impl<'a> Slot<'a> {
    /// A place that has nothing before it.
    ///
    /// # Arguments
    ///
    /// * `kind` - The kind of what goes there.
    /// * `name` - Its name.
    pub fn of(kind: ParameterKind, name: &'a str) -> Self {
        Self {
            kind,
            name,
            before: &[],
        }
    }
}

impl Canvas<'_> {
    /// Draws a value, that the user can change or drop another one on.
    ///
    /// A value in brackets has no shape of its own: what is inside already has one.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `value` - The value.
    /// * `slot` - What the value is for.
    pub fn value(&mut self, ui: &mut Ui, value: &Expression, slot: Slot) {
        ui.push_id(slot.name, |ui| {
            let area = match &value.kind {
                ExpressionKind::Call(call) if self.library.called(call).is_some() => {
                    self.called(ui, call, &value.span)
                }
                ExpressionKind::Operation {
                    left,
                    operator,
                    right,
                } => pill(ui, Category::Green, |ui| {
                    let part = |name| Slot::of(ParameterKind::Any, name);
                    self.value(ui, left, part("left"));
                    self.operator(ui, operator);
                    self.value(ui, right, part("right"));
                    self.replace_menu(ui, value);
                }),
                ExpressionKind::Group(inner) => {
                    return self.value(ui, inner, slot);
                }
                ExpressionKind::Table(fields) if slot.kind == ParameterKind::MessageValues => {
                    return self.message_values(ui, value, fields, slot);
                }
                _ => {
                    let choices = self.library.choices(slot.kind, slot.before);
                    let choice = match &value.kind {
                        ExpressionKind::Text(text) => choices.map(|all| (text, all)),
                        _ => None,
                    };
                    let shown = ui.scope(|ui| match choice {
                        Some((current, all)) => {
                            self.choice(ui, value, slot, current, &all);
                        }
                        None => {
                            self.written(ui, &value.span, slot.name);
                            self.replace_menu(ui, value);
                        }
                    });
                    shown.response.rect
                }
            };
            self.result.places.values.push((value.span.clone(), area));
        });
    }

    /// A call that gives a value, in a shape of its own. Returns where it is.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `call` - The call.
    /// * `span` - Where it is in the text.
    fn called(&mut self, ui: &mut Ui, call: &Call, span: &Range<usize>) -> Rect {
        let library = self.library;
        let Some(function) = library.called(call) else {
            return ui.min_rect();
        };
        let value = Expression {
            span: span.clone(),
            kind: ExpressionKind::Code,
        };
        pill(ui, function.category, |ui| {
            self.phrase(ui, function, call, span);
            self.replace_menu(ui, &value);
        })
    }

    /// The words of a function, with its arguments where they go.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `function` - The function.
    /// * `call` - The call.
    /// * `span` - Where it is in the text.
    pub fn phrase(&mut self, ui: &mut Ui, function: &Function, call: &Call, span: &Range<usize>) {
        let mut rest = function.phrase.as_str();
        while let Some((before, after)) = rest.split_once('{') {
            word(ui, before);
            let (name, after) = after.split_once('}').unwrap_or((after, ""));
            rest = after;
            let mut parameters = function.parameters.iter();
            let Some(index) = parameters.position(|it| it.name == name) else {
                continue;
            };
            let kind = function.parameters[index].kind;
            match call.arguments.get(index) {
                Some(argument) => {
                    let slot = Slot {
                        kind,
                        name,
                        before: &call.arguments[..index],
                    };
                    self.value(ui, argument, slot);
                    self.follow_message(call, index, span);
                }
                None => self.missing(ui, function, call, index),
            }
        }
        word(ui, rest);
    }

    /// Gives the values of a call the fields of a message, once the user chooses
    /// another message.
    ///
    /// # Arguments
    ///
    /// * `call` - The call.
    /// * `changed` - The position of the argument that may have changed.
    /// * `span` - Where it is in the text.
    fn follow_message(&mut self, call: &Call, changed: usize, span: &Range<usize>) {
        if message_argument(call, self.library) != Some(changed) {
            return;
        }
        let argument = &call.arguments[changed].span;
        let Some(Edit::Value(edited, name)) = self.result.edits.last() else {
            return;
        };
        let message = self.library.message(name.trim_matches('"'));
        let values = values_argument(call, self.library);
        let values = values.and_then(|index| call.arguments.get(index));
        let values = values.filter(|values| values.span.start > argument.end);
        let (Some(message), Some(values), true) = (message, values, edited == argument) else {
            return;
        };
        let known: Vec<_> = match &values.kind {
            ExpressionKind::Table(fields) => {
                let text = |(name, value): &(String, Expression)| {
                    (name.clone(), self.script.part(&value.span).to_owned())
                };
                fields.iter().map(text).collect()
            }
            _ => return,
        };
        let values_text = self.library.new_values(message, &known);
        let part = |range: Range<usize>| self.script.part(&range).to_owned();
        let text = [
            part(span.start..argument.start),
            name.clone(),
            part(argument.end..values.span.start),
            values_text,
            part(values.span.end..span.end),
        ];
        self.result.edits.pop();
        self.result
            .edits
            .push(Edit::Replace(span.clone(), text.concat()));
    }

    /// A control for an argument that the script leaves out. Only the first one has it.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `function` - The function.
    /// * `call` - The call.
    /// * `index` - The position of the argument.
    fn missing(&mut self, ui: &mut Ui, function: &Function, call: &Call, index: usize) {
        let Some(end) = call.end.filter(|_| call.arguments.len() == index) else {
            return;
        };
        let Some(parameter) = function.parameters.get(index) else {
            return;
        };
        let comma = if index == 0 { "" } else { ", " };
        let choices = self.library.choices(parameter.kind, &call.arguments);
        let Some(choices) = choices else {
            if small_button(ui, Icon::Add, tr("Add a value")) {
                let texts = call.arguments.iter();
                let texts: Vec<_> = texts
                    .map(|it| self.script.part(&it.span).to_owned())
                    .collect();
                let text = self.library.new_argument(function, parameter, &texts);
                let edit = Edit::Replace(end..end, format!("{comma}{text}"));
                self.result.edits.push(edit);
            }
            return;
        };
        let labels: Vec<_> = choices.iter().map(String::as_str).collect();
        let chosen = small_choice(ui, parameter.name, tr("everything"), &labels);
        if let Some(chosen) = chosen {
            let text = format!("{comma}{}", text_literal(&choices[chosen]));
            self.result.edits.push(Edit::Replace(end..end, text));
        }
    }

    /// A list to choose a value.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `value` - The value.
    /// * `slot` - What the value is for.
    /// * `current` - The current value, without quotes.
    /// * `all` - The values to choose from.
    fn choice(
        &mut self,
        ui: &mut Ui,
        value: &Expression,
        slot: Slot,
        current: &str,
        all: &[String],
    ) {
        let label = |choice| Library::choice_label(slot.kind, choice);
        let labels: Vec<_> = all.iter().map(|it| label(it)).collect();
        if let Some(chosen) = small_choice(ui, slot.name, label(current), &labels) {
            let text = text_literal(&all[chosen]);
            self.result
                .edits
                .push(Edit::Value(value.span.clone(), text));
        }
    }

    /// The text of a value, that the user can write.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `span` - Where it is in the text.
    /// * `name` - The name of the field, for the user.
    fn written(&mut self, ui: &mut Ui, span: &Range<usize>, name: &str) {
        let current = self.script.part(span);
        if let Some(text) = field(ui, name, current) {
            self.result.edits.push(Edit::Value(span.clone(), text));
        }
    }

    /// The name of a variable, or several ones.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `span` - Where it is in the text.
    /// * `label` - The name of the field, for the user.
    pub fn name(&mut self, ui: &mut Ui, span: &Range<usize>, label: &str) {
        if let Some(text) = field(ui, label, self.script.part(span)) {
            self.result.edits.push(Edit::Replace(span.clone(), text));
        }
    }

    /// A list to choose what an operation does.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `span` - Where the sign is in the text.
    fn operator(&mut self, ui: &mut Ui, span: &Range<usize>) {
        let current = self.script.part(span);
        let labels = OPERATORS.map(|(_, label)| tr(label));
        let known = OPERATORS.iter().position(|(text, _)| *text == current);
        let shown = known.map_or(current, |known| labels[known]);
        if let Some(chosen) = small_choice(ui, tr("Operation"), shown, &labels) {
            let text = OPERATORS[chosen].0.to_owned();
            self.result.edits.push(Edit::Operator(span.clone(), text));
        }
    }

    /// Each value of a message, with its name.
    ///
    /// If they are not those of the message, because it changed since, a button uses
    /// its fields.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `value` - The value.
    /// * `fields` - The names and the values that the script gives.
    /// * `slot` - What the value is for.
    fn message_values(
        &mut self,
        ui: &mut Ui,
        value: &Expression,
        fields: &[(String, Expression)],
        slot: Slot,
    ) {
        for (name, field) in fields {
            word(ui, name);
            self.value(ui, field, Slot::of(ParameterKind::Any, name));
        }
        let message = slot.before.iter().rev().find_map(|it| match &it.kind {
            ExpressionKind::Text(name) => self.library.message(name),
            _ => None,
        });
        let Some(message) = message else {
            return;
        };
        let has_all = message.fields.len() == fields.len()
            && message
                .fields
                .iter()
                .all(|field| fields.iter().any(|(name, _)| *name == field.name));
        if has_all {
            return;
        }
        let fix = small_button(ui, Icon::Restart, tr("Use the fields of the message"));
        if fix {
            let known = fields.iter().map(|(name, value)| {
                let text = self.script.part(&value.span).to_owned();
                (name.clone(), text)
            });
            let text = self.library.new_values(message, &known.collect::<Vec<_>>());
            self.result
                .edits
                .push(Edit::Value(value.span.clone(), text));
        }
    }

    /// A name that the user can drag to a value.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `name` - The name in the script.
    pub fn source(&mut self, ui: &mut Ui, name: &str) {
        let builder = UiBuilder::new().sense(Sense::drag()).id_salt(name);
        let shown = ui.scope_builder(builder, |ui| {
            pill(ui, Category::Purple, |ui| word(ui, name))
        });
        if shown.response.drag_started() {
            self.result.dragged = Some(Dragged {
                item: Item::Value(name.to_owned()),
                label: name.to_owned(),
                category: Category::Purple,
            });
        }
    }

    /// A small button to put something else in place of a value.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `value` - The value.
    fn replace_menu(&mut self, ui: &mut Ui, value: &Expression) {
        let (area, button) = ui.allocate_exact_size(vec2(14.0, size::ROW), Sense::click());
        let label = tr("Other value");
        button.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
        let theme = Theme::of(ui);
        let ink = if button.hovered() {
            theme.text
        } else {
            theme.secondary
        };
        Icon::ChevronDown.paint(ui, area.center(), CHEVRON, ink);
        let mut chosen = None;
        menu(&button, |ui| {
            ScrollArea::vertical().max_height(HIGHEST).show(ui, |ui| {
                chosen = self.other_values(ui, value);
            });
        });
        if let Some(text) = chosen {
            self.result
                .edits
                .push(Edit::Value(value.span.clone(), text));
        }
        button.on_hover_text(label);
    }

    /// What can go in place of a value. Returns the one that the user clicks, as it is
    /// written in the script.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `value` - The value.
    fn other_values(&self, ui: &mut Ui, value: &Expression) -> Option<String> {
        let mut chosen = None;
        let current = self.script.part(&value.span);
        let mut entry = |ui: &mut Ui, label: &str, text: String| {
            if Entry::new(label).show(ui).clicked() {
                chosen = Some(text);
            }
        };
        let variables = self.library.variables.iter().chain(&self.names);
        for name in variables {
            entry(ui, name, name.clone());
        }
        Entry::separator(ui);
        let operation = match value.kind {
            ExpressionKind::Operation { .. } => format!("({current}) + 1"),
            _ => format!("{current} + 1"),
        };
        entry(ui, tr("An operation"), operation);
        entry(ui, tr("A number"), "0".to_owned());
        entry(ui, tr("A text"), "\"\"".to_owned());
        entry(ui, tr("Yes"), "true".to_owned());
        entry(ui, tr("No"), "false".to_owned());
        Entry::separator(ui);
        let functions = self.library.functions.iter().filter(|it| it.gives_value);
        for function in functions {
            let label = plain_phrase(function);
            entry(ui, &label, self.library.new_call(function));
        }
        chosen
    }
}

/// The words of a function, with a sign for its arguments.
///
/// # Arguments
///
/// * `function` - The function.
pub fn plain_phrase(function: &Function) -> String {
    let words = function.phrase.split_whitespace();
    let words = words.map(|word| if word.starts_with('{') { "…" } else { word });
    let mut words: Vec<_> = words.collect();
    words.dedup();
    words.join(" ")
}

/// A value of several parts, in a shape. Returns where it is.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `category` - What gives its color.
/// * `content` - Draws what is inside.
fn pill(ui: &mut Ui, category: Category, content: impl FnOnce(&mut Ui)) -> Rect {
    let theme = Theme::of(ui);
    let frame = Frame::new()
        .fill(theme.category(category))
        .stroke((1.0, theme.outline))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::symmetric(9, 1));
    let line = |ui: &mut Ui| {
        ui.spacing_mut().interact_size.y = size::FIELD;
        ui.horizontal(content);
    };
    frame.show(ui, line).response.rect
}

/// A field as wide as its text, which cannot be empty. Returns the new text.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `name` - The name of the field, for the user.
/// * `current` - The current text.
pub fn field(ui: &mut Ui, name: &str, current: &str) -> Option<String> {
    checked_field(ui, name, current, empty_problem)
}

/// What is wrong with a text that must not be empty.
///
/// # Arguments
///
/// * `text` - The text.
pub fn empty_problem(text: &str) -> Option<&'static str> {
    text.trim().is_empty().then_some(tr("Write something"))
}

/// A field for something that Lua has to understand as a name. Returns the new text.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `name` - The name of the field, for the user.
/// * `current` - The current text.
pub fn name_field(ui: &mut Ui, name: &str, current: &str) -> Option<String> {
    checked_field(ui, name, current, |text| {
        (!is_name(text)).then_some(tr("Only letters without accents, digits and _"))
    })
}

/// A field as wide as its text. Returns the new text.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `name` - The name of the field, for the user.
/// * `current` - The current text.
/// * `check` - Tells what is wrong with a text.
pub fn checked_field(
    ui: &mut Ui,
    name: &str,
    current: &str,
    check: impl Fn(&str) -> Option<&'static str>,
) -> Option<String> {
    let width = text_width(ui, current, FontId::proportional(12.0));
    let space = vec2(width.clamp(16.0, 320.0) + 34.0, size::FIELD);
    let layout = Layout::left_to_right(Align::Center);
    let shown = ui.allocate_ui_with_layout(space, layout, |ui| {
        ui.set_max_width(space.x);
        text(ui, name, current, check)
    });
    shown.inner
}

/// A button with only an icon. Returns whether the user clicks it.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `icon` - The icon.
/// * `name` - What it does, for the user.
pub fn small_button(ui: &mut Ui, icon: Icon, name: &str) -> bool {
    icon_button(ui, icon, name).clicked()
}
