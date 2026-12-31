use glam::Vec2;

/// How far a movement goes at once while Ctrl is held: a part of the image, degrees, and a part
/// of the size.
const STEPS: [f32; 3] = [1.0 / 16.0, 5.0, 0.1];

/// Of the numbers that the user can write. A larger one is a mistake.
const LARGEST: f32 = 1e4;

/// What the user does to the selected points with the mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionKind {
    Move,
    Turn,
    Resize,
}

/// A change that follows the mouse until the user accepts it. Places are in pixels of the
/// image, for things to keep their shape when it is not a square.
#[derive(Clone, Debug)]
pub struct Motion {
    pub kind: MotionKind,
    /// Size of the image.
    pub size: Vec2,
    pub start: Vec2,
    /// What it turns and grows around.
    pub center: Vec2,
    /// The only axis that changes: 0 for the horizontal one, and 1 for the other.
    pub axis: Option<usize>,
    /// The number that the user writes.
    pub typed: String,
}

/// Where points go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moved {
    pub offset: Vec2,
    /// In radians.
    pub angle: f32,
    pub scale: Vec2,
}

impl Default for Moved {
    fn default() -> Self {
        Self {
            offset: Vec2::ZERO,
            angle: 0.0,
            scale: Vec2::ONE,
        }
    }
}

impl Motion {
    /// Starts from where the mouse is.
    ///
    /// # Arguments
    ///
    /// * `kind` - What the mouse does.
    /// * `size` - The size of the image, in pixels.
    /// * `start` - Where the mouse is, in texture coordinates.
    /// * `center` - The middle of what moves, in texture coordinates.
    pub fn new(kind: MotionKind, size: Vec2, start: Vec2, center: Vec2) -> Self {
        Self {
            kind,
            size,
            start: start * size,
            center: center * size,
            axis: None,
            typed: String::new(),
        }
    }

    /// Limits the change to an axis, or frees it if it already was.
    ///
    /// # Arguments
    ///
    /// * `axis` - 0 for the horizontal one, and 1 for the vertical one.
    pub fn hold(&mut self, axis: usize) {
        self.axis = (self.axis != Some(axis)).then_some(axis);
    }

    /// Takes what can be a part of a number.
    ///
    /// # Arguments
    ///
    /// * `text` - What the user wrote. The rest of it is ignored.
    pub fn write(&mut self, text: &str) {
        for letter in text.chars() {
            match letter {
                '-' if self.typed.starts_with('-') => _ = self.typed.remove(0),
                '-' => self.typed.insert(0, '-'),
                ',' | '.' if !self.typed.contains('.') => self.typed.push('.'),
                '0'..='9' => self.typed.push(letter),
                _ => {}
            }
        }
    }

    /// What the mouse asks for, at these texture coordinates.
    /// A number that the user wrote comes first, and is for the horizontal axis if none was
    /// chosen.
    ///
    /// # Arguments
    ///
    /// * `mouse` - Where it is, in texture coordinates.
    /// * `by_steps` - Whether the result goes step by step.
    pub fn change(&self, mouse: Vec2, by_steps: bool) -> Moved {
        let mouse = mouse * self.size;
        let typed = self.typed.parse::<f32>().ok();
        let typed = typed.map(|it| it.clamp(-LARGEST, LARGEST));
        let step = |value: f32, step: f32| match by_steps {
            true => (value / step).round() * step,
            false => value,
        };
        let mut change = Moved::default();
        let [from, to] = [self.start, mouse].map(|place| place - self.center);
        match self.kind {
            MotionKind::Move => {
                let moved = (mouse - self.start) / self.size;
                let moved = moved.map(|it| step(it, STEPS[0]));
                let moved = typed.map_or(moved, |it| match self.axis {
                    None => Vec2::new(it, 0.0),
                    Some(_) => Vec2::splat(it),
                });
                change.offset = self.limit(moved, Vec2::ZERO);
            }
            MotionKind::Turn => {
                let turned = from.angle_to(to).to_degrees();
                let turned = if turned.is_finite() { turned } else { 0.0 };
                change.angle = typed.unwrap_or(step(turned, STEPS[1])).to_radians();
            }
            MotionKind::Resize => {
                let start = from.length();
                let scale = 1.0 + (to.length() - start) / start.max(1.0);
                let scale = typed.unwrap_or(step(scale, STEPS[2]));
                change.scale = self.limit(Vec2::splat(scale), Vec2::ONE);
            }
        }
        change
    }

    /// Texture coordinates of a point once it is changed.
    ///
    /// # Arguments
    ///
    /// * `change` - What the mouse asks for.
    /// * `uv` - Where the point was before the gesture.
    pub fn apply(&self, change: &Moved, uv: Vec2) -> Vec2 {
        let from_center = (uv * self.size - self.center) * change.scale;
        let turned = Vec2::from_angle(change.angle).rotate(from_center);
        (self.center + turned) / self.size + change.offset
    }

    /// Keeps only the part of a change that is along the chosen axis.
    ///
    /// # Arguments
    ///
    /// * `value` - The whole change.
    /// * `usual` - What means no change, for the other axis.
    fn limit(&self, value: Vec2, usual: Vec2) -> Vec2 {
        match self.axis {
            Some(0) => Vec2::new(value.x, usual.y),
            Some(_) => Vec2::new(usual.x, value.y),
            None => value,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: Vec2 = Vec2::new(200.0, 100.0);
    const CENTER: Vec2 = Vec2::splat(0.5);

    /// On an image of 200 by 100 pixels, from its top left.
    ///
    /// # Arguments
    ///
    /// * `kind` - What the mouse does.
    fn motion(kind: MotionKind) -> Motion {
        Motion::new(kind, SIZE, Vec2::new(0.6, 0.5), CENTER)
    }

    /// Where a point goes.
    ///
    /// # Arguments
    ///
    /// * `motion` - The gesture.
    /// * `mouse` - Where the mouse is, in texture coordinates.
    /// * `by_steps` - Whether the result goes step by step.
    fn moved(motion: &Motion, mouse: [f32; 2], by_steps: bool) -> Vec2 {
        let change = motion.change(mouse.into(), by_steps);
        motion.apply(&change, Vec2::new(0.75, 0.5))
    }

    /// Checks a place, without the errors of rounding.
    ///
    /// # Arguments
    ///
    /// * `found` - The place to check.
    /// * `expected` - What it should be.
    fn assert_near(found: Vec2, expected: [f32; 2]) {
        assert!(found.distance(expected.into()) < 1e-5, "{found}");
    }

    #[test]
    fn points_follow_the_mouse() {
        let mut motion = motion(MotionKind::Move);
        assert_near(moved(&motion, [0.7, 0.7], false), [0.85, 0.7]);
        assert_near(moved(&motion, [0.66, 0.5], true), [0.8125, 0.5]);
        motion.hold(1);
        assert_near(moved(&motion, [0.7, 0.7], false), [0.75, 0.7]);
        motion.write("0.1x-");
        assert_near(moved(&motion, [0.7, 0.7], false), [0.75, 0.4]);
        motion.write("-");
        motion.hold(1);
        assert_near(moved(&motion, [0.7, 0.7], false), [0.85, 0.5]);
    }

    /// A quarter of the width is half of the height here.
    #[test]
    fn points_turn_without_getting_out_of_shape() {
        let mut motion = motion(MotionKind::Turn);
        assert_near(moved(&motion, [0.5, 0.9], false), [0.5, 1.0]);
        motion.write("180");
        assert_near(moved(&motion, [0.0, 0.0], false), [0.25, 0.5]);
        assert_near(
            moved(
                &super::Motion {
                    typed: String::new(),
                    ..motion
                },
                [0.5, 0.5],
                false,
            ),
            [0.75, 0.5],
        );
    }

    #[test]
    fn points_go_away_from_the_center() {
        let mut motion = motion(MotionKind::Resize);
        assert_near(moved(&motion, [0.7, 0.5], false), [1.0, 0.5]);
        assert_near(moved(&motion, [0.654, 0.5], true), [0.875, 0.5]);
        motion.hold(1);
        assert_near(moved(&motion, [0.7, 0.5], false), [0.75, 0.5]);
    }

    #[test]
    fn a_mouse_close_to_the_center_does_not_resize_at_once() {
        for away in [0.0, 0.5, 1.0] {
            let start = CENTER + Vec2::X * away / 16.0;
            let motion = Motion::new(MotionKind::Resize, Vec2::splat(16.0), start, CENTER);
            assert_eq!(motion.change(start, false).scale, Vec2::ONE, "{away}");
        }
    }
}
