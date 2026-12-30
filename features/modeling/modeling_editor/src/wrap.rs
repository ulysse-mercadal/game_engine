//! Keeps the mouse in the view during a motion: it goes on from the other side, so that a value has no end.

use editor_api::egui::{Pos2, Rect, Ui, Vec2, ViewportCommand, pos2};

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
}

impl Wrap {
    /// How the user moved the mouse, without the jump.
    ///
    /// # Arguments
    ///
    /// * `moved` - How the mouse moved since the last frame.
    pub fn without_jump(&mut self, moved: Vec2) -> Vec2 {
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

    /// Sends the mouse to the other side once it leaves the view.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `view` - Where the view is in the window.
    pub fn keep_inside(&mut self, ui: &Ui, view: Rect) {
        let Some(pointer) = ui.input(|input| input.pointer.latest_pos()) else {
            return;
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
    }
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
    use editor_api::egui::vec2;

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
            waited: 0,
        };
        assert_eq!(wrap.without_jump(vec2(5.0, 1.0)), vec2(5.0, 1.0));
        assert_eq!(wrap.without_jump(vec2(-390.0, 2.0)), vec2(6.0, 2.0));
        assert_eq!(wrap.without_jump(vec2(-300.0, 0.0)), vec2(-300.0, 0.0));
    }
}
