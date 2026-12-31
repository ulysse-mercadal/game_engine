//! How the panels share the window. A tree of splits, where each leaf is a stack of
//! tabs.

mod drag;
pub mod tabs;

use editor_api::egui::{CursorIcon, Id, Pos2, Rect, Sense, Ui, UiBuilder, Vec2, vec2};
use editor_api::ui_kit::{Theme, size};
use editor_api::{Place, PlacedPanel, Size};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub use tabs::Tab;

/// Where the panels of a workspace are in the window, by id.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Layout {
    root: Option<Node>,
    /// Panels that the user closed.
    closed: BTreeSet<String>,
    /// Whether the column on the left leaves its place to the center: it only has icons, or is hidden if it cannot.
    #[serde(default)]
    pub is_left_small: bool,
    /// Whether the column on the right is hidden.
    #[serde(default)]
    pub is_right_hidden: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
enum Node {
    Stack(Stack),
    Split(Box<Split>),
}

/// Panels at the same place. There is at least one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Stack {
    /// May hold panels of plugins that are not there for now.
    panels: Vec<String>,
    active: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Split {
    is_vertical: bool,
    parts: [Node; 2],
    /// Whether the first part is the one that keeps its size when the window changes. The
    /// other one takes the rest.
    is_first_fixed: bool,
    /// Of the fixed part.
    size: Size,
}

/// Where a panel goes, relative to a stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Tabs,
    Left,
    Right,
    Top,
    Bottom,
}

/// Enough for a tab bar and a few rows.
const MIN_HEIGHT: f32 = 120.0;

/// Everything that is needed to draw the panels.
pub struct Contents<'a> {
    /// `None` for a panel that no plugin has.
    pub tab: &'a dyn Fn(&str) -> Option<Tab>,
    pub draw: &'a mut dyn FnMut(&str, &mut Ui),
    /// The panel that the columns are around. `None` if the workspace has none.
    pub center: Option<&'a str>,
}

/// What the user did with the tabs. It is applied once everything is drawn.
#[derive(Default)]
struct Changes {
    closed: Option<String>,
    /// Under the pointer: a panel of the stack, and where to go from there.
    target: Option<(String, Target)>,
    /// The panel that was being dragged.
    dropped: Option<String>,
}

impl Layout {
    /// Adds the panels that have no place yet.
    ///
    /// The center comes first: others go around it.
    ///
    /// # Arguments
    ///
    /// * `panels` - Every panel of the workspace.
    pub fn add_missing(&mut self, panels: &[PlacedPanel]) {
        let sides = [Place::Center, Place::Bottom, Place::Left, Place::Right];
        let on_side = |side| panels.iter().filter(move |panel| panel.place == side);
        let others = panels.iter().filter(|panel| !sides.contains(&panel.place));
        for panel in sides.into_iter().flat_map(on_side).chain(others) {
            if !self.is_open(panel.id) && !self.closed.contains(panel.id) {
                self.add_in_place(*panel, panels);
            }
        }
    }

    /// Whether a panel has a place, even behind others.
    ///
    /// # Arguments
    ///
    /// * `panel` - The id of the panel.
    pub fn is_open(&self, panel: &str) -> bool {
        let root = self.root.as_ref();
        root.is_some_and(|root| root.find(panel).is_some())
    }

    /// Lets a panel that the user closed come back.
    ///
    /// # Arguments
    ///
    /// * `panel` - The id of the panel.
    pub fn open(&mut self, panel: &str) {
        self.closed.remove(panel);
    }

    /// Removes a panel until the user opens it again.
    ///
    /// # Arguments
    ///
    /// * `panel` - The id of the panel.
    pub fn close(&mut self, panel: &str) {
        self.take(panel);
        self.closed.insert(panel.to_owned());
    }

    /// Shows a panel that may be behind others, or closed.
    ///
    /// # Arguments
    ///
    /// * `panel` - The panel.
    /// * `others` - Where each panel goes.
    pub fn show(&mut self, panel: PlacedPanel, others: &[PlacedPanel]) {
        self.closed.remove(panel.id);
        if !self.is_open(panel.id) {
            self.add_in_place(panel, others);
        }
        let stack = self.root.as_mut().and_then(|root| root.find_mut(panel.id));
        if let Some(stack) = stack {
            stack.activate(panel.id);
        }
    }

    /// Draws the tabs, and each visible panel.
    ///
    /// # Arguments
    ///
    /// * `ui` - The window.
    /// * `area` - Where to draw it, in the window.
    /// * `contents` - What draws the panels and tells their titles.
    pub fn ui(&mut self, ui: &mut Ui, area: Rect, contents: &mut Contents) {
        let mut changes = Changes::default();
        if let Some(root) = &mut self.root {
            let id = ui.scope_id().with("dock");
            let small = [self.is_left_small, self.is_right_hidden];
            root.ui(ui, area, id, contents, small, &mut changes);
        }
        if let Some(panel) = changes.closed {
            self.close(&panel);
        }
        if let Some(panel) = changes.dropped {
            drag::end(ui);
            if let Some((neighbor, target)) = changes.target {
                self.move_to(&panel, &neighbor, target);
            }
        }
    }

    /// Puts a panel with those of the same place.
    ///
    /// # Arguments
    ///
    /// * `panel` - The panel.
    /// * `others` - Where each panel goes.
    fn add_in_place(&mut self, panel: PlacedPanel, others: &[PlacedPanel]) {
        let mut neighbors = others.iter().filter(|other| other.place == panel.place);
        let neighbor = neighbors.find(|other| self.is_open(other.id));
        match (neighbor, panel.place) {
            (None, Place::Center) => self.add_center(panel, others),
            (None, Place::Beside(anchor) | Place::Below(anchor)) if self.is_open(anchor) => {
                self.split_stack(anchor, panel);
            }
            _ => self.add(panel, neighbor.map(|neighbor| neighbor.id)),
        }
    }

    /// Gives a panel a part of the room of another one.
    ///
    /// # Arguments
    ///
    /// * `anchor` - The id of the other one.
    /// * `panel` - The panel.
    fn split_stack(&mut self, anchor: &str, panel: PlacedPanel) {
        let root = self.root.as_mut();
        let Some(node) = root.and_then(|root| root.find_node(anchor)) else {
            return;
        };
        let (target, size) = side(panel.place, panel.size);
        node.split_with(Node::Stack(Stack::new(panel.id)), target, size);
    }

    /// Gives a panel the room that nothing else needs. What took it goes back to the
    /// side where its panels belong.
    ///
    /// # Arguments
    ///
    /// * `panel` - The panel.
    /// * `others` - Where each panel goes.
    fn add_center(&mut self, panel: PlacedPanel, others: &[PlacedPanel]) {
        let Some(root) = &mut self.root else {
            return self.add(panel, None);
        };
        let rest = root.flexible_mut();
        let first = match rest {
            Node::Stack(stack) => stack.panels.first(),
            Node::Split(_) => None,
        };
        let old = first.and_then(|id| others.iter().find(|it| it.id == id));
        let place = old.map_or(Place::Bottom, |old| old.place);
        let (target, size) = side(place, old.and_then(|old| old.size));
        let center = Node::Stack(Stack::new(panel.id));
        let old = std::mem::replace(rest, center);
        rest.split_with(old, target, size);
    }

    /// Fixes what a damaged file could hold.
    pub fn repaired(mut self) -> Self {
        let mut known = BTreeSet::new();
        self.root = self.root.and_then(|root| root.repaired(&mut known));
        self
    }

    /// Puts a panel with a neighbor, or on a side of the window.
    ///
    /// # Arguments
    ///
    /// * `panel` - The panel.
    /// * `neighbor` - The id of a panel that is open. `None` to put it on a side of the
    ///   window.
    fn add(&mut self, panel: PlacedPanel, neighbor: Option<&str>) {
        let stack = neighbor.and_then(|neighbor| self.root.as_mut()?.find_mut(neighbor));
        if let Some(stack) = stack {
            stack.panels.push(panel.id.to_owned());
            return;
        }
        let new = Node::Stack(Stack::new(panel.id));
        match &mut self.root {
            None => self.root = Some(new),
            Some(root) => {
                let (target, size) = side(panel.place, panel.size);
                root.split_with(new, target, size);
            }
        }
    }

    /// Moves a panel next to another one.
    ///
    /// The neighbor may be the panel itself, that leaves its own stack.
    ///
    /// # Arguments
    ///
    /// * `panel` - The id of the panel.
    /// * `neighbor` - The id of a panel of the stack where it goes.
    /// * `target` - Where it goes around this stack, or in it.
    fn move_to(&mut self, panel: &str, neighbor: &str, target: Target) {
        let stack = self.root.as_ref().and_then(|root| root.find(neighbor));
        let others = stack.map_or(&[][..], |stack| &stack.panels);
        let Some(anchor) = others.iter().find(|other| *other != panel).cloned() else {
            return;
        };
        self.take(panel);
        let Some(root) = &mut self.root else {
            return;
        };
        if target == Target::Tabs {
            if let Some(stack) = root.find_mut(&anchor) {
                stack.panels.push(panel.to_owned());
                stack.active = stack.panels.len() - 1;
            }
        } else if let Some(node) = root.find_node(&anchor) {
            let size = match target.is_vertical() {
                true => size::PANEL_MIN,
                false => 300.0,
            };
            node.split_with(Node::Stack(Stack::new(panel)), target, Size::Points(size));
        }
    }

    /// Removes a panel, and the place that it leaves empty.
    ///
    /// # Arguments
    ///
    /// * `panel` - The id of the panel.
    fn take(&mut self, panel: &str) {
        self.root = self.root.take().and_then(|root| root.without(panel));
    }
}

/// Where the panels of a place go around the others, and the size that they get.
///
/// # Arguments
///
/// * `place` - The place.
/// * `size` - The size that the panel asks for. `None` for the usual one of the place.
fn side(place: Place, size: Option<Size>) -> (Target, Size) {
    let (target, usual) = match place {
        Place::Left => (Target::Left, Size::Points(250.0)),
        Place::Right | Place::Center => (Target::Right, Size::Points(300.0)),
        Place::Bottom => (Target::Bottom, Size::Points(212.0)),
        Place::Beside(_) => (Target::Right, Size::Share(0.5)),
        Place::Below(_) => (Target::Bottom, Size::Share(0.5)),
    };
    (target, size.unwrap_or(usual))
}

impl Target {
    fn is_vertical(self) -> bool {
        matches!(self, Self::Top | Self::Bottom)
    }

    fn is_first(self) -> bool {
        matches!(self, Self::Top | Self::Left)
    }
}

impl Stack {
    /// A stack with a single panel.
    ///
    /// # Arguments
    ///
    /// * `panel` - The id of the panel.
    fn new(panel: &str) -> Self {
        Self {
            panels: vec![panel.to_owned()],
            active: 0,
        }
    }

    /// Shows a panel in front of the others.
    ///
    /// # Arguments
    ///
    /// * `panel` - The id of the panel.
    fn activate(&mut self, panel: &str) {
        let position = self.panels.iter().position(|it| it == panel);
        self.active = position.unwrap_or(self.active);
    }
}

impl Node {
    /// Puts something on a side of this, with a size that it keeps.
    ///
    /// # Arguments
    ///
    /// * `new` - What to add.
    /// * `target` - The side.
    /// * `size` - The size that it keeps.
    fn split_with(&mut self, new: Self, target: Target, size: Size) {
        let old = std::mem::replace(self, Self::Stack(Stack::new("")));
        let is_first = target.is_first();
        let parts = if is_first { [new, old] } else { [old, new] };
        *self = Self::Split(Box::new(Split {
            is_vertical: target.is_vertical(),
            parts,
            is_first_fixed: is_first,
            size,
        }));
    }

    /// The stack that has a panel.
    ///
    /// # Arguments
    ///
    /// * `panel` - The id of the panel.
    fn find(&self, panel: &str) -> Option<&Stack> {
        match self {
            Self::Stack(stack) => stack.panels.iter().any(|it| it == panel).then_some(stack),
            Self::Split(split) => split.parts.iter().find_map(|part| part.find(panel)),
        }
    }

    /// The leaf that holds a panel.
    ///
    /// # Arguments
    ///
    /// * `panel` - The id of the panel.
    fn find_node(&mut self, panel: &str) -> Option<&mut Self> {
        if matches!(self, Self::Stack(_)) {
            return self.find(panel).is_some().then_some(self);
        }
        match self {
            Self::Stack(_) => None,
            Self::Split(split) => {
                let mut parts = split.parts.iter_mut();
                parts.find_map(|part| part.find_node(panel))
            }
        }
    }

    /// The stack that has a panel, to change it.
    ///
    /// # Arguments
    ///
    /// * `panel` - The id of the panel.
    fn find_mut(&mut self, panel: &str) -> Option<&mut Stack> {
        match self.find_node(panel)? {
            Self::Stack(stack) => Some(stack),
            Self::Split(_) => None,
        }
    }

    /// The panel to show in a narrow column. `None` if there are several, or if it needs more place.
    ///
    /// # Arguments
    ///
    /// * `contents` - What tells whether a panel can be narrow.
    fn narrow_panel(&self, contents: &Contents) -> Option<String> {
        let Self::Stack(stack) = self else {
            return None;
        };
        let panel = stack.panels.get(stack.active)?;
        let tab = (contents.tab)(panel)?;
        tab.can_be_narrow.then(|| panel.clone())
    }

    /// The leaf that takes what the window gains.
    fn flexible_mut(&mut self) -> &mut Self {
        match self {
            Self::Stack(_) => self,
            Self::Split(split) => {
                let [first, second] = &mut split.parts;
                let part = if split.is_first_fixed { second } else { first };
                part.flexible_mut()
            }
        }
    }

    /// Keeps each panel once, and no empty place.
    ///
    /// # Arguments
    ///
    /// * `known` - The panels that were already found.
    fn repaired(self, known: &mut BTreeSet<String>) -> Option<Self> {
        match self {
            Self::Stack(mut stack) => {
                stack.panels.retain(|panel| known.insert(panel.clone()));
                stack.active = stack.active.min(stack.panels.len().saturating_sub(1));
                (!stack.panels.is_empty()).then_some(Self::Stack(stack))
            }
            Self::Split(mut split) => {
                let (Size::Points(size) | Size::Share(size)) = split.size;
                if !size.is_finite() {
                    split.size = Size::Points(300.0);
                }
                let parts = split.parts.map(|part| part.repaired(known));
                match parts {
                    [Some(first), Some(second)] => {
                        split.parts = [first, second];
                        Some(Self::Split(split))
                    }
                    [first, second] => first.or(second),
                }
            }
        }
    }

    /// The same without a panel. `None` if nothing is left.
    ///
    /// # Arguments
    ///
    /// * `panel` - The id of the panel.
    fn without(self, panel: &str) -> Option<Self> {
        match self {
            Self::Stack(mut stack) => {
                let position = stack.panels.iter().position(|it| it == panel);
                if let Some(position) = position {
                    stack.panels.remove(position);
                    if position < stack.active || stack.active == stack.panels.len() {
                        stack.active = stack.active.saturating_sub(1);
                    }
                }
                (!stack.panels.is_empty()).then_some(Self::Stack(stack))
            }
            Self::Split(mut split) => {
                let [first, second] = split.parts.map(|part| part.without(panel));
                match (first, second) {
                    (Some(first), Some(second)) => {
                        split.parts = [first, second];
                        Some(Self::Split(split))
                    }
                    (first, second) => first.or(second),
                }
            }
        }
    }

    /// The smallest size where everything can be used.
    fn min_size(&self) -> Vec2 {
        match self {
            Self::Stack(_) => vec2(size::PANEL_MIN, MIN_HEIGHT),
            Self::Split(split) => {
                let [a, b] = split.parts.each_ref().map(Self::min_size);
                match split.is_vertical {
                    true => vec2(a.x.max(b.x), a.y + b.y + size::GAP),
                    false => vec2(a.x + b.x + size::GAP, a.y.max(b.y)),
                }
            }
        }
    }

    /// Draws a stack, or the two parts of a split.
    ///
    /// # Arguments
    ///
    /// * `ui` - The window.
    /// * `area` - Where to draw it, in the window.
    /// * `id` - What tells it from the other parts.
    /// * `contents` - What draws the panels and tells their titles.
    /// * `small` - Whether the columns on the left and on the right leave their place to the center.
    /// * `changes` - What the user does with the panels.
    fn ui(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        id: Id,
        contents: &mut Contents,
        small: [bool; 2],
        changes: &mut Changes,
    ) {
        match self {
            Self::Stack(stack) => tabs::ui(ui, area, id, stack, contents, changes),
            Self::Split(split) if let Some(side) = split.small_side(contents.center, small) => {
                let [first, second] = &mut split.parts;
                let (column, rest) = match side {
                    0 => (first, second),
                    _ => (second, first),
                };
                let mut area = area;
                if let Some(panel) = column.narrow_panel(contents).filter(|_| side == 0) {
                    let place = area.with_max_x(area.left() + size::NARROW_PANEL);
                    tabs::narrow(ui, place, &panel, contents);
                    area.min.x = place.right() + size::GAP;
                }
                rest.ui(ui, area, id.with(1 - side), contents, small, changes);
            }
            Self::Split(split) => {
                split.resize(ui, area, id);
                let areas = split.areas(area);
                for (index, part) in split.parts.iter_mut().enumerate() {
                    part.ui(ui, areas[index], id.with(index), contents, small, changes);
                }
            }
        }
    }
}

impl Split {
    /// Which part is a column that leaves its place to the center, if one is.
    ///
    /// # Arguments
    ///
    /// * `center` - The panel in the center.
    /// * `small` - Whether the columns on the left and on the right do it.
    fn small_side(&self, center: Option<&str>, small: [bool; 2]) -> Option<usize> {
        let center = center.filter(|_| !self.is_vertical)?;
        let has_center = self
            .parts
            .each_ref()
            .map(|part| part.find(center).is_some());
        match has_center {
            [false, true] if small[0] => Some(0),
            [true, false] if small[1] => Some(1),
            _ => None,
        }
    }

    /// Where the two parts are.
    ///
    /// # Arguments
    ///
    /// * `area` - Where to draw it, in the window.
    fn areas(&self, area: Rect) -> [Rect; 2] {
        let total = self.along(area.size()) - size::GAP;
        let fixed = self.fixed_size(total);
        let first = if self.is_first_fixed {
            fixed
        } else {
            total - fixed
        };
        match self.is_vertical {
            true => [
                area.with_max_y(area.top() + first),
                area.with_min_y(area.top() + first + size::GAP),
            ],
            false => [
                area.with_max_x(area.left() + first),
                area.with_min_x(area.left() + first + size::GAP),
            ],
        }
    }

    /// The size of the part that keeps it, in points. It leaves room for the other part
    /// when the window is small.
    ///
    /// When there is no room for both, they are too small in the same way.
    ///
    /// # Arguments
    ///
    /// * `total` - The size of both parts.
    fn fixed_size(&self, total: f32) -> f32 {
        let parts = self.parts.each_ref();
        let [first, second] = parts.map(|part| self.along(part.min_size()));
        let (fixed, other) = match self.is_first_fixed {
            true => (first, second),
            false => (second, first),
        };
        if fixed + other > total {
            return total * fixed / (fixed + other);
        }
        let size = match self.size {
            Size::Points(size) => size,
            Size::Share(share) => share * total,
        };
        size.max(fixed).min(total - other)
    }

    /// The size in the direction where the parts follow each other.
    ///
    /// # Arguments
    ///
    /// * `size` - The size in both directions.
    fn along(&self, size: Vec2) -> f32 {
        if self.is_vertical { size.y } else { size.x }
    }

    /// Lets the user drag what separates the two parts.
    ///
    /// It follows the pointer rather than its moves, which go on past the limits.
    ///
    /// # Arguments
    ///
    /// * `ui` - The window.
    /// * `area` - Where to draw it, in the window.
    /// * `id` - What tells it from the other parts.
    fn resize(&mut self, ui: &mut Ui, area: Rect, id: Id) {
        let [first, second] = self.areas(area);
        let (gap, cursor) = match self.is_vertical {
            true => (
                Rect::from_min_max(first.left_bottom(), second.right_top()),
                CursorIcon::ResizeVertical,
            ),
            false => (
                Rect::from_min_max(first.right_top(), second.left_bottom()),
                CursorIcon::ResizeHorizontal,
            ),
        };
        let handle = ui.interact(gap, id.with("resize"), Sense::drag());
        let handle = handle.on_hover_cursor(cursor);
        if handle.hovered() || handle.dragged() {
            let color = Theme::of(ui).line;
            let line = match self.is_vertical {
                true => Rect::from_center_size(gap.center(), vec2(48.0, 2.0)),
                false => Rect::from_center_size(gap.center(), vec2(2.0, 48.0)),
            };
            ui.painter().rect_filled(line, 1.0, color);
        }
        if let Some(pointer) = handle.interact_pointer_pos().filter(|_| handle.dragged()) {
            let half = size::GAP / 2.0;
            let edge = match (self.is_vertical, self.is_first_fixed) {
                (true, true) => pointer.y - area.top(),
                (true, false) => area.bottom() - pointer.y,
                (false, true) => pointer.x - area.left(),
                (false, false) => area.right() - pointer.x,
            };
            let total = self.along(area.size()) - size::GAP;
            let is_share = matches!(self.size, Size::Share(_));
            self.size = Size::Points(edge - half);
            let size = self.fixed_size(total);
            self.size = match is_share {
                true => Size::Share(size / total),
                false => Size::Points(size),
            };
        }
    }
}

/// Part of the window for something that is drawn inside of it.
///
/// # Arguments
///
/// * `ui` - What it is a part of.
/// * `id` - What tells it from the other parts.
/// * `area` - The part of the window.
fn inside(ui: &mut Ui, id: Id, area: Rect) -> Ui {
    let mut inside = ui.new_child(UiBuilder::new().scope_id(id).max_rect(area));
    inside.set_clip_rect(area.intersect(ui.clip_rect()));
    inside
}

/// The square around a point.
///
/// # Arguments
///
/// * `center` - The point.
/// * `side` - The size of each side.
fn square(center: Pos2, side: f32) -> Rect {
    Rect::from_center_size(center, Vec2::splat(side))
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_api::egui::pos2;

    /// A panel that has no size of its own.
    ///
    /// # Arguments
    ///
    /// * `id` - Its id.
    /// * `place` - Its place.
    fn placed(id: &'static str, place: Place) -> PlacedPanel {
        let size = None;
        PlacedPanel { id, place, size }
    }

    /// A stack of `a` and `b`, with `c` on its right.
    fn layout() -> Layout {
        let mut layout = Layout::default();
        layout.add(placed("a", Place::Center), None);
        layout.add(placed("b", Place::Center), Some("a"));
        layout.add(placed("c", Place::Right), None);
        layout
    }

    /// The panels that are in the same stack as another one.
    ///
    /// # Arguments
    ///
    /// * `layout` - Where the panels are.
    /// * `panel` - The id of the other one.
    fn stack<'a>(layout: &'a Layout, panel: &str) -> &'a [String] {
        let stack = layout.root.as_ref().unwrap().find(panel);
        &stack.expect("the panel is open").panels
    }

    #[test]
    fn a_panel_joins_the_tabs_of_another_one() {
        let mut layout = layout();
        layout.move_to("c", "a", Target::Tabs);
        assert_eq!(stack(&layout, "a"), ["a", "b", "c"]);
        assert!(matches!(
            layout.root,
            Some(Node::Stack(Stack { active: 2, .. }))
        ));
    }

    #[test]
    fn a_panel_leaves_its_tabs_for_a_side() {
        let mut layout = layout();
        layout.move_to("b", "b", Target::Bottom);
        assert_eq!(stack(&layout, "a"), ["a"]);
        assert_eq!(stack(&layout, "b"), ["b"]);
    }

    #[test]
    fn a_panel_alone_stays_where_it_is() {
        let mut layout = layout();
        let before = layout.root.clone();
        layout.move_to("c", "c", Target::Left);
        assert_eq!(layout.root, before);
    }

    #[test]
    fn closing_the_last_panel_of_a_side_gives_its_place_back() {
        let mut layout = layout();
        layout.close("c");
        assert!(matches!(layout.root, Some(Node::Stack(_))));
        assert!(!layout.is_open("c"));
        layout.close("a");
        layout.close("b");
        assert_eq!(layout.root, None);
    }

    #[test]
    fn the_center_takes_what_the_window_gains() {
        let Some(Node::Split(split)) = layout().root else {
            panic!("there are two sides");
        };
        for width in [900.0, 1400.0, 2560.0] {
            let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 500.0));
            let [center, side] = split.areas(area);
            assert_eq!(side.width(), 300.0);
            assert_eq!(center.width(), width - 300.0 - size::GAP);
        }
    }

    #[test]
    fn a_panel_can_take_a_share_of_another_one() {
        let half = |id, place| {
            let size = Some(Size::Share(0.5));
            PlacedPanel { id, place, size }
        };
        let panels = [
            half("side", Place::Beside("main")),
            half("low", Place::Below("side")),
            half("alone", Place::Beside("nothing")),
            placed("main", Place::Center),
        ];
        let mut layout = Layout::default();
        layout.add_missing(&panels);
        let Some(Node::Split(window)) = &layout.root else {
            panic!("there are two sides");
        };
        assert_eq!(stack(&layout, "alone"), ["alone"]);
        let Node::Split(split) = &window.parts[0] else {
            panic!("the center is split");
        };
        for width in [900.0, 2560.0] {
            let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 500.0));
            let [main, side] = split.areas(area);
            assert_eq!(main.width(), side.width());
        }
        assert!(matches!(&split.parts[1], Node::Split(split) if split.is_vertical));
    }

    #[test]
    fn a_damaged_layout_is_repaired() {
        let mut layout = layout();
        let Some(Node::Split(split)) = &mut layout.root else {
            panic!("there are two sides");
        };
        split.size = Size::Points(f32::NAN);
        split.parts[0] = Node::Stack(Stack {
            panels: vec!["c".to_owned(), "a".to_owned(), "a".to_owned()],
            active: 9,
        });
        let layout = layout.repaired();
        assert_eq!(stack(&layout, "a"), ["c", "a"]);
        assert!(matches!(
            layout.root,
            Some(Node::Stack(Stack { active: 1, .. }))
        ));
    }
}
