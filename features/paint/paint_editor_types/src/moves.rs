//! What the mouse did since the last frame. A frame can be long, so all of its places count.

use editor_api::egui::{Event, Modifiers, PointerButton, Pos2, Response, Ui};

/// Further than this, it is not a click anymore. It is the distance of egui.
const CLICK: f32 = 6.0;

/// Something that the left button or the mouse did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Move {
    Press(Pos2, Modifiers),
    To(Pos2),
    Release(Pos2),
}

impl Move {
    /// `None` for what is not about the left button or the place of the mouse.
    ///
    /// # Arguments
    ///
    /// * `event` - What the window received.
    fn of(event: &Event) -> Option<Self> {
        match event {
            Event::PointerMoved(place) => Some(Self::To(*place)),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers,
            } => Some(match pressed {
                true => Self::Press(*pos, *modifiers),
                false => Self::Release(*pos),
            }),
            _ => None,
        }
    }

    /// Where the mouse was, on the screen.
    pub fn place(&self) -> Pos2 {
        match self {
            Self::Press(place, _) | Self::To(place) | Self::Release(place) => *place,
        }
    }
}

/// What the mouse did during the frame, in order.
///
/// # Arguments
///
/// * `ui` - Any part of the window.
pub fn moves(ui: &Ui) -> Vec<Move> {
    ui.input(|input| input.events.iter().filter_map(Move::of).collect())
}

/// What comes from the first time that the button goes down.
///
/// # Arguments
///
/// * `moves` - What the user did, in order.
pub fn from_press(mut moves: Vec<Move>) -> Vec<Move> {
    let is_press = |it: &Move| matches!(it, Move::Press(..));
    let start = moves.iter().position(is_press).unwrap_or(moves.len());
    moves.split_off(start)
}

/// Cuts moves before each press. The first part may have none.
///
/// # Arguments
///
/// * `moves` - In the order of the frame.
pub fn by_press(moves: Vec<Move>) -> Vec<Vec<Move>> {
    let mut parts = vec![Vec::new()];
    for step in moves {
        if matches!(step, Move::Press(..)) {
            parts.push(Vec::new());
        }
        parts.last_mut().expect("there is a part").push(step);
    }
    parts
}

/// Whether the mouse went too far for a click before the button went up. The first move is the
/// press.
///
/// # Arguments
///
/// * `moves` - What the user did, in order.
pub fn is_drag(moves: &[Move]) -> bool {
    let is_far = |it: &Move| it.place().distance(moves[0].place()) > CLICK;
    let is_held = |it: &&Move| !matches!(it, Move::Release(_));
    moves.iter().take_while(is_held).any(is_far)
}

/// Whether the button went up.
///
/// # Arguments
///
/// * `moves` - What the user did, in order.
pub fn has_release(moves: &[Move]) -> bool {
    moves.iter().any(|it| matches!(it, Move::Release(_)))
}

/// Whether the button went down on a view, and nothing over it. It may have gone up since, even in
/// the same frame.
///
/// # Arguments
///
/// * `ui` - Where the view is.
/// * `view` - What the user paints on.
/// * `place` - Where the button went down, on the screen.
pub fn is_pressed_on(ui: &Ui, view: &Response, place: Pos2) -> bool {
    let Response { id, layer_id, .. } = *view;
    if !view.rect.contains(place) || ui.ctx().layer_id_at(place) != Some(layer_id) {
        return false;
    }
    let is_over = |margin: f32| {
        ui.ctx().viewport(|viewport| {
            let widgets = viewport.prev_pass.widgets.get_layer(layer_id);
            let mut above = widgets.skip_while(|it| it.id != id).skip(1);
            above.any(|it| {
                let is_interactive = it.sense.senses_click() || it.sense.senses_drag();
                is_interactive && it.interact_rect.expand(margin).contains(place)
            })
        })
    };
    let is_given = view.is_pointer_button_down_on() || view.clicked();
    let reach = ui.style().interaction.interact_radius;
    !is_over(0.0) && (is_given || !is_over(reach))
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_api::egui::pos2;

    /// The button goes down.
    ///
    /// # Arguments
    ///
    /// * `x` - How far from the left.
    fn press(x: f32) -> Move {
        Move::Press(pos2(x, 0.0), Modifiers::NONE)
    }

    /// The mouse goes somewhere.
    ///
    /// # Arguments
    ///
    /// * `x` - How far from the left.
    fn to(x: f32) -> Move {
        Move::To(pos2(x, 0.0))
    }

    #[test]
    fn a_drag_goes_further_than_a_click() {
        let release = Move::Release(pos2(30.0, 0.0));
        assert!(!is_drag(&[press(0.0), to(3.0)]));
        assert!(is_drag(&[press(0.0), to(3.0), to(10.0)]));
        assert!(!is_drag(&[press(0.0), release, to(30.0)]));
    }

    #[test]
    fn moves_are_cut_before_each_press() {
        let all = vec![to(1.0), press(2.0), to(3.0), press(4.0)];
        let parts = [vec![to(1.0)], vec![press(2.0), to(3.0)], vec![press(4.0)]];
        assert_eq!(by_press(all), parts);
    }

    #[test]
    fn what_comes_before_a_press_is_left_out() {
        let all = vec![to(1.0), press(2.0), to(3.0)];
        assert_eq!(from_press(all), [press(2.0), to(3.0)]);
        assert!(from_press(vec![to(1.0)]).is_empty());
    }
}
