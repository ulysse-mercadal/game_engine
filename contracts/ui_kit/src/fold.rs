//! What can be folded in a panel: the blocks that it is made of, and the groups inside of them.

use crate::check::check_box;
use crate::paint::{ink, line_text, outline, pill, strong, text_width};
use crate::property::MARGIN;
use crate::{CHEVRON, Icon, SMALL, Theme, fonts, icon_button, size, tr, tr_with};
use egui::collapsing_header::CollapsingState;
use egui::{
    Align, Align2, Color32, FontId, Id, Layout, Rect, Response, Role, Sense, Ui, UiBuilder,
    WidgetInfo, pos2, vec2,
};

/// Between a title and what is written after it.
const NOTE_GAP: f32 = 10.0;

/// A group of properties with a title to open and close it.
///
/// Those that are rarely needed start closed, with a summary of their values.
pub struct Fold<'a> {
    id: Id,
    label: &'a str,
    indent: f32,
    summary: &'a str,
    is_closed: bool,
    buttons: u8,
}

impl<'a> Fold<'a> {
    /// A group that starts open.
    ///
    /// # Arguments
    ///
    /// * `id` - Where it is remembered whether it is open.
    /// * `label` - Its title, in the language of the user.
    pub fn new(id: Id, label: &'a str) -> Self {
        Self {
            id,
            label,
            indent: 0.0,
            summary: "",
            is_closed: false,
            buttons: 1,
        }
    }

    /// Moves the title away from the labels that are not in a group.
    ///
    /// # Arguments
    ///
    /// * `indent` - The distance.
    pub fn indent(mut self, indent: f32) -> Self {
        self.indent = indent;
        self
    }

    /// Closes it until the user opens it.
    ///
    /// # Arguments
    ///
    /// * `summary` - What the values are, shown while it is closed.
    pub fn closed(mut self, summary: &'a str) -> Self {
        self.summary = summary;
        self.is_closed = true;
        self
    }

    /// Keeps room for small buttons after the summary. There is always room for one, below the
    /// arrows that reset the fields.
    ///
    /// # Arguments
    ///
    /// * `count` - How many buttons there are.
    pub fn buttons(mut self, count: u8) -> Self {
        self.buttons = count;
        self
    }

    /// Draws the title, and what is inside if it is open.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    /// * `content` - Draws what is inside.
    pub fn show<R>(self, ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> Option<R> {
        let theme = Theme::of(ui);
        let mut state = CollapsingState::load_with_default_open(ui.ctx(), self.id, !self.is_closed);
        let space = vec2(ui.available_width(), size::ROW);
        let (_, area) = ui.allocate_space(space);
        let response = fold_click(ui, area, self.id);
        name_fold(&response, self.label, state.is_open());
        if response.clicked() {
            state.toggle(ui);
        }
        if response.hovered() {
            pill(ui, area, theme.button);
        }
        if response.has_focus() {
            outline(ui, area, theme.focus());
        }
        let is_open = state.is_open();
        let left = area.left() + MARGIN + self.indent;
        chevron(ui, left + 6.0, area, is_open);
        let color = match ui.is_enabled() && !is_open {
            true => theme.secondary,
            false => ink(ui),
        };
        let line = area
            .with_min_x(left + 17.0)
            .with_max_x(area.right() - size::GUTTER * f32::from(self.buttons));
        let title = strong(ui, line, self.label, color).area;
        if !is_open && !self.summary.is_empty() {
            let room = line.with_min_x(title.right() + NOTE_GAP);
            note(ui, room, response, self.summary, theme.muted);
        }
        state.store(ui.ctx());
        is_open.then(|| ui.push_id(self.id, content).inner)
    }
}

/// Opens a group that is already on the screen, for the user to see what just changed inside.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `id` - The one of the group.
pub fn unfold(ui: &Ui, id: Id) {
    let mut state = CollapsingState::load_with_default_open(ui.ctx(), id, true);
    state.set_open(true);
    state.store(ui.ctx());
}

/// Opens a group or a block that starts open, or closes it, for a key.
///
/// # Arguments
///
/// * `ui` - Any part of the window.
/// * `id` - The one of the group.
pub fn swap_fold(ui: &Ui, id: Id) {
    let mut state = CollapsingState::load_with_default_open(ui.ctx(), id, true);
    state.toggle(ui);
    state.store(ui.ctx());
}

/// A group of properties that can be folded, and that starts open.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `id` - Where it is remembered whether it is open.
/// * `label` - Its title, in the language of the user.
/// * `indent` - Distance from the labels that are not in a group.
/// * `content` - Draws what is inside.
pub fn section<R>(
    ui: &mut Ui,
    id: Id,
    label: &str,
    indent: f32,
    content: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    Fold::new(id, label).indent(indent).show(ui, content)
}

/// One of the main parts of a panel, with the same title as a component.
pub struct Block<'a> {
    id: Id,
    icon: Icon,
    title: &'a str,
    note: &'a str,
    color: Option<Color32>,
    is_closed: bool,
}

impl<'a> Block<'a> {
    /// A block that starts open.
    ///
    /// # Arguments
    ///
    /// * `id` - Where it is remembered whether it is open.
    /// * `icon` - Before the title.
    /// * `title` - In the language of the user.
    pub fn new(id: Id, icon: Icon, title: &'a str) -> Self {
        Self {
            id,
            icon,
            title,
            note: "",
            color: None,
            is_closed: false,
        }
    }

    /// Closes it until the user opens it.
    ///
    /// # Arguments
    ///
    /// * `summary` - What the values are, shown while it is closed.
    pub fn closed(mut self, summary: &'a str) -> Self {
        self.note = summary;
        self.is_closed = true;
        self
    }

    /// Writes how something is doing at the end of the title, even while the block is open.
    ///
    /// # Arguments
    ///
    /// * `text` - In the language of the user.
    /// * `color` - One of the colors of the theme.
    pub fn status(mut self, text: &'a str, color: Color32) -> Self {
        self.note = text;
        self.color = Some(color);
        self
    }

    /// Draws the title, and what is inside if it is open.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    /// * `content` - Draws what is inside.
    pub fn show<R>(self, ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> Option<R> {
        let bar = TitleBar::new(ui, self.id, self.title, !self.is_closed);
        let theme = Theme::of(ui);
        let color = ink(ui);
        self.icon.paint(ui, bar.icon(), SMALL, color);
        let line = bar.line(bar.area.right() - NOTE_GAP);
        let title = line_text(
            ui,
            line,
            self.title,
            fonts::bold(12.0),
            color,
            Align2::LEFT_CENTER,
        );
        let is_shown = self.color.is_some() || !bar.is_open;
        if is_shown && !self.note.is_empty() {
            let room = line.with_min_x(title.area.right() + NOTE_GAP);
            let color = self.color.unwrap_or(theme.muted);
            note(ui, room, bar.response, self.note, color);
        }
        bar.is_open.then(|| {
            ui.add_space(2.0);
            ui.push_id(self.id, content).inner
        })
    }
}

/// What the user did with the title of a component.
pub struct Header {
    pub is_open: bool,
    /// The whole line.
    pub line: Response,
    /// The box that turns the component on and off was clicked.
    pub is_toggled: bool,
    /// The button of its menu.
    pub options: Response,
}

/// Title of a component that starts open, see [`Heading`].
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `id` - Where it is remembered whether it is open.
/// * `icon` - Before the title.
/// * `title` - In the language of the user.
/// * `enabled` - Whether the component is on. `None` for those that always are.
pub fn header(ui: &mut Ui, id: Id, icon: Icon, title: &str, enabled: Option<bool>) -> Header {
    Heading::new(id, icon, title).enabled(enabled).show(ui)
}

/// What a title says while what is below is closed: a text, and its color.
type Summary<'a> = Box<dyn FnOnce(&Ui) -> (String, Color32) + 'a>;

/// Title of a component, with its menu and the box that turns it on and off.
pub struct Heading<'a> {
    id: Id,
    icon: Icon,
    title: &'a str,
    enabled: Option<bool>,
    summary: Option<Summary<'a>>,
    starts_open: bool,
}

impl<'a> Heading<'a> {
    /// The title of a component that is always on, and that starts open.
    ///
    /// # Arguments
    ///
    /// * `id` - Where it is remembered whether it is open.
    /// * `icon` - Before the title.
    /// * `title` - In the language of the user.
    pub fn new(id: Id, icon: Icon, title: &'a str) -> Self {
        Self {
            id,
            icon,
            title,
            enabled: None,
            summary: None,
            starts_open: true,
        }
    }

    /// Adds the box that turns the component on and off.
    ///
    /// # Arguments
    ///
    /// * `is_on` - Whether it is on. `None` for a component that always is.
    pub fn enabled(mut self, is_on: Option<bool>) -> Self {
        self.enabled = is_on;
        self
    }

    /// Writes something after the title while the component is on and closed, such as its main
    /// values or what is wrong with it.
    ///
    /// # Arguments
    ///
    /// * `text` - Gives the text in the language of the user, and its color. It is only called when
    ///   the text shows.
    pub fn summary(mut self, text: impl FnOnce(&Ui) -> (String, Color32) + 'a) -> Self {
        self.summary = Some(Box::new(text));
        self
    }

    /// Chooses whether the component is open the first time that it shows. It then stays as it is
    /// until the user opens or closes it.
    ///
    /// # Arguments
    ///
    /// * `is_open` - Whether it is.
    pub fn starts_open(mut self, is_open: bool) -> Self {
        self.starts_open = is_open;
        self
    }

    /// Draws it, and tells what the user did.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    pub fn show(self, ui: &mut Ui) -> Header {
        let title = self.title;
        let bar = TitleBar::new(ui, self.id, title, self.starts_open);
        let theme = Theme::of(ui);
        let is_on = self.enabled != Some(false);
        let ink = if is_on { theme.text } else { theme.disabled };
        self.icon.paint(ui, bar.icon(), SMALL, ink);
        let layout = Layout::right_to_left(Align::Center);
        let right = bar.area.with_max_x(bar.area.right() - 4.0);
        let mut buttons = ui.new_child(UiBuilder::new().max_rect(right).layout(layout));
        let options = icon_button(
            &mut buttons,
            Icon::Options,
            &tr_with("Options of {title}", &[("title", &title)]),
        );
        let mut is_toggled = false;
        if let Some(is_on) = self.enabled {
            let action = if is_on { tr("Disable") } else { tr("Enable") };
            is_toggled = check_box(&mut buttons, &format!("{action} {title}"), is_on);
        }
        let mut left = bar.line(buttons.min_rect().left() - 6.0);
        if !is_on {
            let font = FontId::proportional(11.0);
            let align = Align2::RIGHT_CENTER;
            let note = line_text(ui, left, tr("Disabled"), font, theme.muted, align);
            left.max.x = note.area.left() - 6.0;
        }
        let font = fonts::bold(12.0);
        let shown = line_text(ui, left, title, font, ink, Align2::LEFT_CENTER);
        let is_open = bar.is_open;
        let line = bar.response.clone();
        if shown.is_cut {
            bar.response.on_hover_text(title);
        } else if let Some(summary) = self.summary.filter(|_| is_on && !is_open) {
            let (text, color) = summary(ui);
            let room = left.with_min_x(shown.area.right() + NOTE_GAP);
            if !text.is_empty() {
                note(ui, room, bar.response, &text, color);
            }
        }
        Header {
            is_open,
            line,
            is_toggled,
            options,
        }
    }
}

/// The background of the title of a block, which opens and closes it.
struct TitleBar {
    area: Rect,
    response: Response,
    is_open: bool,
}

impl TitleBar {
    /// Draws it, and reacts to a click.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    /// * `id` - Where it is remembered whether the block is open.
    /// * `title` - What it is called, for a screen reader.
    /// * `starts_open` - Whether the block is open until the user closes it.
    fn new(ui: &mut Ui, id: Id, title: &str, starts_open: bool) -> Self {
        let theme = Theme::of(ui);
        let mut state = CollapsingState::load_with_default_open(ui.ctx(), id, starts_open);
        let space = vec2(ui.available_width(), size::HEADER);
        let (_, area) = ui.allocate_space(space);
        let response = fold_click(ui, area, id);
        name_fold(&response, title, state.is_open());
        if response.clicked() {
            state.toggle(ui);
        }
        pill(ui, area, theme.header);
        if response.has_focus() {
            outline(ui, area, theme.focus());
        }
        let is_open = state.is_open();
        chevron(ui, area.left() + 16.0, area, is_open);
        state.store(ui.ctx());
        Self {
            area,
            response,
            is_open,
        }
    }

    /// The middle of the icon.
    fn icon(&self) -> egui::Pos2 {
        self.area.left_center() + vec2(35.0, 0.0)
    }

    /// The place of the title.
    ///
    /// # Arguments
    ///
    /// * `right` - Where it ends.
    fn line(&self, right: f32) -> Rect {
        self.area
            .with_min_x(self.area.left() + 48.0)
            .with_max_x(right)
    }
}

/// What the mouse does to a title. It reacts even where nothing can be changed, because the user can
/// still read what is inside.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `area` - The place of the title.
/// * `id` - Where it is remembered whether it is open.
fn fold_click(ui: &Ui, area: Rect, id: Id) -> Response {
    if ui.is_enabled() {
        return ui.interact(area, id, Sense::click());
    }
    let place = UiBuilder::new().layer_id(ui.layer_id()).max_rect(area);
    let mut enabled = Ui::new(ui.ctx().clone(), id.with("enabled"), place);
    enabled.set_clip_rect(ui.clip_rect());
    enabled.interact(area, id, Sense::click())
}

/// Writes a text at the end of a title. The mouse shows all of it when there is not enough room,
/// and screen readers read it as the value of the title.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `room` - Between the title and the end of the line.
/// * `title` - What the mouse is over.
/// * `text` - In the language of the user.
/// * `color` - The one of the text.
fn note(ui: &Ui, room: Rect, title: Response, text: &str, color: Color32) {
    ui.ctx()
        .accesskit_node_builder(title.id, |node| node.set_value(text));
    let font = FontId::proportional(11.5);
    let is_whole = text_width(ui, text, font.clone()) <= room.width();
    let align = match is_whole {
        true => Align2::RIGHT_CENTER,
        false => Align2::LEFT_CENTER,
    };
    if room.width() > 0.0 {
        line_text(ui, room, text, font, color, align);
    }
    if !is_whole {
        title.on_hover_text(text);
    }
}

/// Tells screen readers and tests what a title is, and whether it is open.
///
/// # Arguments
///
/// * `response` - The title.
/// * `label` - Its text.
/// * `is_open` - Whether what is below shows.
fn name_fold(response: &Response, label: &str, is_open: bool) {
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, is_open, label));
}

/// The arrow of a title.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `x` - The middle of the arrow.
/// * `area` - The title.
/// * `is_open` - Whether what is below shows.
fn chevron(ui: &Ui, x: f32, area: Rect, is_open: bool) {
    let icon = match is_open {
        true => Icon::ChevronDown,
        false => Icon::ChevronRight,
    };
    let theme = Theme::of(ui);
    let color = if ui.is_enabled() {
        theme.secondary
    } else {
        theme.disabled
    };
    icon.paint(ui, pos2(x, area.center().y), CHEVRON, color);
}
