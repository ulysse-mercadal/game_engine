//! Draws the blocks of a script, one inside of the other.

use super::library::Library;
use super::value::Slot;
use super::{Dragged, Item, Places};
use editor_api::egui::{
    Color32, Frame, Id, Label, Margin, Rect, Response, RichText, Sense, Shape, Stroke, StrokeKind,
    Ui, UiBuilder, pos2, vec2,
};
use editor_api::ui_kit::{Category, Entry, Icon, Theme, context_menu, tr};
use network_script_types::{
    Block, BlockKind, Body, Call, Edit, Expression, ExpressionKind, Path, Script,
};
use network_types::{Moment, ParameterKind};
use std::ops::Range;

/// Of the bar on the left of what a block holds.
const BAR: f32 = 10.0;
const RADIUS: f32 = 7.0;
/// Of a place where nothing is yet.
const EMPTY: f32 = 24.0;

pub struct Canvas<'a> {
    pub script: &'a Script,
    pub library: &'a Library,
    /// Names that the current place can use, apart from those of the whole script.
    pub names: Vec<String>,
    pub result: Outcome,
}

/// What the user did.
#[derive(Default)]
pub struct Outcome {
    pub edits: Vec<Edit>,
    /// Set while the mouse is held, when more changes are likely to follow.
    pub gesture: Option<Id>,
    pub dragged: Option<Dragged>,
    pub selected: Option<Path>,
    pub wants_code: bool,
    pub places: Places,
}

impl<'a> Canvas<'a> {
    /// Starts to draw a script.
    ///
    /// # Arguments
    ///
    /// * `script` - The script.
    /// * `library` - What blocks know about the project.
    /// * `selected` - The place of the selected block.
    pub fn new(script: &'a Script, library: &'a Library, selected: Option<Path>) -> Self {
        Self {
            script,
            library,
            names: Vec::new(),
            result: Outcome {
                selected,
                ..Outcome::default()
            },
        }
    }

    /// What the user did, once everything is drawn.
    pub fn finish(self) -> Outcome {
        self.result
    }

    /// Draws the whole script.
    ///
    /// The margin leaves room for the outline of the first blocks.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    pub fn script(&mut self, ui: &mut Ui) {
        Frame::new().inner_margin(4).show(ui, |ui| {
            self.body(ui, self.script.body(), &Path::top(0));
        });
    }

    /// Draws blocks one below the other, with the places where another one can go. A block can
    /// use the variables that are declared before it. Those of the whole script are already known.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `body` - The blocks.
    /// * `first` - The place of the first block.
    fn body(&mut self, ui: &mut Ui, body: &Body, first: &Path) {
        let known = self.names.len();
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            for (index, block) in body.blocks.iter().enumerate() {
                let path = first.after(index);
                let top = ui.next_widget_position();
                self.add_place(path.clone(), top.x, top.y - 1.5);
                ui.push_id(index, |ui| self.block(ui, block, &path));
                if let BlockKind::Local { name, .. } = &block.kind
                    && path != Path::top(index)
                {
                    self.names.push(self.script.part(name).to_owned());
                }
            }
            let end = first.after(body.blocks.len());
            if body.blocks.is_empty() {
                let (area, _) = ui.allocate_exact_size(vec2(150.0, EMPTY), Sense::hover());
                let line = Stroke::new(1.0, Theme::of(ui).outline);
                let painter = ui.painter();
                painter.rect_stroke(area, RADIUS, line, StrokeKind::Inside);
                self.result.places.blocks.push((end, area));
            } else {
                let bottom = ui.min_rect().left_bottom();
                self.add_place(end, bottom.x, bottom.y + 1.5);
            }
        });
        self.names.truncate(known);
    }

    /// Adds a place where a block can go, between two others.
    ///
    /// # Arguments
    ///
    /// * `path` - The place in the script.
    /// * `left` - Where it starts on the screen.
    /// * `middle` - The height of its middle on the screen.
    fn add_place(&mut self, path: Path, left: f32, middle: f32) {
        let area = Rect::from_center_size(pos2(left + 70.0, middle), vec2(140.0, 3.0));
        self.result.places.blocks.push((path, area));
    }

    /// Draws a block with its comment, which the user can select, drag or change.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `block` - The block.
    /// * `path` - The place of the block in the script.
    fn block(&mut self, ui: &mut Ui, block: &Block, path: &Path) {
        if let Some(comment) = &block.comment {
            let lines = self.script.part(comment).lines();
            for line in lines {
                let line = line.trim().trim_start_matches('-').trim();
                let text = RichText::new(line).small().color(Theme::of(ui).muted);
                ui.add(Label::new(text).selectable(false).extend());
            }
        }
        let category = self.category(&block.kind);
        let color = Theme::of(ui).category(category);
        let behind = ui.painter().add(Shape::Noop);
        let known = self.names.len();
        let builder = UiBuilder::new().sense(Sense::click_and_drag());
        let drawn = ui.scope_builder(builder, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            self.content(ui, block, path)
        });
        self.names.truncate(known);
        let area = drawn.response.rect;
        ui.painter()
            .set(behind, Shape::Vec(shapes(area, &drawn.inner, color)));
        let response = drawn.response;
        if self.result.selected.as_ref() == Some(path) {
            let line = Stroke::new(1.5, Theme::of(ui).green_text);
            let painter = ui.painter();
            painter.rect_stroke(area.expand(1.0), RADIUS, line, StrokeKind::Outside);
        }
        if response.drag_started() {
            let text = self.script.part(&block.span);
            self.result.dragged = Some(Dragged {
                item: Item::Block(path.clone()),
                label: text.lines().next().unwrap_or_default().to_owned(),
                category,
            });
        }
        if response.clicked() {
            self.result.selected = Some(path.clone());
        }
        if response.double_clicked() && block.kind == BlockKind::Code {
            self.result.wants_code = true;
        }
        self.block_menu(&response, block, path);
    }

    /// The menu of a block, to copy it or to remove it. No block stays selected then, because
    /// those after it are not where they were.
    ///
    /// # Arguments
    ///
    /// * `response` - The block, with what the mouse does on it.
    /// * `block` - The block.
    /// * `path` - The place of the block in the script.
    fn block_menu(&mut self, response: &Response, block: &Block, path: &Path) {
        context_menu(response, |ui| {
            let duplicate = Entry::new(tr("Duplicate")).icon(Icon::Duplicate).show(ui);
            if duplicate.clicked() {
                let text = self.script.copy_of(block);
                self.result.edits.push(Edit::Insert(path.after(1), text));
                self.result.selected = None;
            }
            let delete = Entry::new(tr("Delete")).icon(Icon::Delete).show(ui);
            if delete.clicked() {
                self.result.edits.push(Edit::Remove(path.clone()));
                self.result.selected = None;
            }
        });
    }

    /// The category of a block, which gives its color.
    ///
    /// # Arguments
    ///
    /// * `kind` - What the block does.
    fn category(&self, kind: &BlockKind) -> Category {
        match kind {
            BlockKind::Transport(_) | BlockKind::Rate(_) | BlockKind::Message(_) => Category::Cyan,
            BlockKind::Event { .. } => Category::Yellow,
            BlockKind::Call(call) => {
                let function = self.library.called(call);
                function.map_or(Category::Purple, |function| function.category)
            }
            BlockKind::Local { .. } | BlockKind::Assign { .. } => Category::Purple,
            BlockKind::If { .. } | BlockKind::Count { .. } | BlockKind::Each { .. } => {
                Category::Orange
            }
            BlockKind::Code => Category::Purple,
        }
    }

    /// Draws what is in a block. Returns where its lines are, apart from the blocks
    /// that it holds.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `block` - The block.
    /// * `path` - The place of the block in the script.
    fn content(&mut self, ui: &mut Ui, block: &Block, path: &Path) -> Vec<Rect> {
        let script = self.script;
        match &block.kind {
            BlockKind::Transport(name) => vec![row(ui, |ui| self.transport(ui, name))],
            BlockKind::Rate(rate) => vec![row(ui, |ui| {
                word(ui, tr("send"));
                self.value(ui, rate, Slot::of(ParameterKind::Number, "rate"));
                word(ui, tr("times per second"));
            })],
            BlockKind::Message(message) => vec![column(ui, |ui| {
                self.message(ui, message, &block.span);
            })],
            BlockKind::Event {
                moment,
                choice,
                parameters,
                body,
            } => {
                let first = row(ui, |ui| {
                    self.event(ui, *moment, choice.as_ref(), parameters)
                });
                self.add_event_names(*moment, choice.as_ref(), parameters);
                self.inside(ui, body, &path.inside(0, 0));
                vec![first, end(ui)]
            }
            BlockKind::Call(call) => vec![row(ui, |ui| self.call(ui, call, &block.span))],
            BlockKind::Local { name, value } => vec![row(ui, |ui| {
                word(ui, tr("variable"));
                self.name(ui, name, tr("Name of the variable"));
                if let Some(value) = value {
                    word(ui, "=");
                    self.value(ui, value, Slot::of(ParameterKind::Any, "value"));
                }
            })],
            BlockKind::Assign { name, value } => vec![row(ui, |ui| {
                word(ui, tr("put in"));
                self.name(ui, name, tr("Variable to change"));
                self.value(ui, value, Slot::of(ParameterKind::Any, "value"));
            })],
            BlockKind::If { branches, other } => self.branches(ui, branches, other.as_ref(), path),
            BlockKind::Count {
                name,
                from,
                to,
                body,
            } => {
                let first = row(ui, |ui| self.count(ui, name, [from, to]));
                self.names.push(script.part(name).to_owned());
                self.inside(ui, body, &path.inside(0, 0));
                vec![first, end(ui)]
            }
            BlockKind::Each { names, list, body } => {
                let first = row(ui, |ui| self.each(ui, names, list));
                let all = script.part(names).split(',').map(str::trim);
                let used = all.filter(|name| *name != "_").map(str::to_owned);
                self.names.extend(used);
                self.inside(ui, body, &path.inside(0, 0));
                vec![first, end(ui)]
            }
            BlockKind::Code => vec![column(ui, |ui| {
                let text = RichText::new(script.part(&block.span)).monospace();
                ui.add(Label::new(text).selectable(false).extend());
            })],
        }
    }

    /// Draws the conditions of a block, each with the blocks that it holds. Returns where the lines
    /// of the block are.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `branches` - The conditions, with what is done for the first one that is true.
    /// * `other` - What is done if none is true.
    /// * `path` - The place of the block in the script.
    fn branches(
        &mut self,
        ui: &mut Ui,
        branches: &[(Expression, Body)],
        other: Option<&Body>,
        path: &Path,
    ) -> Vec<Rect> {
        let mut lines = Vec::new();
        for (index, (condition, body)) in branches.iter().enumerate() {
            let start = match index {
                0 => tr("if"),
                _ => tr("or else if"),
            };
            lines.push(row(ui, |ui| {
                word(ui, start);
                let slot = Slot::of(ParameterKind::Any, "condition");
                ui.push_id(index, |ui| self.value(ui, condition, slot));
            }));
            self.inside(ui, body, &path.inside(index, 0));
        }
        if let Some(body) = other {
            lines.push(row(ui, |ui| word(ui, tr("or else"))));
            self.inside(ui, body, &path.inside(branches.len(), 0));
        }
        lines.push(end(ui));
        lines
    }

    /// The line of a block that counts from a number to another one.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `name` - Where the name of the variable is in the text.
    /// * `ends` - The first number, then the last one.
    fn count(&mut self, ui: &mut Ui, name: &Range<usize>, ends: [&Expression; 2]) {
        let [from, to] = ends;
        word(ui, tr("for"));
        self.name(ui, name, tr("Name of the variable"));
        word(ui, tr("from"));
        self.value(ui, from, Slot::of(ParameterKind::Number, "from"));
        word(ui, tr("to"));
        self.value(ui, to, Slot::of(ParameterKind::Number, "to"));
    }

    /// The line of a block that goes through a list.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `names` - Where the names of the variables are in the text.
    /// * `list` - The list.
    fn each(&mut self, ui: &mut Ui, names: &Range<usize>, list: &Expression) {
        word(ui, tr("for each"));
        self.name(ui, names, tr("Names of the variables"));
        word(ui, tr("in"));
        self.value(ui, list, Slot::of(ParameterKind::Any, "list"));
    }

    /// Draws the blocks that another one holds, right of its bar.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `body` - The blocks.
    /// * `first` - The place of the first one.
    fn inside(&mut self, ui: &mut Ui, body: &Body, first: &Path) {
        let margin = Margin {
            left: BAR as i8 + 3,
            ..Margin::symmetric(0, 3)
        };
        ui.push_id(first, |ui| {
            let frame = Frame::new().inner_margin(margin);
            frame.show(ui, |ui| self.body(ui, body, first));
        });
    }

    /// The line that starts an event.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `moment` - What starts the event.
    /// * `choice` - What the event is about, such as the name of a message.
    /// * `parameters` - The names of what the event gives.
    fn event(
        &mut self,
        ui: &mut Ui,
        moment: Moment,
        choice: Option<&Expression>,
        parameters: &[String],
    ) {
        let phrase = moment_phrase(moment);
        let mut parts = phrase.split("{choice}");
        word(ui, parts.next().unwrap_or_default());
        if let (Some(kind), Some(choice)) = (moment.choice(), choice) {
            self.value(ui, choice, Slot::of(kind, "choice"));
        }
        word(ui, parts.next().unwrap_or_default());
        if !parameters.is_empty() {
            word(ui, tr("it gives"));
        }
        for name in parameters {
            self.source(ui, name);
        }
    }

    /// Adds the names that the blocks of an event can use.
    ///
    /// # Arguments
    ///
    /// * `moment` - What starts the event.
    /// * `choice` - What the event is about, such as the name of a message.
    /// * `parameters` - The names of what the event gives.
    fn add_event_names(
        &mut self,
        moment: Moment,
        choice: Option<&Expression>,
        parameters: &[String],
    ) {
        self.names.extend(parameters.iter().cloned());
        let (Some(values), Moment::Receive) = (parameters.first(), moment) else {
            return;
        };
        let Some(ExpressionKind::Text(name)) = choice.map(|choice| &choice.kind) else {
            return;
        };
        if let Some(message) = self.library.message(name) {
            let fields = message.fields.iter();
            let fields = fields.map(|field| format!("{values}.{}", field.name));
            self.names.extend(fields);
        }
    }

    /// A call that does something. If it is not known, its text is shown as it is.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `call` - The call.
    /// * `span` - Where it is in the text.
    fn call(&mut self, ui: &mut Ui, call: &Call, span: &Range<usize>) {
        match self.library.called(call) {
            Some(function) => self.phrase(ui, function, call, span),
            None => {
                let text = RichText::new(self.script.part(span)).monospace();
                ui.add(Label::new(text).selectable(false).extend());
            }
        }
    }
}

/// What starts an event, for the user. The place of its choice is `{choice}`.
///
/// # Arguments
///
/// * `moment` - What starts the event.
pub fn moment_phrase(moment: Moment) -> &'static str {
    match moment {
        Moment::Start => tr("when {choice} is connected"),
        Moment::Tick => tr("each time {choice} can send"),
        Moment::Frame => tr("for each image of {choice}"),
        Moment::Receive => tr("when {choice} arrives"),
        Moment::Join => tr("when a player joins"),
        Moment::Leave => tr("when a player leaves"),
    }
}

/// A line of a block. Returns where it is.
///
/// It is as high as a value inside another one, for all of them to be on the same line.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `content` - Draws what is inside.
fn row(ui: &mut Ui, content: impl FnOnce(&mut Ui)) -> Rect {
    let frame = Frame::new().inner_margin(Margin::symmetric(10, 2));
    let line = |ui: &mut Ui| {
        ui.spacing_mut().interact_size.y = 28.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            content(ui);
        });
    };
    frame.show(ui, line).response.rect
}

/// Lines that are a single part of a block, one below the other. Returns where they
/// are.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `content` - Draws what is inside.
fn column(ui: &mut Ui, content: impl FnOnce(&mut Ui)) -> Rect {
    let frame = Frame::new().inner_margin(Margin::symmetric(10, 6));
    let lines = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        content(ui);
    };
    frame.show(ui, lines).response.rect
}

/// The bottom of a block that holds others. Returns where it is.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
fn end(ui: &mut Ui) -> Rect {
    ui.allocate_exact_size(vec2(90.0, BAR), Sense::hover()).0
}

/// Some text between the controls of a block.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `text` - The text, in the language of the user.
pub fn word(ui: &mut Ui, text: &str) {
    if !text.trim().is_empty() {
        let text = RichText::new(text.trim()).color(Theme::of(ui).text);
        ui.add(Label::new(text).selectable(false).extend());
    }
}

/// The lines of a block, joined on the left, with a part that goes in the next block.
///
/// # Arguments
///
/// * `area` - Where the block is, with what it holds.
/// * `lines` - Where its lines are.
/// * `color` - Its color.
fn shapes(area: Rect, lines: &[Rect], color: Color32) -> Vec<Shape> {
    let lines = lines
        .iter()
        .map(|line| Shape::rect_filled(*line, RADIUS, color));
    let bar = area.with_max_x(area.left() + BAR);
    let joint = pos2(area.left() + 24.0, area.bottom() + 1.0);
    let joint = Rect::from_center_size(joint, vec2(18.0, 4.0));
    let others = [(bar, RADIUS), (joint, 2.0)];
    let others = others.map(|(area, radius)| Shape::rect_filled(area, radius, color));
    lines.chain(others).collect()
}
