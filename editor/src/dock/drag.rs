use super::tabs::{Tab, draw};
use super::{Changes, Stack, Target, square};
use editor_api::egui::{
    Id, Key, LayerId, Order, PointerButton, Pos2, Rect, Response, StrokeKind, Ui, UiBuilder, Vec2,
    vec2,
};
use editor_api::ui_kit::{CHEVRON, Icon, Theme, size};

/// Between the centers of two targets, and the side of each one.
const STEP: f32 = 36.0;
const SIDE: f32 = 32.0;

const TARGETS: [(Target, Vec2, Icon); 5] = [
    (Target::Tabs, vec2(0.0, 0.0), Icon::Group),
    (Target::Left, vec2(-STEP, 0.0), Icon::ChevronLeft),
    (Target::Right, vec2(STEP, 0.0), Icon::ChevronRight),
    (Target::Top, vec2(0.0, -STEP), Icon::ChevronDown),
    (Target::Bottom, vec2(0.0, STEP), Icon::ChevronDown),
];

/// Where the id of the dragged panel is kept.
fn dragged_id() -> Id {
    Id::unique("dragged panel")
}

/// The id of the panel that the user drags.
///
/// # Arguments
///
/// * `ui` - The window.
fn dragged(ui: &Ui) -> Option<String> {
    ui.data(|data| data.get_temp(dragged_id()))
}

/// Forgets the dragged panel, once every stack had a chance to take it.
///
/// # Arguments
///
/// * `ui` - The window.
pub fn end(ui: &Ui) {
    ui.data_mut(|data| data.remove::<String>(dragged_id()));
}

/// Starts, shows and ends the move of a tab.
///
/// # Arguments
///
/// * `ui` - The window.
/// * `response` - The tab, with what the mouse does on it.
/// * `panel` - The id of its panel.
/// * `tab` - What the tab shows.
/// * `changes` - What gets the panel that is dropped.
pub fn follow(ui: &Ui, response: &Response, panel: &str, tab: &Tab, changes: &mut Changes) {
    if response.drag_started_by(PointerButton::Primary) {
        ui.data_mut(|data| data.insert_temp(dragged_id(), panel.to_owned()));
    }
    if dragged(ui).as_deref() != Some(panel) {
        return;
    }
    if ui.input(|input| input.key_pressed(Key::Escape)) {
        ui.ctx().stop_dragging();
        end(ui);
    } else if response.drag_stopped() {
        changes.dropped = Some(panel.to_owned());
    } else if let Some(pointer) = ui.ctx().pointer_latest_pos() {
        ghost(ui, pointer, tab);
    }
}

/// A copy of the tab next to the pointer.
///
/// # Arguments
///
/// * `ui` - The window.
/// * `pointer` - Where the mouse is.
/// * `tab` - What the tab shows.
fn ghost(ui: &Ui, pointer: Pos2, tab: &Tab) {
    let theme = Theme::of(ui);
    let above = above(ui, Order::Tooltip);
    let title = ui.painter().layout_no_wrap(
        tab.title.clone(),
        editor_api::ui_kit::semibold(12.0),
        theme.text,
    );
    let space = vec2(title.size().x + 42.0, 28.0);
    let area = Rect::from_min_size(pointer + vec2(6.0, 8.0), space);
    let painter = above.painter();
    painter.rect(
        area,
        14.0,
        theme.menu,
        (1.0, theme.green_text),
        StrokeKind::Inside,
    );
    let plain = Tab {
        errors: 0,
        warnings: 0,
        has_failed: false,
        ..tab.clone()
    };
    draw(&above, area.translate(vec2(4.0, 0.0)), &plain, theme.text);
}

/// Shows where the dragged panel can go in a stack that is under the pointer. Returns
/// where it would go now.
///
/// # Arguments
///
/// * `ui` - The window.
/// * `area` - Where the stack is.
/// * `bar` - Where its tabs are.
/// * `stack` - The stack.
pub fn targets(ui: &Ui, area: Rect, bar: Rect, stack: &Stack) -> Option<Target> {
    let panel = dragged(ui)?;
    let pointer = ui.ctx().pointer_latest_pos()?;
    if !area.contains(pointer) || stack.panels == [panel] {
        return None;
    }
    let mut chosen = bar.contains(pointer).then_some(Target::Tabs);
    for (target, offset, _) in TARGETS {
        if square(area.center() + offset, SIDE).contains(pointer) {
            chosen = Some(target);
        }
    }
    let above = above(ui, Order::Foreground);
    if let Some(chosen) = chosen {
        preview(&above, landing(area, chosen));
    }
    for (target, offset, icon) in TARGETS {
        let place = square(area.center() + offset, SIDE);
        show_target(&above, place, target, icon, chosen == Some(target));
    }
    chosen
}

/// Draws a place where the panel can go.
///
/// There is no icon for the top, so it is drawn here.
///
/// # Arguments
///
/// * `ui` - The window.
/// * `place` - Where to draw it.
/// * `target` - The place.
/// * `icon` - Its icon.
/// * `is_chosen` - Whether the panel would go there now.
fn show_target(ui: &Ui, place: Rect, target: Target, icon: Icon, is_chosen: bool) {
    let theme = Theme::of(ui);
    let (fill, ink, line) = match is_chosen {
        true => (theme.green, theme.on_green, theme.green),
        false => (theme.menu, theme.text, theme.outline),
    };
    let painter = ui.painter();
    painter.rect(place, 9.0, fill, (1.0, line), StrokeKind::Inside);
    if target == Target::Top {
        let (center, half) = (place.center(), 3.5);
        let points = [
            center + vec2(-half, half / 2.0),
            center + vec2(0.0, -half / 2.0),
            center + vec2(half, half / 2.0),
        ];
        painter.line(points.to_vec(), (1.3, ink));
    } else {
        icon.paint(ui, place.center(), CHEVRON, ink);
    }
}

/// The part of a stack that a panel would take.
///
/// # Arguments
///
/// * `area` - Where the stack is.
/// * `target` - The place.
fn landing(area: Rect, target: Target) -> Rect {
    let center = area.center();
    match target {
        Target::Tabs => area,
        Target::Left => area.with_max_x(center.x),
        Target::Right => area.with_min_x(center.x),
        Target::Top => area.with_max_y(center.y),
        Target::Bottom => area.with_min_y(center.y),
    }
}

/// Shows the room that the panel would take.
///
/// # Arguments
///
/// * `ui` - The window.
/// * `area` - This room.
fn preview(ui: &Ui, area: Rect) {
    let theme = Theme::of(ui);
    let radius = f32::from(size::PANEL_RADIUS);
    let fill = theme.green.gamma_multiply(0.22);
    ui.painter()
        .rect(area, radius, fill, theme.focus(), StrokeKind::Inside);
}

/// To draw over everything else, anywhere in the window.
///
/// # Arguments
///
/// * `ui` - The window.
/// * `order` - The level of the layer. It is drawn over the lower ones.
fn above(ui: &Ui, order: Order) -> Ui {
    let layer = LayerId::new(order, Id::unique(("dock", order)));
    let builder = UiBuilder::new().layer_id(layer);
    Ui::new(ui.ctx().clone(), layer.id, builder)
}
