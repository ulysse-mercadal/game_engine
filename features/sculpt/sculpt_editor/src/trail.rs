use glam::Vec2;
use paint_types::BrushPath;

/// How the mouse tells where the brush touches the surface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Method {
    /// Always as far from each other, however fast the mouse goes.
    #[default]
    Spaced,
    /// Each time that the mouse moves.
    Dots,
    /// Once, where the mouse is when the button goes up.
    Dragged,
    /// Again and again while the button is down, even if the mouse does not move.
    Airbrush,
    /// Once, where the button went down. The mouse then changes its size.
    Anchored,
    /// Along a line between where the button went down and where it goes up.
    Line,
}

/// What the user chose for the way of a brush.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrailSettings {
    pub method: Method,
    /// Between two times that the airbrush touches the surface, in seconds.
    pub rate: f32,
    /// How far from its way the brush can go, in radiuses.
    pub jitter: f32,
    /// Whether the brush follows the mouse from behind, for the line to be smooth.
    pub is_steady: bool,
    /// How far behind it is, in points.
    pub delay: f32,
    /// How much it resists when the mouse turns, from 0 to 1.
    pub resistance: f32,
    /// The part of each dash where the brush touches the surface, from 0 to 1.
    pub dash_share: f32,
    /// How many times the brush could touch the surface in each dash.
    pub dash_length: u32,
    /// Whether the brush touches the surface less often when the user pushes the pen softly.
    pub is_pen_spacing: bool,
}

impl Default for TrailSettings {
    fn default() -> Self {
        Self {
            method: Method::Spaced,
            rate: 0.1,
            jitter: 0.0,
            is_steady: false,
            delay: 75.0,
            resistance: 0.9,
            dash_share: 1.0,
            dash_length: 20,
            is_pen_spacing: false,
        }
    }
}

impl Method {
    /// Whether the brush touches the surface once, and starts again each time that the mouse moves.
    pub fn is_single(self) -> bool {
        matches!(self, Self::Dragged | Self::Anchored)
    }

    /// Whether the user chooses how far from each other the brush touches the surface.
    pub fn is_spaced(self) -> bool {
        matches!(self, Self::Spaced | Self::Line)
    }

    /// Whether the brush draws what the mouse does.
    pub fn is_drawn(self) -> bool {
        matches!(self, Self::Spaced | Self::Dots | Self::Airbrush)
    }
}

/// What can change while a brush moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Push {
    /// The size of the brush on the screen, in points.
    pub radius: f32,
    /// How hard the user pushes the pen, from 0 to 1.
    pub pressure: f32,
}

/// Where a brush touches the surface, on the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    pub place: Vec2,
    /// See [`Push::pressure`].
    pub pressure: f32,
}

/// Where a brush touches the surface while the mouse moves, on the screen.
#[derive(Clone, Debug)]
pub struct Trail {
    settings: TrailSettings,
    /// Between two times that it touches the surface, as a part of its width.
    spacing: f32,
    /// The last one.
    push: Push,
    path: BrushPath,
    /// Where the brush is, that is not where the mouse is if it is steady. `None` until the button is down.
    brush: Option<Vec2>,
    /// How many times it could touch the surface until now.
    count: u32,
    /// Since the last time that the airbrush touched the surface, in seconds.
    waited: f32,
}

impl Trail {
    /// Nothing is touched yet.
    ///
    /// # Arguments
    ///
    /// * `settings` - What the user chose.
    /// * `spacing` - Between two times that it touches the surface, as a part of its width.
    /// * `push` - How the user holds the brush first.
    pub fn new(settings: TrailSettings, spacing: f32, push: Push) -> Self {
        Self {
            settings,
            spacing,
            push,
            path: BrushPath::default(),
            brush: None,
            count: 0,
            waited: 0.0,
        }
    }

    /// Where the brush is.
    pub fn brush(&self) -> Option<Vec2> {
        self.brush
    }

    /// Follows the mouse. Returns where the brush touches the surface.
    ///
    /// # Arguments
    ///
    /// * `mouse` - Where the mouse is.
    /// * `push` - How the user holds the brush there.
    pub fn go_to(&mut self, mouse: Vec2, push: Push) -> Vec<Touch> {
        let last = self.brush;
        let brush = last.map_or(mouse, |last| self.steady(last, mouse));
        let method = self.settings.method;
        if method == Method::Line {
            self.brush = last.or(Some(mouse));
            return Vec::new();
        }
        self.brush = Some(brush);
        let old = std::mem::replace(&mut self.push, push);
        let places = match method {
            Method::Spaced => self.path_to(last.unwrap_or(brush), brush, old.pressure),
            Method::Dots if last != Some(brush) => vec![self.at(brush)],
            Method::Airbrush if last.is_none() => vec![self.at(brush)],
            _ => Vec::new(),
        };
        self.touched(places)
    }

    /// Lets time go while the button is down. Returns where the brush touches the surface.
    ///
    /// # Arguments
    ///
    /// * `seconds` - How long.
    pub fn wait(&mut self, seconds: f32) -> Vec<Touch> {
        let Some(brush) = self.brush.filter(|_| self.is_airbrush()) else {
            return Vec::new();
        };
        self.waited += seconds;
        let count = (self.waited / self.settings.rate) as usize;
        self.waited -= count as f32 * self.settings.rate;
        self.touched(vec![self.at(brush); count])
    }

    /// Whether the brush touches the surface again without a move of the mouse.
    pub fn is_airbrush(&self) -> bool {
        self.settings.method == Method::Airbrush
    }

    /// Whether the brush waits for the button to go up to draw a line.
    pub fn is_line(&self) -> bool {
        self.settings.method == Method::Line
    }

    /// The button goes up. Returns where the brush still touches the surface. A line is as strong everywhere, however hard
    /// the user pushed the pen.
    ///
    /// # Arguments
    ///
    /// * `mouse` - Where the mouse is.
    pub fn end(&mut self, mouse: Vec2) -> Vec<Touch> {
        let Some(start) = self.brush.filter(|_| self.is_line()) else {
            return Vec::new();
        };
        self.push.pressure = 1.0;
        let mut places = self.path_to(start, start, 1.0);
        places.extend(self.path_to(start, mouse, 1.0));
        self.touched(places)
    }

    /// The brush at a place, as the user holds it now.
    ///
    /// # Arguments
    ///
    /// * `place` - The place.
    fn at(&self, place: Vec2) -> Touch {
        Touch {
            place,
            pressure: self.push.pressure,
        }
    }

    /// The places until another one, always as far from each other. The pressure changes along the way.
    ///
    /// # Arguments
    ///
    /// * `from` - Where the brush was.
    /// * `to` - Where it goes.
    /// * `pressure` - How hard the user pushed the pen where it was.
    fn path_to(&mut self, from: Vec2, to: Vec2, pressure: f32) -> Vec<Touch> {
        let Push {
            radius,
            pressure: new,
        } = self.push;
        let factor = match self.settings.is_pen_spacing {
            true => 2.0 - new,
            false => 1.0,
        };
        let length = from.distance(to).max(f32::MIN_POSITIVE);
        let marks = self.path.go_to(to, radius * 2.0 * self.spacing * factor);
        let touches = marks.into_iter().map(|mark| {
            let share = if from == to {
                1.0
            } else {
                from.distance(mark.center) / length
            };
            Touch {
                place: mark.center,
                pressure: pressure + (new - pressure) * share.min(1.0),
            }
        });
        touches.collect()
    }

    /// Where the brush goes when the mouse moves.
    ///
    /// # Arguments
    ///
    /// * `last` - Where it was.
    /// * `mouse` - Where the mouse is.
    fn steady(&self, last: Vec2, mouse: Vec2) -> Vec2 {
        let settings = &self.settings;
        if !settings.is_steady || !settings.method.is_drawn() {
            return mouse;
        }
        match last.distance(mouse) < settings.delay {
            true => last,
            false => mouse.lerp(last, settings.resistance),
        }
    }

    /// Leaves out what is between two dashes, and moves the others out of the way as much as the user wants.
    ///
    /// # Arguments
    ///
    /// * `places` - Where the brush could touch the surface.
    fn touched(&mut self, places: Vec<Touch>) -> Vec<Touch> {
        let settings = self.settings;
        let length = settings.dash_length.max(1);
        let mut touched = Vec::new();
        for mut touch in places {
            let index = self.count;
            self.count += 1;
            if ((index % length) as f32) < settings.dash_share * length as f32 {
                touch.place += scattered(index) * settings.jitter * self.push.radius;
                touched.push(touch);
            }
        }
        touched
    }
}

/// A place of a disc of size 1 for each number. They look random, and fill the disc evenly.
///
/// # Arguments
///
/// * `index` - The number.
fn scattered(index: u32) -> Vec2 {
    /// The angle and the share of the area between two numbers, that never come back to the same place.
    const STEPS: [f64; 2] = [0.754_877_666, 0.569_840_291];
    let [angle, area] = STEPS.map(|step| (0.5 + f64::from(index) * step).fract() as f32);
    Vec2::from_angle(angle * std::f32::consts::TAU) * area.sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A brush of 10 points.
    ///
    /// # Arguments
    ///
    /// * `pressure` - How hard the user pushes the pen.
    fn push(pressure: f32) -> Push {
        Push {
            radius: 10.0,
            pressure,
        }
    }

    /// Where a brush touches the surface.
    ///
    /// # Arguments
    ///
    /// * `touches` - Each time that it does.
    fn places(touches: Vec<Touch>) -> Vec<Vec2> {
        touches.into_iter().map(|touch| touch.place).collect()
    }

    /// How far along X a brush of 10 points touches the surface, with 4 points between two times.
    ///
    /// # Arguments
    ///
    /// * `settings` - What the user chose.
    /// * `mouse` - Where the mouse goes.
    fn touched(settings: TrailSettings, mouse: &[f32]) -> Vec<f32> {
        let mut trail = Trail::new(settings, 0.2, push(1.0));
        let places = mouse.iter().map(|x| Vec2::X * *x);
        let mut touched: Vec<_> = places.flat_map(|it| trail.go_to(it, push(1.0))).collect();
        let end = Vec2::X * mouse.last().copied().unwrap_or_default();
        touched.extend(trail.end(end));
        touched.iter().map(|touch| touch.place.x).collect()
    }

    /// The usual settings with another method.
    ///
    /// # Arguments
    ///
    /// * `method` - The method.
    fn with(method: Method) -> TrailSettings {
        TrailSettings {
            method,
            ..TrailSettings::default()
        }
    }

    #[test]
    fn each_method_reads_the_mouse_in_its_own_way() {
        let mouse = [0.0, 1.0, 1.0, 9.0];
        assert_eq!(touched(with(Method::Spaced), &mouse), [0.0, 4.0, 8.0]);
        assert_eq!(touched(with(Method::Dots), &mouse), [0.0, 1.0, 9.0]);
        assert_eq!(touched(with(Method::Airbrush), &mouse), [0.0]);
        assert_eq!(touched(with(Method::Line), &mouse), [0.0, 4.0, 8.0]);
        assert!(touched(with(Method::Anchored), &mouse).is_empty());
    }

    #[test]
    fn a_line_ignores_what_the_mouse_did_on_the_way() {
        let mut trail = Trail::new(with(Method::Line), 0.2, push(1.0));
        for place in [Vec2::ZERO, Vec2::Y * 50.0, Vec2::X * 8.0] {
            assert!(trail.go_to(place, push(1.0)).is_empty());
        }
        let line = places(trail.end(Vec2::X * 8.0));
        assert_eq!(line, [Vec2::ZERO, Vec2::X * 4.0, Vec2::X * 8.0]);
    }

    #[test]
    fn an_airbrush_goes_on_while_the_mouse_waits() {
        let mut trail = Trail::new(with(Method::Airbrush), 0.2, push(1.0));
        trail.go_to(Vec2::X, push(1.0));
        assert!(trail.wait(0.06).is_empty());
        assert_eq!(places(trail.wait(0.06)), [Vec2::X]);
        assert_eq!(places(trail.wait(0.2)), [Vec2::X; 2]);
        let mut other = Trail::new(with(Method::Spaced), 0.2, push(1.0));
        other.go_to(Vec2::X, push(1.0));
        assert!(other.wait(9.0).is_empty());
    }

    #[test]
    fn dashes_leave_holes() {
        let settings = TrailSettings {
            dash_share: 0.5,
            dash_length: 4,
            ..with(Method::Dots)
        };
        let mouse: Vec<_> = (0..8u8).map(f32::from).collect();
        assert_eq!(touched(settings, &mouse), [0.0, 1.0, 4.0, 5.0]);
    }

    #[test]
    fn a_steady_brush_stays_behind_the_mouse() {
        let settings = TrailSettings {
            is_steady: true,
            delay: 5.0,
            resistance: 0.5,
            ..with(Method::Dots)
        };
        assert_eq!(touched(settings, &[0.0, 4.0, 8.0, 8.5]), [0.0, 4.0]);
    }

    #[test]
    fn jitter_stays_in_its_circle_and_goes_everywhere() {
        let all: Vec<_> = (0..400).map(scattered).collect();
        assert!(all.iter().all(|place| place.length() <= 1.0));
        let middle = all.iter().sum::<Vec2>() / all.len() as f32;
        assert!(middle.length() < 0.05, "{middle}");
        let inside = all.iter().filter(|place| place.length() < 0.5).count();
        assert!((80..120).contains(&inside), "{inside}");
    }

    #[test]
    fn a_soft_pen_touches_the_surface_less_often() {
        let settings = TrailSettings {
            is_pen_spacing: true,
            ..with(Method::Spaced)
        };
        let count = |pressure: f32| {
            let mut trail = Trail::new(settings, 0.2, push(1.0));
            trail.go_to(Vec2::ZERO, push(pressure));
            trail.go_to(Vec2::X * 40.0, push(pressure)).len()
        };
        assert_eq!([count(1.0), count(0.0)], [10, 5]);
    }

    #[test]
    fn the_pressure_changes_along_the_way() {
        let mut trail = Trail::new(with(Method::Spaced), 0.2, push(1.0));
        trail.go_to(Vec2::ZERO, push(1.0));
        let touches = trail.go_to(Vec2::X * 8.0, push(0.0));
        let pressures: Vec<_> = touches.iter().map(|touch| touch.pressure).collect();
        assert_eq!(pressures, [0.5, 0.0]);
    }

    #[test]
    fn a_brush_that_looks_smaller_touches_the_surface_more_often() {
        let mut trail = Trail::new(with(Method::Spaced), 0.2, push(1.0));
        trail.go_to(Vec2::ZERO, push(1.0));
        let small = Push {
            radius: 5.0,
            pressure: 1.0,
        };
        trail.go_to(Vec2::X * 40.0, push(1.0));
        let count = trail.go_to(Vec2::X * 60.0, small).len();
        assert_eq!(count, 10);
    }
}
