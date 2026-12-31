use crate::{Theme, size};
use egui::{
    Area, Context, Frame, Id, Order, Popup, Pos2, Rect, RectAlign, Response, Tooltip, Ui, pos2,
    vec2,
};

/// How long the mouse stays on a line before its window opens, in seconds.
const DELAY: f64 = 0.26;
/// The same once the window of another line is open.
const SHORT_DELAY: f64 = 0.05;
/// How long the window stays once the mouse left it, in seconds. The mouse can go over a corner meanwhile.
const STAYS: f64 = 0.16;
/// Between the line and its window, and around the window.
const GAP: f32 = 8.0;

/// The line whose window is open, or will be soon.
#[derive(Clone, Copy)]
struct Shown {
    line: Id,
    opens_at: f64,
    /// When the mouse left both the line and the window.
    left_at: Option<f64>,
    /// What the window took the last time that it was drawn.
    area: Option<Rect>,
    frame: u64,
}

fn place_of_shown() -> Id {
    Id::unique("ui_kit flyout")
}

/// Whether the window of a line is open.
///
/// # Arguments
///
/// * `ctx` - The window of the editor.
pub fn is_flyout_open(ctx: &Context) -> bool {
    let shown = ctx.data(|data| data.get_temp::<Shown>(place_of_shown()));
    let frame = ctx.cumulative_frame_nr();
    shown.is_some_and(|shown| shown.area.is_some() && shown.frame + 1 >= frame)
}

/// Closes the window that a line opened.
///
/// # Arguments
///
/// * `ctx` - The window of the editor.
pub fn close_flyout(ctx: &Context) {
    ctx.data_mut(|data| data.remove::<Shown>(place_of_shown()));
}

/// Opens a window on the right of a line while the mouse is over it, for what explains the line or the other
/// choices behind it. It stays while the mouse is in it. To call at each frame, for each line that has one.
///
/// # Arguments
///
/// * `line` - The line.
/// * `content` - What is in the window.
pub fn flyout(line: &Response, content: impl FnOnce(&mut Ui)) {
    let ctx = &line.ctx;
    let place = place_of_shown();
    let (now, frame) = (ctx.input(|input| input.time), ctx.cumulative_frame_nr());
    let known = ctx.data(|data| data.get_temp::<Shown>(place));
    let is_busy = ctx.input(|input| input.pointer.any_down()) || Popup::is_any_open(ctx);
    let starts = line.hovered() && !is_busy && known.is_none_or(|known| known.line != line.id);
    let known = match starts {
        true => Some(Shown {
            line: line.id,
            opens_at: now
                + if is_flyout_open(ctx) {
                    SHORT_DELAY
                } else {
                    DELAY
                },
            left_at: None,
            area: None,
            frame,
        }),
        false => known.filter(|known| known.line == line.id),
    };
    let Some(mut shown) = known else {
        return;
    };
    let is_clicked = line.clicked() || line.is_pointer_button_down_on();
    let is_in = line.hovered() || shown.area.is_some_and(|area| is_over(ctx, area));
    shown.left_at = match is_in {
        true => None,
        false => shown.left_at.or(Some(now)),
    };
    let is_left = shown.left_at.is_some_and(|left| now - left >= STAYS);
    if is_clicked || is_left || shown.area.is_none() && !is_in {
        return close_flyout(ctx);
    }
    shown.frame = frame;
    ctx.data_mut(|data| data.insert_temp(place, shown));
    if now < shown.opens_at {
        ctx.request_repaint_after_secs((shown.opens_at - now) as f32);
        return;
    }
    if shown.left_at.is_some() {
        ctx.request_repaint_after_secs(STAYS as f32);
    }
    let area = window(line, content);
    ctx.data_mut(|data| {
        if let Some(mut kept) = data.get_temp::<Shown>(place) {
            kept.area = Some(area);
            data.insert_temp(place, kept);
        }
    });
}

/// Draws the window. Returns where it is.
///
/// # Arguments
///
/// * `line` - The line that opens it.
/// * `content` - What is in the window.
fn window(line: &Response, content: impl FnOnce(&mut Ui)) -> Rect {
    let ctx = &line.ctx;
    let start: Pos2 = pos2(line.rect.right() + GAP, line.rect.top() - GAP);
    let area = Area::new(line.id.with("flyout"))
        .order(Order::Foreground)
        .constrain_to(ctx.content_rect().shrink(GAP))
        .fixed_pos(start);
    let shown = area.show(ctx, |ui| {
        ui.spacing_mut().item_spacing = vec2(size::GAP, size::GAP);
        content(ui);
    });
    let beside = ctx.data(|data| data.get_temp::<Rect>(place_beside()));
    ctx.data_mut(|data| data.remove::<Rect>(place_beside()));
    match beside {
        Some(beside) => shown.response.rect.union(beside),
        None => shown.response.rect,
    }
}

fn place_beside() -> Id {
    Id::unique("ui_kit flyout beside")
}

/// Shows more on the right of what a [`flyout`] has until now. It goes higher when there is not enough room below,
/// without moving the rest.
///
/// # Arguments
///
/// * `ui` - The window.
/// * `content` - What is there.
pub fn flyout_beside(ui: &Ui, content: impl FnOnce(&mut Ui)) {
    let ctx = ui.ctx();
    let area = Area::new(ui.scope_id().with("beside"))
        .order(Order::Foreground)
        .constrain_to(ctx.content_rect().shrink(GAP))
        .fixed_pos(ui.min_rect().right_top() + vec2(size::GAP, 0.0));
    let shown = area.show(ctx, content);
    let place = shown.response.rect;
    ctx.data_mut(|data| data.insert_temp(place_beside(), place));
}

/// A surface of a [`flyout`], with round corners.
///
/// # Arguments
///
/// * `ui` - The window.
/// * `content` - What is on the surface.
pub fn flyout_card<R>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> R {
    const RADIUS: u8 = 14;
    let theme = Theme::of(ui);
    let frame = Frame::new()
        .fill(theme.panel)
        .stroke((1.0, theme.line))
        .corner_radius(RADIUS)
        .inner_margin(GAP)
        .shadow(ui.visuals().popup_shadow);
    frame.show(ui, |ui| ui.vertical(content).inner).inner
}

/// Shows more on the left of a line while the mouse stays over it, or on the right if there is no room. The line can
/// be in a menu.
///
/// # Arguments
///
/// * `line` - The line.
/// * `content` - What to show.
pub fn show_beside(line: &Response, content: impl FnOnce(&mut Ui)) {
    let mut window = Tooltip::for_enabled(line);
    window.popup = window
        .popup
        .align(RectAlign::LEFT_START)
        .align_alternatives(&[RectAlign::RIGHT_START, RectAlign::LEFT_END])
        .gap(GAP);
    window.show(content);
}

/// Whether the mouse is over the window, or between it and its line.
///
/// # Arguments
///
/// * `ctx` - The window of the editor.
/// * `area` - Where the window of the line is.
fn is_over(ctx: &Context, area: Rect) -> bool {
    let place = ctx.input(|input| input.pointer.latest_pos());
    place.is_some_and(|place| area.expand(GAP).contains(place))
}
