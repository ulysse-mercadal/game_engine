//! Blocks that describe the protocol: its transport and its messages.

use super::canvas::{Canvas, word};
use super::library::message_argument;
use super::value::{checked_field, empty_problem, name_field, small_button};
use editor_api::egui::{Response, Sense, Ui, vec2};
use editor_api::ui_kit::{
    Button, ButtonKind, Icon, Number, SMALL, Theme, caption, check_box, number, size, small_choice,
    tr, tr_with,
};
use network_script_types::{
    BlockKind, Edit, Expression, ExpressionKind, message_text, text_literal,
};
use network_types::{Field, Message, Sender};
use std::ops::Range;

const NEW_FIELD: &str = "value";
/// Of a new field. It does not lose anything, unlike smaller ones.
const NEW_KIND: &str = "f32";

impl Canvas<'_> {
    /// The block that chooses what carries the messages.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `name` - The name of the transport in the script.
    pub fn transport(&mut self, ui: &mut Ui, name: &Expression) {
        word(ui, tr("the games talk with"));
        let ExpressionKind::Text(current) = &name.kind else {
            return word(ui, self.script.part(&name.span));
        };
        let all = &self.library.transports;
        let labels: Vec<_> = all.iter().map(|it| it.label.as_str()).collect();
        let known = all.iter().find(|it| it.id == *current);
        let shown = known.map_or(current.as_str(), |it| &it.label);
        if let Some(chosen) = small_choice(ui, tr("Transport"), shown, &labels) {
            let text = text_literal(&all[chosen].id);
            self.result.edits.push(Edit::Value(name.span.clone(), text));
        }
        if let Some(known) = known.filter(|it| !it.help.is_empty()) {
            help(ui, &known.help);
        }
    }

    /// Whether the transport of the script loses nothing.
    fn is_stream(&self) -> bool {
        let blocks = &self.script.body().blocks;
        let name = blocks.iter().find_map(|block| match &block.kind {
            BlockKind::Transport(Expression {
                kind: ExpressionKind::Text(name),
                ..
            }) => Some(name),
            _ => None,
        });
        let transports = &self.library.transports;
        transports
            .iter()
            .any(|it| Some(&it.id) == name && it.is_stream)
    }

    /// The block that declares a message: its name, who sends it, how, and its fields.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `message` - The message.
    /// * `span` - Where it is in the text.
    pub fn message(&mut self, ui: &mut Ui, message: &Message, span: &Range<usize>) {
        let mut new = message.clone();
        ui.horizontal(|ui| self.message_title(ui, &mut new));
        ui.horizontal(|ui| self.delivery(ui, &mut new));
        let mut removed = None;
        for (index, field) in new.fields.iter_mut().enumerate() {
            ui.push_id(index, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    self.message_field(ui, field);
                    if small_button(ui, Icon::Close, tr("Remove the field")) {
                        removed = Some(index);
                    }
                });
            });
        }
        if let Some(index) = removed {
            new.fields.remove(index);
        }
        let add = Button::new(tr("Add a field")).icon(Icon::Add);
        if add.kind(ButtonKind::Quiet).show(ui).clicked() {
            new.fields.push(self.new_field(message));
        }
        if new != *message {
            self.result
                .edits
                .push(self.change_message(message, &new, span));
        }
    }

    /// The name of a message, who sends it, and its size.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `message` - The message, which gets the changes.
    fn message_title(&mut self, ui: &mut Ui, message: &mut Message) {
        word(ui, tr("message"));
        let current = &message.name;
        let check = |name: &str| self.name_problem(current, name);
        if let Some(name) = checked_field(ui, tr("Name of the message"), current, check) {
            message.name = name;
        }
        word(ui, tr("sent by"));
        let labels = Sender::ALL.map(|sender| match sender {
            Sender::Client => tr("the players"),
            Sender::Server => tr("the server"),
            Sender::Any => tr("everyone"),
        });
        let current = Sender::ALL.iter().position(|it| *it == message.sender);
        let current = labels[current.unwrap_or_default()];
        if let Some(chosen) = small_choice(ui, tr("Sent by"), current, &labels) {
            message.sender = Sender::ALL[chosen];
        }
        caption(ui, &self.size(message));
    }

    /// What is wrong with the new name of a message. Blocks cannot show one that Lua writes with a
    /// `\`, and games refuse two messages with the same name.
    ///
    /// # Arguments
    ///
    /// * `current` - Its name in the script.
    /// * `name` - Its new name.
    fn name_problem(&self, current: &str, name: &str) -> Option<&'static str> {
        if text_literal(name).contains('\\') {
            return Some(tr("Everything but \" and \\"));
        }
        let mut declared = self.script.declared_names().iter();
        if name != current && declared.any(|it| it == name) {
            return Some(tr("Another message has this name"));
        }
        empty_problem(name)
    }

    /// Whether a message must arrive, and in order. The user can only choose for a
    /// transport that can lose packets.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `message` - The message, which gets the changes.
    fn delivery(&self, ui: &mut Ui, message: &mut Message) {
        if self.is_stream() {
            return caption(ui, tr("Always arrives, in order, with this transport"));
        }
        let check = |ui: &mut Ui, label: &str, help_text: &str, value: &mut bool| {
            if check_box(ui, label, *value) {
                *value = !*value;
            }
            word(ui, label);
            help(ui, help_text);
        };
        check(
            ui,
            tr("must arrive"),
            tr("It is sent again until the other game has it."),
            &mut message.is_reliable,
        );
        check(
            ui,
            tr("in order"),
            tr("It never arrives after one that was sent later."),
            &mut message.is_ordered,
        );
    }

    /// The name and the kind of a field, with the options of this kind.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `content` - The field, which gets the changes.
    fn message_field(&mut self, ui: &mut Ui, content: &mut Field) {
        if let Some(name) = name_field(ui, tr("Name of the field"), &content.name) {
            content.name = name;
        }
        let library = self.library;
        let kinds = &library.kinds;
        let labels: Vec<_> = kinds.iter().map(|it| it.name.label.as_str()).collect();
        let kind = library.kind(&content.kind);
        let shown = kind.map_or(content.kind.as_str(), |it| &it.name.label);
        if let Some(chosen) = small_choice(ui, tr("Kind of the field"), shown, &labels) {
            content.kind.clone_from(&kinds[chosen].name.id);
            content.options.clear();
        }
        let Some(kind) = kind else {
            return;
        };
        for option in kind.options {
            let label = library.option_label(option.id);
            word(ui, label);
            let value = content.option(option);
            let options = Number {
                decimals: if option.step.is_some() { 0 } else { 2 },
                speed: 0.1,
                step: option.step,
                range: option.smallest..=option.largest,
                ..Number::default()
            };
            let edited = ui.allocate_ui(vec2(64.0, size::FIELD), |ui| {
                number(ui, option.id, value, &options)
            });
            if let Some(edited) = edited.inner.filter(|it| it.value.is_finite()) {
                let value = on_step(edited.value, option.step);
                content.options.insert(option.id.to_owned(), value);
                self.result.gesture = edited.gesture;
            }
        }
        if !kind.name.help.is_empty() {
            help(ui, &kind.name.help);
        }
    }

    /// A field to add to a message, with a name that is free.
    ///
    /// # Arguments
    ///
    /// * `message` - The message.
    fn new_field(&self, message: &Message) -> Field {
        let is_free = |name: &String| !message.fields.iter().any(|it| it.name == *name);
        let numbered = (2..).map(|number| format!("{NEW_FIELD}_{number}"));
        let mut names = std::iter::once(NEW_FIELD.to_owned()).chain(numbered);
        let kinds = &self.library.kinds;
        let kind = kinds.iter().find(|it| it.name.id == NEW_KIND);
        let kind = kind.or(kinds.first());
        Field {
            name: names.find(is_free).unwrap_or_default(),
            kind: kind.map_or(String::new(), |it| it.name.id.clone()),
            options: Default::default(),
        }
    }

    /// What the fields take, for the user.
    ///
    /// # Arguments
    ///
    /// * `message` - The message.
    fn size(&self, message: &Message) -> String {
        let bits = message.fields.iter().map(|field| self.library.bits(field));
        let known: usize = bits.clone().flatten().sum();
        let bytes = known.div_ceil(8);
        let size = [("size", &bytes as _)];
        match bits.clone().all(|it| it.is_some()) {
            true => tr_with("{size} bytes", &size),
            false => tr_with("{size} bytes or more", &size),
        }
    }

    /// The change of a declaration. Those who use the message follow its new name, unless
    /// another declaration has the old one.
    ///
    /// # Arguments
    ///
    /// * `old` - The message before.
    /// * `new` - The message after.
    /// * `span` - Where it is in the text.
    fn change_message(&self, old: &Message, new: &Message, span: &Range<usize>) -> Edit {
        let mut parts = vec![(span.clone(), message_text(new))];
        let declared = self.script.declared_names().iter();
        let is_alone = declared.filter(|it| **it == old.name).count() == 1;
        if old.name != new.name && is_alone {
            let uses = self
                .script
                .uses_of_message(&old.name, |call| message_argument(call, self.library));
            let name = text_literal(&new.name);
            parts.extend(uses.into_iter().map(|span| (span, name.clone())));
        }
        Edit::Several(parts)
    }
}

/// The closest multiple of a step to a number that the user wrote.
///
/// # Arguments
///
/// * `value` - The number.
/// * `step` - The step. `None` to keep the number.
fn on_step(value: f64, step: Option<f64>) -> f64 {
    step.map_or(value, |step| (value / step).round() * step)
}

/// A sign that explains when the mouse is over it.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `text` - The explanation.
fn help(ui: &mut Ui, text: &str) -> Response {
    let (area, response) = ui.allocate_exact_size(vec2(SMALL, size::ROW), Sense::hover());
    Icon::Info.paint(ui, area.center(), SMALL, Theme::of(ui).secondary);
    response.on_hover_text(text)
}
