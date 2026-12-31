use editor_api::egui::{Key, Modifiers, Pos2, Rect, Response, Ui, Vec2};
use editor_api::ui_kit::is_pressed_on;
use engine_api::ecs::Entity;
use paint_editor_types::{Move, moves};
use sculpt_editor_types::AreaShape;
use std::f32::consts::TAU;

/// How far the mouse goes before a lasso has another point.
const LASSO_STEP: f32 = 3.0;

/// How close to its first point, or to the last one, a click ends a polygon.
const CLOSE: f32 = 8.0;

/// What is smaller than this on the screen was only a click.
const SMALLEST: f32 = 3.0;

/// The angle between two directions of a line while Ctrl is held.
const ANGLE_STEP: f32 = TAU / 24.0;

/// A part of the view that the user is drawing.
#[derive(Clone, Debug, PartialEq)]
pub struct Gesture {
    use_of: Use,
    /// The corners, or the ends. The last one follows the mouse, except for a lasso.
    points: Vec<Pos2>,
    /// Whether the other side of a line counts.
    is_flipped: bool,
    /// Whether Ctrl was held at the start.
    is_opposite: bool,
    /// Where the button went down. It moves with the outline.
    start: Pos2,
    /// Where the mouse was the last time.
    last: Pos2,
    /// The last frame when the user could draw.
    frame: u64,
}

/// What the user draws an area for. A gesture does not go on for something else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Use {
    pub object: Entity,
    /// Id of the tool.
    pub tool: &'static str,
    pub shape: AreaShape,
    /// Whether Ctrl does the opposite.
    pub has_opposite: bool,
}

/// What the user drew.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    /// Two points for a line, whose right side counts, and more for the others.
    pub outline: Vec<Pos2>,
    /// Whether they want the opposite of what the tool does.
    pub is_opposite: bool,
    /// Where the button went down. It moved with the outline.
    pub start: Pos2,
}

/// The keys that change a gesture while it goes on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Held {
    /// All of it moves with the mouse.
    is_moving: bool,
    /// A line only goes along some directions.
    is_stepping: bool,
}

/// Lets the user draw a part of the view. Returns it once it is done. With Alt, the button is for the view.
///
/// # Arguments
///
/// * `ui` - Has the mouse and the keyboard.
/// * `view` - The image of the scene.
/// * `use_of` - What it is for.
/// * `current` - What they are drawing. `None` if they did not start.
pub fn follow(
    ui: &Ui,
    view: &Response,
    use_of: Use,
    current: &mut Option<Gesture>,
) -> Option<Drawn> {
    let frame = ui.ctx().cumulative_frame_nr();
    let is_writing = ui.ctx().text_edit_focused();
    let is_pressed = |key: Key| !is_writing && ui.input(|input| input.key_pressed(key));
    let is_given_up =
        is_pressed(Key::Escape) || ui.input(|input| input.pointer.secondary_pressed());
    let goes_on = |it: &mut Gesture| {
        let is_next = std::mem::replace(&mut it.frame, frame) + 1 >= frame;
        is_next && it.use_of == use_of && !is_given_up
    };
    if current.as_mut().is_some_and(|it| !goes_on(it)) {
        *current = None;
        return None;
    }
    let held = ui.input(|input| Held {
        is_moving: input.key_down(Key::Space),
        is_stepping: input.modifiers.command,
    });
    for step in moves(ui) {
        let press = match step {
            Move::Press(place, modifiers) => Some((place, modifiers)),
            Move::To(_) | Move::Release(_) => None,
        };
        let is_elsewhere =
            |(place, held): (Pos2, Modifiers)| held.alt || !is_pressed_on(ui, view, place);
        if press.is_some_and(is_elsewhere) {
            continue;
        }
        if let Some(gesture) = current {
            if gesture.step(step, held) {
                return current.take().and_then(Gesture::drawn);
            }
        } else if let Some((place, modifiers)) = press {
            *current = Some(Gesture::new(use_of, place, modifiers, frame));
        }
    }
    let gesture = current.as_mut()?;
    match use_of.shape {
        AreaShape::Line => gesture.is_flipped ^= is_pressed(Key::F),
        AreaShape::Polygon if is_pressed(Key::Backspace) => gesture.forget_last(),
        AreaShape::Polygon if is_pressed(Key::Enter) => {
            return current.take().and_then(Gesture::drawn);
        }
        _ => {}
    }
    None
}

impl Gesture {
    /// What the user starts to draw.
    ///
    /// # Arguments
    ///
    /// * `use_of` - What it is for.
    /// * `place` - Where the button went down.
    /// * `modifiers` - The keys that were held.
    /// * `frame` - The current one.
    fn new(use_of: Use, place: Pos2, modifiers: Modifiers, frame: u64) -> Self {
        let is_lasso = use_of.shape == AreaShape::Lasso;
        Self {
            use_of,
            points: vec![place; if is_lasso { 1 } else { 2 }],
            is_flipped: false,
            is_opposite: use_of.has_opposite && modifiers.command,
            start: place,
            last: place,
            frame,
        }
    }

    /// Follows the mouse. Returns whether the gesture is over.
    ///
    /// # Arguments
    ///
    /// * `step` - What the mouse did.
    /// * `held` - The keys that are held.
    fn step(&mut self, step: Move, held: Held) -> bool {
        self.go_to(step.place(), held);
        match (self.use_of.shape, step) {
            (AreaShape::Polygon, Move::Press(place, _)) => self.click(place),
            (AreaShape::Polygon, _) | (_, Move::To(_) | Move::Press(..)) => false,
            (_, Move::Release(_)) => true,
        }
    }

    /// Moves the end of the gesture, or all of it.
    ///
    /// # Arguments
    ///
    /// * `place` - Where the mouse is.
    /// * `held` - The keys that are held.
    fn go_to(&mut self, place: Pos2, held: Held) {
        let motion = place - std::mem::replace(&mut self.last, place);
        if held.is_moving {
            self.points.iter_mut().for_each(|point| *point += motion);
            self.start += motion;
            return;
        }
        let Some(end) = self.points.last_mut() else {
            return;
        };
        if self.use_of.shape != AreaShape::Lasso {
            *end = place;
        } else if end.distance(place) >= LASSO_STEP {
            self.points.push(place);
        }
        if let ([start, end], AreaShape::Line) = (&mut self.points[..], self.use_of.shape)
            && held.is_stepping
            && !self.is_opposite
        {
            *end = *start + stepped(place - *start);
        }
    }

    /// Adds a corner to a polygon, or closes it. Returns whether it is closed.
    ///
    /// # Arguments
    ///
    /// * `place` - Where the user clicked.
    fn click(&mut self, place: Pos2) -> bool {
        let corners = &self.points[..self.points.len() - 1];
        let ends = [corners.first(), corners.last()].into_iter().flatten();
        let is_closed = ends.into_iter().any(|end| end.distance(place) < CLOSE);
        if is_closed {
            return corners.len() > 2;
        }
        self.points.push(place);
        false
    }

    /// Takes the last corner of a polygon back. The first one stays.
    fn forget_last(&mut self) {
        if self.points.len() > 2 {
            let end = self.points.pop();
            self.points.pop();
            self.points.extend(end);
        }
    }

    /// The points around what counts, or the ends of a line whose right side counts.
    pub fn outline(&self) -> Vec<Pos2> {
        match (self.use_of.shape, &self.points[..]) {
            (AreaShape::Box, [start, end]) => {
                let area = Rect::from_two_pos(*start, *end);
                let corners = [
                    area.left_top(),
                    area.right_top(),
                    area.right_bottom(),
                    area.left_bottom(),
                ];
                corners.to_vec()
            }
            (AreaShape::Line, [start, end]) if self.is_flipped => vec![*end, *start],
            (_, points) => points.to_vec(),
        }
    }

    /// What the user drew. `None` if it is too small to mean something.
    fn drawn(self) -> Option<Drawn> {
        let mut outline = self.outline();
        if self.use_of.shape == AreaShape::Polygon {
            let last = [outline.len() - 2, outline.len() - 1].map(|index| outline[index]);
            let ends = last[1].distance(last[0]).min(last[1].distance(outline[0]));
            if ends < CLOSE {
                outline.pop();
            }
        }
        let size = Rect::from_points(&outline).size();
        let has_all = self.use_of.shape == AreaShape::Line || outline.len() > 2;
        (has_all && size.max_elem() >= SMALLEST).then_some(Drawn {
            outline,
            is_opposite: self.is_opposite,
            start: self.start,
        })
    }
}

/// The closest direction that a line can take while Ctrl is held, with the same length.
///
/// # Arguments
///
/// * `way` - Where the user goes.
fn stepped(way: Vec2) -> Vec2 {
    let angle = (way.angle() / ANGLE_STEP).round() * ANGLE_STEP;
    Vec2::angled(angle) * way.length()
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_api::egui::pos2;

    /// A corner for each click of a polygon.
    const CORNERS: [Pos2; 3] = [pos2(0.0, 0.0), pos2(100.0, 0.0), pos2(100.0, 80.0)];

    /// What the user draws an area for.
    ///
    /// # Arguments
    ///
    /// * `shape` - What they draw.
    fn use_of(shape: AreaShape) -> Use {
        Use {
            object: Entity::new(1, 0),
            tool: "",
            shape,
            has_opposite: false,
        }
    }

    /// What the user draws by clicking.
    ///
    /// # Arguments
    ///
    /// * `clicks` - Where.
    fn polygon(clicks: &[Pos2]) -> (Gesture, bool) {
        let mut gesture = Gesture::new(use_of(AreaShape::Polygon), clicks[0], Modifiers::NONE, 0);
        let mut is_over = false;
        for place in &clicks[1..] {
            for step in [Move::To(*place), Move::Press(*place, Modifiers::NONE)] {
                is_over = gesture.step(step, Held::default());
            }
        }
        (gesture, is_over)
    }

    #[test]
    fn a_polygon_ends_on_its_first_point_or_on_a_second_click() {
        for end in [CORNERS[0], CORNERS[2]] {
            let (gesture, is_over) = polygon(&[&CORNERS[..], &[end]].concat());
            assert!(is_over);
            assert_eq!(gesture.drawn().unwrap().outline, CORNERS);
        }
        assert!(!polygon(&CORNERS).1);
        assert!(!polygon(&[CORNERS[0], CORNERS[1], CORNERS[1]]).1);
    }

    #[test]
    fn the_last_corner_can_be_taken_back() {
        let wrong = pos2(300.0, 300.0);
        let (mut gesture, _) = polygon(&[CORNERS[0], CORNERS[1], wrong]);
        gesture.forget_last();
        gesture.step(Move::Press(CORNERS[2], Modifiers::NONE), Held::default());
        assert_eq!(gesture.drawn().unwrap().outline, CORNERS);
    }

    #[test]
    fn a_line_turns_step_by_step_and_all_of_it_moves() {
        let mut gesture = Gesture::new(
            use_of(AreaShape::Line),
            pos2(10.0, 10.0),
            Modifiers::COMMAND,
            0,
        );
        let step = Held {
            is_stepping: true,
            ..Held::default()
        };
        gesture.step(Move::To(pos2(110.0, 13.0)), step);
        assert!((gesture.outline()[1].y - 10.0).abs() < 1e-3);
        let move_all = Held {
            is_moving: true,
            ..Held::default()
        };
        let before = gesture.outline();
        gesture.step(Move::To(pos2(115.0, 33.0)), move_all);
        for (before, after) in before.iter().zip(gesture.outline()) {
            assert_eq!(after - *before, Vec2::new(5.0, 20.0));
        }
        assert_eq!(gesture.start, pos2(15.0, 30.0));
        gesture.is_flipped = true;
        let start = gesture.points[0];
        assert_eq!(gesture.drawn().unwrap().outline[1], start);
    }

    #[test]
    fn a_click_alone_draws_nothing() {
        for shape in AreaShape::ALL {
            let mut gesture = Gesture::new(use_of(shape), CORNERS[2], Modifiers::NONE, 0);
            gesture.step(Move::Release(CORNERS[2]), Held::default());
            assert_eq!(gesture.drawn(), None, "{shape:?}");
        }
    }
}
