//! What the user does with the mouse, the wheel and the keys once an operation started.

use crate::wrap::{self, Wrap};
use editor_api::egui::{
    Event, InputState, Key, MouseWheelUnit, PointerButton, Pos2, Rect, Ui, Vec2, vec2,
};
use glam::{Affine3A, Mat3, Vec3};
use modeling_editor_types::{HeldAxis, StartMotion};
use modeling_types::{Gesture, Limit};
use scene_editor_types::{Projection, Snap, round_to, snap_angle, snap_move};

/// How much slower things go while the user holds Shift.
const PRECISE: f32 = 0.1;
/// How far fingers slide on a trackpad for a notch of a wheel, in points.
const NOTCH: f32 = 40.0;
const AXES: [Vec3; 3] = [Vec3::X, Vec3::Y, Vec3::Z];

/// How the user ends an operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Accept,
    Cancel,
}

pub struct Motion {
    /// In the world.
    center: Vec3,
    start: Pos2,
    /// Where the mouse would be if it really went slower with Shift.
    pointer: Pos2,
    /// How the user moved the mouse in this frame.
    moved: Vec2,
    /// How far the mouse jumped to come back from the other side of the view.
    jumped: Vec2,
    /// How much it turned around the center.
    angle: f32,
    limit: Option<HeldAxis>,
    /// The user holds the middle button, to choose the axis with the mouse.
    is_aiming: bool,
    /// Releasing the button of the mouse accepts, instead of pressing it.
    is_held: bool,
    /// See [`StartMotion::is_straight`].
    is_straight: bool,
    /// Whether the user really moved the mouse, and did not only click.
    has_moved: bool,
    typed: String,
    /// In notches of the wheel.
    scrolled: f32,
    wrap: Wrap,
}

impl Motion {
    /// A movement that starts here.
    ///
    /// # Arguments
    ///
    /// * `center` - The point that things turn and grow around.
    /// * `pointer` - Where the mouse is.
    pub fn new(center: Vec3, pointer: Pos2) -> Self {
        Self {
            center,
            start: pointer,
            pointer,
            moved: Vec2::ZERO,
            jumped: Vec2::ZERO,
            angle: 0.0,
            limit: None,
            is_aiming: false,
            is_held: false,
            is_straight: false,
            has_moved: false,
            typed: String::new(),
            scrolled: 0.0,
            wrap: Wrap::default(),
        }
    }

    /// The same movement, for a handle that the user pressed: it ends when they release it.
    ///
    /// # Arguments
    ///
    /// * `asked` - What the handle does.
    #[must_use]
    pub fn held_by(self, asked: &StartMotion) -> Self {
        Self {
            center: asked.center.unwrap_or(self.center),
            limit: asked.limit,
            is_held: true,
            is_straight: asked.is_straight,
            ..self
        }
    }

    /// The same movement, held to an axis.
    ///
    /// # Arguments
    ///
    /// * `limit` - The axis. `None` to go anywhere.
    #[must_use]
    pub fn held_to(self, limit: Option<HeldAxis>) -> Self {
        Self { limit, ..self }
    }

    /// The axis that the movement is held to.
    pub fn limit(&self) -> Option<HeldAxis> {
        self.limit
    }

    /// The same movement, from where the user pressed the mouse instead of where it is now.
    ///
    /// # Arguments
    ///
    /// * `pressed` - Where they pressed it.
    /// * `projection` - How the view shows the world.
    #[must_use]
    pub fn started_at(mut self, pressed: Pos2, projection: &Projection) -> Self {
        let moved = self.pointer - pressed;
        self.start = pressed;
        self.pointer = pressed;
        self.move_by(moved, projection);
        self
    }

    /// Whether it ends when the user releases the button of the mouse.
    pub fn is_held(&self) -> bool {
        self.is_held
    }

    /// Whether the user only clicked, or did nothing yet.
    pub fn is_click(&self) -> bool {
        let is_still = !self.has_moved || self.pointer == self.start;
        self.is_held && is_still && self.typed.is_empty()
    }

    /// Where the user pressed the mouse.
    pub fn start(&self) -> Pos2 {
        self.start
    }

    /// Forgets how the mouse moved, for the next part of an operation.
    ///
    /// # Arguments
    ///
    /// * `center` - The point that things turn and grow around from now on.
    pub fn restart(&mut self, center: Vec3) {
        *self = Self {
            jumped: self.jumped,
            scrolled: self.scrolled,
            wrap: self.wrap,
            ..Self::new(center, self.pointer)
        };
    }

    /// Reads what happened since the last frame. Returns how the movement ended, if it
    /// did.
    ///
    /// # Arguments
    ///
    /// * `input` - What the user did.
    /// * `projection` - How the view shows the world.
    /// * `axes` - What gives the local axes.
    /// * `is_local` - Whether the first axis that the user holds to is a local one.
    pub fn follow(
        &mut self,
        input: &InputState,
        projection: &Projection,
        axes: &Affine3A,
        is_local: bool,
    ) -> Option<End> {
        let speed = if input.modifiers.shift { PRECISE } else { 1.0 };
        let moved = self.wrap.moved(input);
        self.moved = moved;
        self.jumped += input.pointer.delta() - moved;
        self.move_by(moved * speed, projection);
        self.has_moved |= input.pointer.is_decidedly_dragging();
        self.write(&input.events);
        for event in &input.events {
            match event {
                Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } => {
                    let axis = [Key::X, Key::Y, Key::Z].iter().position(|it| it == key);
                    if let Some(axis) = axis.filter(|_| !modifiers.command) {
                        self.hold(axis, modifiers.shift, is_local);
                    }
                }
                Event::MouseWheel { unit, delta, .. } => {
                    self.scrolled += match unit {
                        MouseWheelUnit::Point => delta.y / NOTCH,
                        _ => delta.y,
                    };
                }
                _ => {}
            }
        }
        self.aim(input, projection, axes, is_local);
        let is_pressed = |key| input.key_pressed(key);
        if input.pointer.secondary_pressed() || is_pressed(Key::Escape) {
            return Some(End::Cancel);
        }
        let is_ended = match self.is_held {
            true => !input.pointer.primary_down(),
            false => input.pointer.primary_pressed(),
        };
        if is_ended && self.is_click() {
            return Some(End::Cancel);
        }
        let mut keys = [Key::Enter, Key::Space].into_iter();
        (is_ended || keys.any(is_pressed)).then_some(End::Accept)
    }

    /// Lets the mouse go on from the other side of the view once it leaves it.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `view` - Where the view is in the window.
    pub fn keep_inside(&mut self, ui: &Ui, view: Rect) {
        self.jumped += self.wrap.keep_inside(ui, view, self.moved);
    }

    /// Where the user sees the mouse.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    pub fn mouse(&self, ui: &Ui) -> Pos2 {
        wrap::mouse(ui.ctx()).unwrap_or(self.pointer)
    }

    /// Moves the pointer, and changes the angle by how much it turned around the center.
    ///
    /// Close to the center, the pointer has no direction, and the angle stays. On the
    /// screen, Y goes down, so the angle has the opposite sign.
    ///
    /// # Arguments
    ///
    /// * `moved` - How much to move it, on the screen. With Shift, it is less than what the
    ///   mouse did.
    /// * `projection` - How the view shows the world.
    fn move_by(&mut self, moved: Vec2, projection: &Projection) {
        let before = self.pointer;
        self.pointer += moved;
        let Some(center) = projection.point(self.center) else {
            return;
        };
        let (from, to) = (before - center, self.pointer - center);
        if from.length() > 1.0 && to.length() > 1.0 {
            let across = from.x * to.y - from.y * to.x;
            self.angle -= across.atan2(from.dot(to));
        }
    }

    /// Holds the movement to the axis that the mouse follows, while the user holds the middle button. With
    /// Shift, it is to the two other axes. The button frees a movement that is already held.
    ///
    /// # Arguments
    ///
    /// * `input` - What the user did.
    /// * `projection` - How the view shows the world.
    /// * `axes` - What gives the local axes.
    /// * `is_local` - Whether the axis is a local one.
    fn aim(
        &mut self,
        input: &InputState,
        projection: &Projection,
        axes: &Affine3A,
        is_local: bool,
    ) {
        if input.pointer.button_pressed(PointerButton::Middle) && !self.is_held {
            self.is_aiming = self.limit.take().is_none();
        }
        if !self.is_aiming {
            return;
        }
        self.is_aiming = input.pointer.middle_down();
        let axis = self.nearest_axis(projection, axes, is_local);
        self.limit = axis.map(|axis| HeldAxis {
            axis,
            is_plane: input.modifiers.shift,
            is_local,
        });
    }

    /// The axis whose line on the screen is the closest to how the mouse moved. `None` if it did not.
    ///
    /// # Arguments
    ///
    /// * `projection` - How the view shows the world.
    /// * `axes` - What gives the local axes.
    /// * `is_local` - Whether the axes are the local ones.
    fn nearest_axis(
        &self,
        projection: &Projection,
        axes: &Affine3A,
        is_local: bool,
    ) -> Option<usize> {
        /// How long the part of each axis that is compared would be if it was seen from the side, in points.
        const LENGTH: f32 = 10.0;
        /// An axis that points at the user has no direction on the screen.
        const SHORTEST: f32 = 0.5;
        let center = projection.point(self.center)?;
        let step = projection.length_at(self.center)? * LENGTH;
        let moved = self.pointer - self.start;
        let along = |axis: usize| {
            let axis = HeldAxis {
                axis,
                is_plane: false,
                is_local,
            };
            let end = self.center + axis.direction(axis.axis, axes) * step;
            let line = projection.point(end)? - center;
            let length = line.length();
            (length > SHORTEST).then(|| (line.dot(moved) / length).abs())
        };
        let seen = (0..3).filter_map(|axis| Some((axis, along(axis)?)));
        let nearest = seen.max_by(|a, b| a.1.total_cmp(&b.1));
        let nearest = nearest.filter(|_| moved.length() > 1.0);
        nearest.map(|(axis, _)| axis)
    }

    /// Holds the movement to an axis. The same one again goes from the first system to
    /// the other one, then to nothing.
    ///
    /// # Arguments
    ///
    /// * `axis` - The axis: X, Y or Z.
    /// * `is_plane` - Whether to hold to the two other axes instead.
    /// * `is_local` - Whether the first system is the local one.
    fn hold(&mut self, axis: usize, is_plane: bool, is_local: bool) {
        let new = HeldAxis {
            axis,
            is_plane,
            is_local,
        };
        self.limit = match self.limit {
            Some(old) if old == new => Some(HeldAxis {
                is_local: !is_local,
                ..new
            }),
            Some(old) if old.axis == axis && old.is_plane == is_plane => None,
            _ => Some(new),
        };
    }

    /// Reads a number, as on a calculator. With some keyboards, digits need Shift: the
    /// key alone is enough here.
    ///
    /// # Arguments
    ///
    /// * `events` - What the user did.
    fn write(&mut self, events: &[Event]) {
        let texts = events.iter().filter_map(|event| match event {
            Event::Text(text) => Some(&**text),
            _ => None,
        });
        let written: String = texts.flat_map(str::chars).filter(is_of_number).collect();
        let keys = events.iter().filter_map(|event| match event {
            Event::Key {
                key, pressed: true, ..
            } => Some(*key),
            _ => None,
        });
        let digits = keys.clone().filter_map(digit);
        let written = match written.is_empty() {
            true => digits.collect(),
            false => written,
        };
        for character in written.chars() {
            match character {
                '-' if self.typed.starts_with('-') => _ = self.typed.remove(0),
                '-' => self.typed.insert(0, '-'),
                '.' | ',' if self.typed.contains('.') => {}
                '.' | ',' => self.typed.push('.'),
                _ => self.typed.push(character),
            }
        }
        for _ in keys.filter(|key| *key == Key::Backspace) {
            self.typed.pop();
        }
    }

    /// What the operation gets, in the world.
    ///
    /// # Arguments
    ///
    /// * `projection` - How the view shows the world.
    /// * `axes` - What gives the local axes.
    /// * `steps` - The steps to follow. `None` to move freely.
    pub fn gesture(
        &self,
        projection: &Projection,
        axes: &Affine3A,
        steps: Option<Snap>,
    ) -> Gesture {
        /// Closer to the center than this, the mouse has no distance to compare: it goes up or to the right.
        const CLOSEST: f32 = 12.0;
        /// How far it then goes for something to be twice as large.
        const DOUBLES: f32 = 100.0;
        let center = projection.point(self.center).unwrap_or(self.start);
        let length = projection.length_at(self.center).unwrap_or(0.0);
        let seen = AXES.map(|axis| projection.direction(axis));
        let of_screen = |line: usize| Vec3::from(seen.map(|axis| axis[line]));
        let in_world = |way: Vec2| (of_screen(0) * way.x - of_screen(1) * way.y) * length;
        let distance = (self.pointer - center).length();
        let distance_before = (self.start - center).length();
        let away = match self.is_straight {
            true => (self.pointer - self.start).dot((self.start - center).normalized()),
            false => distance - distance_before,
        };
        let gesture = Gesture {
            center: self.center,
            start: self.center + in_world(self.start - center),
            moved: in_world(self.pointer - self.start),
            away: away * length,
            scale: match distance_before < CLOSEST {
                true => 1.0 + (self.pointer - self.start).dot(vec2(1.0, -1.0)) / DOUBLES,
                false => distance / distance_before,
            },
            angle: self.angle,
            view: -projection.ray(center).direction.normalize_or(Vec3::NEG_Z),
            limit: self.limit.map(|limit| limit.of(axes)),
            typed: self.typed.parse().ok(),
            scrolled: self.scrolled as i32,
            object: Mat3::IDENTITY,
            is_exact: false,
        };
        match steps {
            Some(steps) => snapped(gesture, steps),
            None => gesture,
        }
    }

    /// The gesture of a mouse that did not move. The number that the user typed and the
    /// turns of the wheel stay.
    ///
    /// # Arguments
    ///
    /// * `projection` - How the view shows the world.
    pub fn still_gesture(&self, projection: &Projection) -> Gesture {
        Gesture {
            moved: Vec3::ZERO,
            away: 0.0,
            scale: 1.0,
            angle: 0.0,
            ..self.gesture(projection, &Affine3A::IDENTITY, None)
        }
    }

    /// The gesture of a movement that never started, whatever the user typed.
    ///
    /// # Arguments
    ///
    /// * `projection` - How the view shows the world.
    pub fn no_gesture(&self, projection: &Projection) -> Gesture {
        Gesture {
            typed: None,
            ..self.still_gesture(projection)
        }
    }

    /// Where the mouse would be if it really went slower while the user holds Shift.
    pub fn pointer(&self) -> Pos2 {
        self.pointer
    }

    /// The same in the view: it comes back from the other side as the mouse does.
    pub fn pointer_in_view(&self) -> Pos2 {
        self.pointer + self.jumped
    }

    /// The number, as it is written.
    pub fn typed(&self) -> &str {
        &self.typed
    }

    /// The lines to draw for the axes that the movement is held to, and which axes they
    /// are.
    ///
    /// # Arguments
    ///
    /// * `axes` - What gives the local axes.
    pub fn held_axes(&self, axes: &Affine3A) -> Vec<(usize, [Vec3; 2])> {
        const FAR: f32 = 1000.0;
        let Some(limit) = self.limit else {
            return Vec::new();
        };
        let held = (0..3).filter(|axis| (*axis == limit.axis) != limit.is_plane);
        let lines = held.map(|axis| {
            let direction = limit.direction(axis, axes) * FAR;
            (axis, [self.center - direction, self.center + direction])
        });
        lines.collect()
    }
}

/// Makes a gesture go step by step. A movement along an axis has steps along this axis.
///
/// # Arguments
///
/// * `gesture` - The gesture.
/// * `steps` - The steps.
fn snapped(gesture: Gesture, steps: Snap) -> Gesture {
    let moved = Gesture {
        typed: None,
        ..gesture
    };
    let moved = moved.offset(None);
    Gesture {
        moved: match gesture.limit {
            Some(Limit::Axis(axis)) => axis * round_to(moved.dot(axis), steps.distance),
            _ => snap_move(moved, Some(steps)),
        },
        away: round_to(gesture.away, steps.distance),
        scale: round_to(gesture.scale, steps.scale),
        angle: snap_angle(gesture.angle, Some(steps)),
        ..gesture
    }
}

/// The same gesture, for a mesh.
///
/// Seen from a mirror, things turn the other way.
///
/// # Arguments
///
/// * `gesture` - The gesture, in the world.
/// * `place` - Where the object of the mesh is.
pub fn in_mesh(gesture: Gesture, place: &Affine3A) -> Gesture {
    let to_mesh = place.inverse();
    let size = to_mesh.matrix3.determinant();
    let direction = |it: Vec3| to_mesh.transform_vector3(it).normalize_or(it);
    let normal = |it: Vec3| (place.matrix3.transpose() * it).normalize_or(it);
    Gesture {
        center: to_mesh.transform_point3(gesture.center),
        start: to_mesh.transform_point3(gesture.start),
        moved: to_mesh.transform_vector3(gesture.moved),
        away: gesture.away * size.abs().cbrt(),
        view: direction(gesture.view),
        angle: gesture.angle * size.signum(),
        limit: gesture.limit.map(|limit| match limit {
            Limit::Axis(axis) => Limit::Axis(direction(axis)),
            Limit::Plane(axis) => Limit::Plane(normal(axis)),
        }),
        object: place.matrix3.into(),
        ..gesture
    }
}

/// Whether a character can be in a number.
///
/// # Arguments
///
/// * `character` - The character.
fn is_of_number(character: &char) -> bool {
    character.is_ascii_digit() || matches!(character, '.' | ',' | '-')
}

/// The digit that a key writes.
///
/// # Arguments
///
/// * `key` - The key.
fn digit(key: Key) -> Option<char> {
    const KEYS: [Key; 10] = [
        Key::Num0,
        Key::Num1,
        Key::Num2,
        Key::Num3,
        Key::Num4,
        Key::Num5,
        Key::Num6,
        Key::Num7,
        Key::Num8,
        Key::Num9,
    ];
    let digit = KEYS.iter().position(|it| *it == key)?;
    char::from_digit(digit as u32, 10)
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_api::egui::{Rect, pos2};
    use editor_api::{Lens, Viewpoint};
    use glam::Quat;

    /// From above the plane of X and Y, where a meter is 100 points.
    fn projection() -> Projection {
        let eye = Viewpoint {
            place: Affine3A::from_translation(Vec3::Z * 10.0),
            lens: Lens::Orthographic {
                height: 4.0,
                far: 100.0,
            },
            near: 0.1,
        };
        Projection::new(
            &eye,
            Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 400.0)),
        )
    }

    fn motion() -> Motion {
        Motion::new(Vec3::ZERO, pos2(300.0, 200.0))
    }

    /// Checks that two points are at the same place, or almost.
    ///
    /// # Arguments
    ///
    /// * `a` - A point.
    /// * `b` - The other one.
    fn assert_near(a: Vec3, b: Vec3) {
        assert!(a.distance(b) < 1e-4, "{a} is not {b}");
    }

    #[test]
    fn the_mouse_chooses_the_nearest_axis() {
        let (mut motion, projection) = (motion(), projection());
        let place = Affine3A::from_quat(Quat::from_rotation_z(1.0));
        assert_eq!(motion.nearest_axis(&projection, &place, false), None);
        motion.move_by(vec2(-80.0, -50.0), &projection);
        assert_eq!(motion.nearest_axis(&projection, &place, false), Some(0));
        assert_eq!(motion.nearest_axis(&projection, &place, true), Some(1));
        motion.move_by(vec2(70.0, -10.0), &projection);
        assert_eq!(motion.nearest_axis(&projection, &place, false), Some(1));
    }

    /// Away from the middle of the view, an axis that goes to the user has a direction on the screen.
    #[test]
    fn the_nearest_axis_is_the_one_that_is_seen() {
        let eye = Viewpoint {
            place: Affine3A::from_translation(Vec3::Z * 10.0),
            lens: Lens::Perspective { field_of_view: 1.5 },
            near: 0.1,
        };
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 400.0));
        let projection = Projection::new(&eye, area);
        let mut motion = Motion::new(Vec3::new(4.0, 4.0, 0.0), pos2(300.0, 100.0));
        motion.move_by(vec2(50.0, -50.0), &projection);
        let axis = motion.nearest_axis(&projection, &Affine3A::IDENTITY, false);
        assert_eq!(axis, Some(2));
    }

    #[test]
    fn the_mouse_moves_turns_and_grows() {
        let (mut motion, projection) = (motion(), projection());
        motion.move_by(vec2(-100.0, -200.0), &projection);
        let gesture = motion.gesture(&projection, &Affine3A::IDENTITY, None);
        assert_near(gesture.moved, Vec3::new(-1.0, 2.0, 0.0));
        assert_near(gesture.view, Vec3::Z);
        assert!((gesture.away - 1.0).abs() < 1e-4);
        assert!((gesture.scale - 2.0).abs() < 1e-4);
        assert!((gesture.angle - std::f32::consts::FRAC_PI_2).abs() < 1e-4);
    }

    #[test]
    fn an_axis_is_of_the_world_then_of_the_object() {
        let (mut motion, projection) = (motion(), projection());
        let object = Affine3A::from_quat(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2));
        let limit = |motion: &Motion| motion.gesture(&projection, &object, None).limit;
        let limits: Vec<_> = (0..3)
            .map(|_| {
                motion.hold(0, false, false);
                limit(&motion)
            })
            .collect();
        assert_eq!(limits[0], Some(Limit::Axis(Vec3::X)));
        let Some(Limit::Axis(local)) = limits[1] else {
            panic!("{:?}", limits[1]);
        };
        assert_near(local, Vec3::Y);
        assert_eq!(limits[2], None);
        motion.hold(2, true, false);
        assert_eq!(limit(&motion), Some(Limit::Plane(Vec3::Z)));
        assert_eq!(motion.held_axes(&object).len(), 2);
    }

    /// On a French keyboard, the key of the 5 writes "(" without Shift.
    #[test]
    fn a_number_is_written_with_any_keyboard() {
        let text = |text: &str| Event::Text(text.to_owned());
        let key = |key| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        };
        let mut motion = motion();
        motion.write(&[key(Key::Num1), text("1")]);
        motion.write(&[text(",")]);
        motion.write(&[key(Key::Num5), text("(")]);
        motion.write(&[key(Key::Num7), text("7")]);
        motion.write(&[text("-")]);
        motion.write(&[key(Key::Backspace)]);
        let gesture = motion.gesture(&projection(), &Affine3A::IDENTITY, None);
        assert_eq!(gesture.typed, Some(-1.5));
    }

    #[test]
    fn steps_are_along_the_axis() {
        let (mut motion, projection) = (motion(), projection());
        motion.move_by(vec2(130.0, 60.0), &projection);
        let steps = Snap {
            distance: 0.5,
            angle: 15.0,
            scale: 0.1,
        };
        let moved = |motion: &Motion| {
            let object = Affine3A::from_quat(Quat::from_rotation_z(0.5));
            motion.gesture(&projection, &object, Some(steps)).moved
        };
        assert_near(moved(&motion), Vec3::new(1.5, -0.5, 0.0));
        motion.hold(0, false, true);
        assert!((moved(&motion).length() - 1.0).abs() < 1e-4);
    }

    #[test]
    fn a_mesh_sees_the_gesture_from_its_object() {
        let rotation = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        let place = Affine3A::from_scale_rotation_translation(Vec3::splat(2.0), rotation, Vec3::X);
        let gesture = Gesture {
            center: Vec3::X,
            moved: Vec3::Y * 4.0,
            away: 4.0,
            limit: Some(Limit::Plane(Vec3::Y)),
            ..Gesture::default()
        };
        let gesture = in_mesh(gesture, &place);
        assert_near(gesture.center, Vec3::ZERO);
        assert_near(gesture.moved, Vec3::X * 2.0);
        assert!((gesture.away - 2.0).abs() < 1e-4);
        let Some(Limit::Plane(normal)) = gesture.limit else {
            panic!("the limit is lost");
        };
        assert_near(normal, Vec3::X);
    }

    /// Stretched and turned, so that no axis of the object is one of the world.
    fn stretched() -> Affine3A {
        let turn = Quat::from_euler(glam::EulerRot::XYZ, 0.4, 0.7, -0.3);
        Affine3A::from_scale_rotation_translation(Vec3::new(4.0, 1.0, 0.5), turn, Vec3::X)
    }

    /// Checks that a gesture does the same in the mesh of an object as in the world.
    ///
    /// # Arguments
    ///
    /// * `gesture` - The gesture, in the world.
    /// * `change` - Where a gesture takes a direction.
    fn assert_same(gesture: Gesture, change: impl Fn(&Gesture, Vec3) -> Vec3) {
        let place = stretched();
        let inside = in_mesh(gesture, &place);
        for direction in AXES {
            let expected = change(&gesture, place.transform_vector3(direction));
            let found = place.transform_vector3(change(&inside, direction));
            assert_near(found, expected);
        }
    }

    #[test]
    fn a_stretched_object_does_not_change_what_a_gesture_does() {
        let view = Vec3::new(0.3, 0.5, 0.8).normalize();
        let limits = AXES.map(|axis| [Limit::Axis(axis), Limit::Plane(axis)]);
        for limit in limits.into_iter().flatten().map(Some).chain([None]) {
            let gesture = Gesture {
                moved: Vec3::new(1.0, 2.0, 0.5).reject_from_normalized(view),
                scale: 1.5,
                view,
                limit,
                ..Gesture::default()
            };
            assert_same(gesture, |gesture, _| gesture.offset(None));
            assert_same(gesture, |gesture, direction| gesture.factors() * direction);
        }
    }

    /// In the mesh, some of these axes go away from the user although they are seen coming.
    #[test]
    fn a_stretched_object_turns_the_way_the_mouse_does() {
        let views = [Vec3::new(-0.3, 0.5, 0.8), Vec3::new(0.8, -0.1, 0.6)];
        let limits = AXES.map(|axis| [Limit::Axis(axis), Limit::Plane(axis)]);
        let limits = limits.into_iter().flatten().map(Some).chain([None]);
        for limit in limits {
            for view in views {
                let gesture = Gesture {
                    angle: 0.5,
                    view: view.normalize(),
                    limit,
                    ..Gesture::default()
                };
                assert_same(gesture, |gesture, direction| {
                    let (axis, angle) = gesture.turn();
                    let seen = (gesture.object * axis).normalize();
                    let turn = Quat::from_axis_angle(seen, angle);
                    gesture.object.inverse() * (turn * (gesture.object * direction))
                });
            }
        }
    }
}
