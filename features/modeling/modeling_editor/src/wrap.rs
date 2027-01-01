//! Keeps the mouse in the view during a motion: it goes on from the other side, so that a value has no end.
//!
//! Most systems let a program move the mouse. Wayland only does while the mouse is locked: it then stays in place, and
//! only tells how the user moves it. The view draws it meanwhile.

use editor_api::egui::viewport::CursorGrab;
use editor_api::egui::{
    Color32, Context, CursorIcon, Id, InputState, Pos2, Rect, Shape, Stroke, Ui, Vec2,
    ViewportCommand, pos2, vec2,
};
use std::sync::OnceLock;

/// How far inside of the view the mouse comes back, in points.
const INSIDE: f32 = 4.0;
/// For how many frames a jump can be late once the user brings the mouse back by themselves.
const PATIENCE: u32 = 10;

/// A jump of the mouse to the other side of the view. The system takes a moment to do it, and some do not.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wrap {
    /// How far the mouse was told to jump, until it does.
    asked: Option<Vec2>,
    /// For how many frames the mouse is in the view since then.
    waited: u32,
    /// The mouse is locked: it does not move by itself.
    is_locked: bool,
}

/// The mouse while it is locked. egui keeps it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Locked {
    /// Where the user sees it.
    place: Pos2,
    /// The system was told to put it there, before it is free again.
    is_leaving: bool,
}

impl Wrap {
    /// How the user moved the mouse since the last frame, without the jumps.
    ///
    /// # Arguments
    ///
    /// * `input` - What the user did.
    pub fn moved(&mut self, input: &InputState) -> Vec2 {
        let seen = input.pointer.delta();
        if !self.is_locked {
            return self.without_jump(seen);
        }
        let scale = input.viewport().native_pixels_per_point;
        let scale = scale.map_or(1.0, |scale| scale / input.pixels_per_point);
        let moved = input.pointer.motion().map(|moved| moved * scale);
        moved.unwrap_or(seen)
    }

    /// The same without the jump that was asked for.
    ///
    /// # Arguments
    ///
    /// * `moved` - How the mouse moved since the last frame.
    fn without_jump(&mut self, moved: Vec2) -> Vec2 {
        let Some(jump) = self.asked else {
            return moved;
        };
        let rest = moved - jump;
        if rest.length() < moved.length() {
            self.asked = None;
            return rest;
        }
        moved
    }

    /// Sends the mouse to the other side once it leaves the view. Returns how far it jumped by now.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `view` - Where the view is in the window.
    /// * `moved` - How the user [moved](Self::moved) the mouse in this frame.
    pub fn keep_inside(&mut self, ui: &Ui, view: Rect, moved: Vec2) -> Vec2 {
        if needs_lock() {
            return self.move_locked(ui.ctx(), view, moved);
        }
        let Some(pointer) = ui.input(|input| input.pointer.latest_pos()) else {
            return Vec2::ZERO;
        };
        if view.contains(pointer) {
            self.waited += 1;
            self.asked = self.asked.filter(|_| self.waited < PATIENCE);
        } else if self.asked.is_none() {
            let place = other_side(view, pointer);
            self.asked = Some(place - pointer);
            self.waited = 0;
            let command = ViewportCommand::CursorPosition(place);
            ui.ctx().send_viewport_cmd(command);
            ui.request_repaint();
        }
        Vec2::ZERO
    }

    /// Locks the mouse, and moves the one that the user sees. Returns how far it jumped.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `view` - Where the view is in the window.
    /// * `moved` - How the user moved the mouse in this frame.
    fn move_locked(&mut self, ctx: &Context, view: Rect, moved: Vec2) -> Vec2 {
        let Some(place) = mouse(ctx) else {
            return Vec2::ZERO;
        };
        if locked(ctx).is_none_or(|locked| locked.is_leaving) {
            ctx.send_viewport_cmd(ViewportCommand::CursorGrab(CursorGrab::Locked));
        }
        let wanted = if self.is_locked { place + moved } else { place };
        self.is_locked = true;
        let place = other_side(view, wanted);
        let locked = Locked {
            place,
            is_leaving: false,
        };
        ctx.data_mut(|data| data.insert_temp(id(), locked));
        ctx.request_repaint();
        place - wanted
    }
}

/// Whether the mouse has to be locked for a program to move it.
fn needs_lock() -> bool {
    static IS_NEEDED: OnceLock<bool> = OnceLock::new();
    *IS_NEEDED.get_or_init(|| {
        let is_set = |name| std::env::var_os(name).is_some_and(|value| !value.is_empty());
        cfg!(target_os = "linux") && (is_set("WAYLAND_DISPLAY") || is_set("WAYLAND_SOCKET"))
    })
}

/// Where egui keeps the locked mouse.
fn id() -> Id {
    Id::unique("modeling.locked_mouse")
}

/// The mouse if it is locked.
///
/// # Arguments
///
/// * `ctx` - The window.
fn locked(ctx: &Context) -> Option<Locked> {
    ctx.data(|data| data.get_temp(id()))
}

/// Where the user sees the mouse, even while it is locked. `None` if it is not there.
///
/// # Arguments
///
/// * `ctx` - The window.
pub fn mouse(ctx: &Context) -> Option<Pos2> {
    let locked = locked(ctx).map(|locked| locked.place);
    locked.or_else(|| ctx.input(|input| input.pointer.latest_pos()))
}

/// Draws the mouse while it is locked, and frees it where the user sees it once no motion goes on.
///
/// The system only takes the place of the mouse with the next image, so it is free one frame later.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `is_moving` - Whether a motion goes on.
pub fn show_locked(ui: &Ui, is_moving: bool) {
    let ctx = ui.ctx();
    let Some(mut locked) = locked(ctx) else {
        return;
    };
    if is_moving || !locked.is_leaving {
        ctx.set_cursor_icon(CursorIcon::None);
        ui.painter().extend(arrow(locked.place));
    }
    if is_moving {
        return;
    }
    if locked.is_leaving {
        ctx.send_viewport_cmd(ViewportCommand::CursorGrab(CursorGrab::None));
        ctx.data_mut(|data| data.remove::<Locked>(id()));
    } else {
        locked.is_leaving = true;
        ctx.send_viewport_cmd(ViewportCommand::CursorPosition(locked.place));
        ctx.data_mut(|data| data.insert_temp(id(), locked));
    }
    ctx.request_repaint();
}

/// The arrow of a mouse. It is not a single shape because it has a hollow.
///
/// # Arguments
///
/// * `tip` - What it points at.
pub fn arrow(tip: Pos2) -> [Shape; 3] {
    let [low, hollow, right] = [(0.0, 15.0), (4.2, 11.3), (10.6, 10.6)];
    let [low, hollow, right] = [low, hollow, right].map(|(x, y)| tip + vec2(x, y));
    let part =
        |corners: [Pos2; 3]| Shape::convex_polygon(corners.to_vec(), Color32::WHITE, Stroke::NONE);
    let around = vec![tip, low, hollow, right];
    [
        part([tip, low, hollow]),
        part([tip, hollow, right]),
        Shape::closed_line(around, Stroke::new(1.2, Color32::BLACK)),
    ]
}

/// Where the mouse comes back once it leaves the view.
///
/// # Arguments
///
/// * `view` - Where the view is.
/// * `pointer` - Where the mouse is.
fn other_side(view: Rect, pointer: Pos2) -> Pos2 {
    let across = |value: f32, start: f32, end: f32| {
        if value < start {
            end - INSIDE
        } else if value > end {
            start + INSIDE
        } else {
            value
        }
    };
    pos2(
        across(pointer.x, view.left(), view.right()),
        across(pointer.y, view.top(), view.bottom()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_api::egui::{Event, RawInput, ViewportId};

    #[test]
    fn the_mouse_comes_back_from_the_other_side() {
        let view = Rect::from_min_max(pos2(100.0, 50.0), pos2(500.0, 350.0));
        assert_eq!(other_side(view, pos2(510.0, 200.0)), pos2(104.0, 200.0));
        assert_eq!(other_side(view, pos2(90.0, 360.0)), pos2(496.0, 54.0));
        assert_eq!(other_side(view, pos2(300.0, 200.0)), pos2(300.0, 200.0));
    }

    /// The user still moves the mouse before the system makes it jump, and during the jump.
    #[test]
    fn a_jump_is_not_a_movement() {
        let mut wrap = Wrap {
            asked: Some(vec2(-396.0, 0.0)),
            ..Wrap::default()
        };
        assert_eq!(wrap.without_jump(vec2(5.0, 1.0)), vec2(5.0, 1.0));
        assert_eq!(wrap.without_jump(vec2(-390.0, 2.0)), vec2(6.0, 2.0));
        assert_eq!(wrap.without_jump(vec2(-300.0, 0.0)), vec2(-300.0, 0.0));
    }

    /// The mouse that the user sees goes around the view, and the system gets it back at the end.
    #[test]
    fn a_locked_mouse_goes_on_from_the_other_side() {
        let view = Rect::from_min_max(pos2(100.0, 50.0), pos2(500.0, 350.0));
        let ctx = Context::default();
        let input = || RawInput {
            events: vec![Event::PointerMoved(pos2(490.0, 200.0))],
            ..RawInput::default()
        };
        let mut wrap = Wrap::default();
        let commands = |run: &mut dyn FnMut(&mut Ui)| {
            let mut output = ctx.run_ui(input(), run);
            output.textures_delta.clear();
            let commands = &output.viewport_output[&ViewportId::ROOT].commands;
            let is_for_mouse = |it: &&ViewportCommand| !matches!(it, ViewportCommand::SetTheme(_));
            commands
                .iter()
                .filter(is_for_mouse)
                .cloned()
                .collect::<Vec<_>>()
        };
        let locks = commands(&mut |ui| {
            assert_eq!(wrap.move_locked(ui.ctx(), view, Vec2::ZERO), Vec2::ZERO);
        });
        assert_eq!(locks, [ViewportCommand::CursorGrab(CursorGrab::Locked)]);
        let locks = commands(&mut |ui| {
            let jumped = wrap.move_locked(ui.ctx(), view, vec2(20.0, 0.0));
            assert_eq!(jumped, vec2(-406.0, 0.0));
            show_locked(ui, true);
        });
        assert_eq!(locks, []);
        let end = pos2(104.0, 200.0);
        assert_eq!(mouse(&ctx), Some(end));
        let places = commands(&mut |ui| show_locked(ui, false));
        assert_eq!(places, [ViewportCommand::CursorPosition(end)]);
        let frees = commands(&mut |ui| show_locked(ui, false));
        assert_eq!(frees, [ViewportCommand::CursorGrab(CursorGrab::None)]);
        assert_eq!(locked(&ctx), None);
    }
}
