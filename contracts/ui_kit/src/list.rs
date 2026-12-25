use crate::property::{MARGIN, gutter, side_button};
use crate::{CHEVRON, Icon, Theme, size, tr, tr_with};
use egui::{CursorIcon, EventFilter, Id, Key, Rect, Response, Role, Sense, Stroke, Ui};
use egui::{Vec2, WidgetInfo, pos2, vec2};

/// Between the middle of the handle and the text of the line.
const HANDLE: f32 = 7.0;

/// What the user did with an item of a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemAction {
    Remove(usize),
    /// `to` is the position once the item has moved.
    Move {
        from: usize,
        to: usize,
    },
}

/// The items of a list, one above the other. Each has a handle to move it, on its left,
/// and a button to remove it.
pub struct ListItems<'a> {
    name: &'a str,
    /// Of the lines, see [`Property::indent`](crate::Property::indent).
    indent: f32,
    count: usize,
    areas: Vec<Rect>,
    dragged: Option<(usize, Response)>,
    action: Option<ItemAction>,
}

impl<'a> ListItems<'a> {
    /// Starts a list.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the list. With its position, it names each item for screen
    ///   readers.
    /// * `indent` - The one of the lines, see
    ///   [`Property::indent`](crate::Property::indent).
    /// * `count` - How many items there are.
    pub fn new(name: &'a str, indent: f32, count: usize) -> Self {
        Self {
            name,
            indent,
            count,
            areas: Vec::new(),
            dragged: None,
            action: None,
        }
    }

    /// Draws the next item, with its handle and the button that removes it.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `height` - The height of its first line.
    /// * `content` - What draws the item.
    pub fn item<R>(&mut self, ui: &mut Ui, height: f32, content: impl FnOnce(&mut Ui) -> R) -> R {
        let index = self.areas.len();
        let line = next_line(ui, height);
        let drawn = ui.push_id(index, content);
        self.areas.push(drawn.response.rect);
        self.handle(ui, line, index);
        let name = tr_with(
            "Remove {name} {index}",
            &[("name", &self.name), ("index", &index)],
        );
        let id = ui.scope_id().with(("remove", index));
        if side_button(ui, id, gutter(line), Icon::Remove, &name, tr("Remove")) {
            self.action = Some(ItemAction::Remove(index));
        }
        drawn.inner
    }

    /// Ends the list, once every item is drawn. Returns what the user did.
    ///
    /// A drag also stops with the Escape key, and nothing moves then.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    pub fn end(self, ui: &Ui) -> Option<ItemAction> {
        let Some((from, handle)) = &self.dragged else {
            return self.action;
        };
        let from = *from;
        let pointer = handle.interact_pointer_pos()?;
        let above = self.areas.iter();
        let place = above.filter(|area| area.center().y < pointer.y).count();
        let to = if place > from { place - 1 } else { place };
        if to == from {
            return None;
        }
        self.show_place(ui, place);
        let is_dropped = handle.drag_stopped() && ui.input(|input| input.pointer.any_released());
        is_dropped.then_some(ItemAction::Move { from, to })
    }

    /// Draws the handle of an item, and follows its drag.
    ///
    /// The focus follows an item that has just moved down to this place, which is not
    /// moved again in the same frame.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `line` - The first line of the item.
    /// * `index` - The position of the item.
    fn handle(&mut self, ui: &Ui, line: Rect, index: usize) {
        let theme = Theme::of(ui);
        let center = pos2(line.left() + MARGIN + self.indent - HANDLE, line.center().y);
        let area = Rect::from_center_size(center, vec2(size::INDENT, line.height()));
        let response = ui.interact(area, self.handle_id(ui, index), Sense::click_and_drag());
        let name = tr_with(
            "Move {name} {index}",
            &[("name", &self.name), ("index", &index)],
        );
        response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), &name));
        let color = if !ui.is_enabled() {
            theme.disabled
        } else if response.hovered() || response.dragged() || response.has_focus() {
            theme.text
        } else {
            theme.muted
        };
        Icon::Handle.paint(ui, center, CHEVRON, color);
        if response.has_focus() && self.action.is_none() {
            self.move_with_keys(ui, response.id, index);
        }
        let response = response.on_hover_cursor(CursorIcon::Grab);
        if response.dragged() || response.drag_stopped() {
            ui.set_cursor_icon(CursorIcon::Grabbing);
            self.dragged = Some((index, response));
        }
    }

    /// The arrows of the keyboard move the item that has the focus.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the list is.
    /// * `id` - The id of the handle.
    /// * `index` - The position of the item.
    fn move_with_keys(&mut self, ui: &Ui, id: Id, index: usize) {
        let filter = EventFilter {
            vertical_arrows: true,
            ..EventFilter::default()
        };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(id, filter));
        let is_pressed = |key| ui.input(|input| input.key_pressed(key));
        let to = match (is_pressed(Key::ArrowUp), is_pressed(Key::ArrowDown)) {
            (true, false) => index.checked_sub(1),
            (false, true) => Some(index + 1).filter(|to| *to < self.count),
            _ => None,
        };
        if let Some(to) = to {
            let moved = self.handle_id(ui, to);
            ui.memory_mut(|memory| memory.request_focus(moved));
            self.action = Some(ItemAction::Move { from: index, to });
        }
    }

    /// The id of the handle of an item.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the list is.
    /// * `index` - The position of the item.
    fn handle_id(&self, ui: &Ui, index: usize) -> Id {
        ui.scope_id().with(("handle", index))
    }

    /// Draws a line where the item would go.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `place` - How many items are above.
    fn show_place(&self, ui: &Ui, place: usize) {
        let y = match self.areas.get(place) {
            Some(area) => area.top(),
            None => self.areas.last().map_or(0.0, Rect::bottom),
        };
        let width = ui.max_rect().x_range();
        let stroke = Stroke::new(2.0, Theme::of(ui).green_text);
        ui.painter().hline(width, y, stroke);
    }
}

/// What the user did with the title of a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListAction {
    Add,
    Reset,
}

/// The buttons of a list, on the line of its title. Those that cannot be used are not
/// there.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `line` - The one of the title. It comes from [`next_line`].
/// * `name` - What the list has.
/// * `can_add` - Whether an item can be added.
/// * `is_changed` - Whether the list can be reset.
pub fn list_buttons(
    ui: &Ui,
    line: Rect,
    name: &str,
    can_add: bool,
    is_changed: bool,
) -> Option<ListAction> {
    let id = ui.scope_id();
    let last = gutter(line);
    let first = last.translate(vec2(-size::GUTTER, 0.0));
    let button = |action, area, icon, verb: &str| {
        let label = format!("{verb} {name}");
        side_button(ui, id.with(verb), area, icon, &label, &label).then_some(action)
    };
    let add = can_add.then(|| button(ListAction::Add, last, Icon::Add, tr("Add to")));
    let reset = is_changed.then(|| button(ListAction::Reset, first, Icon::Reset, tr("Reset")));
    add.flatten().or(reset.flatten())
}

/// Where the next line of a panel goes, before it is drawn.
///
/// # Arguments
///
/// * `ui` - The panel.
/// * `height` - The height of the line.
pub fn next_line(ui: &Ui, height: f32) -> Rect {
    let area = ui.available_rect_before_wrap();
    Rect::from_min_size(area.min, Vec2::new(area.width(), height))
}
