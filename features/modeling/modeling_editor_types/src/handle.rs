use crate::{HeldAxis, MeshToolContext, Sketch, StartMotion, ToolStep};
use editor_api::egui::{Color32, Pos2, Ui};
use editor_api::ui_kit::view;
use engine_api::ecs::Resource;
use glam::Vec3;
use scene_editor_types::{Projection, ToolContext, distance_to_line};
use std::f32::consts::TAU;

/// Something that the user can press to start an operation. Places are in the world.
pub struct Handle {
    pub shape: Shape,
    pub color: Color32,
    pub motion: StartMotion,
}

/// What a handle looks like.
pub enum Shape {
    Path(Vec<Vec3>),
    Arrow([Vec3; 2]),
    /// A line with a square at its end.
    Lever([Vec3; 2]),
    /// A line with a round button at its end, that adds something.
    Stem {
        ends: [Vec3; 2],
        /// Of the button, in points of the screen.
        radius: f32,
    },
    /// A flat shape without hollows.
    Area(Vec<Vec3>),
    Dot(Vec3),
    Square(Vec3),
}

/// The color of an axis.
///
/// # Arguments
///
/// * `axis` - The number of the axis.
pub fn color_of(axis: usize) -> Color32 {
    view::AXES[axis]
}

/// A movement that is held to an axis.
///
/// # Arguments
///
/// * `axis` - The number of the axis.
/// * `is_local` - Whether it is one of the object, instead of the world.
pub fn along(axis: usize, is_local: bool) -> HeldAxis {
    HeldAxis {
        axis,
        is_plane: false,
        is_local,
    }
}

/// The side that the user sees of a circle, or all of it. Each part goes from point to point.
///
/// # Arguments
///
/// * `center` - Its center.
/// * `around` - The direction out of the circle, of length 1.
/// * `radius` - Its radius.
/// * `eye` - Towards the user. `None` for the whole circle.
pub fn ring(center: Vec3, around: Vec3, radius: f32, eye: Option<Vec3>) -> Vec<Vec3> {
    const STEPS: usize = 64;
    let (right, up) = around.any_orthonormal_pair();
    let first = eye.and_then(|eye| around.cross(eye).try_normalize());
    let turn = if first.is_some() { TAU / 2.0 } else { TAU };
    let right = first.unwrap_or(right);
    let up = first.map_or(up, |first| around.cross(first));
    let up = if eye.is_some_and(|eye| up.dot(eye) < 0.0) {
        -up
    } else {
        up
    };
    let point = |step: usize| {
        let (sine, cosine) = (step as f32 / STEPS as f32 * turn).sin_cos();
        center + (right * cosine + up * sine) * radius
    };
    (0..=STEPS).map(point).collect()
}

/// Whether the view shows the handles of the tools. It is in the session once the user chose it.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
#[resource(id = "modeling.shown_handles")]
pub struct ShownHandles(pub bool);

/// Shows handles, and starts the operation of the one that the user presses.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - Where the user works.
/// * `handles` - The handles. The last ones are in front.
pub fn use_handles(ui: &Ui, ctx: &mut MeshToolContext, handles: &[Handle]) -> ToolStep {
    if ctx
        .tool
        .session
        .get::<ShownHandles>()
        .is_some_and(|it| !it.0)
    {
        return ToolStep::Waits;
    }
    let pointer = ctx.tool.view.hover_pos();
    let under = pointer.and_then(|pointer| under(handles, ctx.tool.projection, pointer));
    for (index, handle) in handles.iter().enumerate() {
        let is_lit = under == Some(index);
        handle.show(&Sketch::new(ui, ctx.tool, handle.color_when(is_lit)));
    }
    let pressed = ctx.press(ui, false);
    let pressed = pressed.and_then(|place| self::under(handles, ctx.tool.projection, place));
    match pressed {
        Some(index) => {
            ctx.tool.session.insert(handles[index].motion);
            ToolStep::Done
        }
        None => ToolStep::Waits,
    }
}

/// The number of the handle that is under the mouse.
///
/// # Arguments
///
/// * `handles` - The handles.
/// * `projection` - How the view shows the world.
/// * `pointer` - Where the mouse is.
fn under(handles: &[Handle], projection: &Projection, pointer: Pos2) -> Option<usize> {
    const REACH: f32 = 7.0;
    let distances = handles.iter().map(|it| it.distance(projection, pointer));
    let near = distances.enumerate();
    let near = near.filter(|(_, distance)| *distance <= REACH);
    let closest = near.rev().min_by(|(_, a), (_, b)| a.total_cmp(b));
    closest.map(|(index, _)| index)
}

impl Handle {
    /// Whether the user can tell the handle from the point that does not move: a size compares how far
    /// the mouse is from both.
    ///
    /// # Arguments
    ///
    /// * `projection` - How the view shows the world.
    pub fn is_apart(&self, projection: &Projection) -> bool {
        const CLOSEST: f32 = 16.0;
        let center = self
            .motion
            .center
            .and_then(|center| projection.point(center));
        center.is_some_and(|center| self.distance(projection, center) >= CLOSEST)
    }

    /// Its color once the mouse may be over it.
    ///
    /// # Arguments
    ///
    /// * `is_lit` - Whether the mouse is over it.
    pub fn color_when(&self, is_lit: bool) -> Color32 {
        match self.color {
            color if !is_lit => color,
            Sketch::STILL => Sketch::DRAWN,
            color => color.lerp_to_gamma(Color32::WHITE, 0.6),
        }
    }

    /// A place where the user can press it, in the world.
    pub fn grip(&self) -> Vec3 {
        match &self.shape {
            Shape::Path(points) => points[points.len() / 8],
            Shape::Arrow([start, end]) => start.lerp(*end, 0.8),
            Shape::Lever([_, end]) | Shape::Stem { ends: [_, end], .. } => *end,
            Shape::Area(corners) => corners.iter().sum::<Vec3>() / corners.len() as f32,
            Shape::Dot(place) | Shape::Square(place) => *place,
        }
    }

    /// Draws it.
    ///
    /// # Arguments
    ///
    /// * `sketch` - What draws, with the color of the handle.
    pub fn show(&self, sketch: &Sketch) {
        match &self.shape {
            Shape::Path(points) => sketch.path(points),
            Shape::Arrow(ends) => sketch.arrow(*ends),
            Shape::Lever(ends) => sketch.lever(*ends),
            Shape::Stem { ends, radius } => sketch.stem(*ends, *radius),
            Shape::Area(corners) => sketch.area(corners),
            Shape::Dot(place) => sketch.dot(*place, 4.5),
            Shape::Square(place) => sketch.square(*place, 4.5),
        }
    }

    /// How far it is from the mouse, on the screen. All arrows start from the same point, so this point is not
    /// one where they are held.
    ///
    /// # Arguments
    ///
    /// * `projection` - How the view shows the world.
    /// * `pointer` - Where the mouse is.
    fn distance(&self, projection: &Projection, pointer: Pos2) -> f32 {
        const APART: f32 = 0.1;
        let to_line = |ends: &[Vec3]| {
            let ends = projection.line([ends[0], ends[1]]);
            ends.map_or(f32::INFINITY, |ends| distance_to_line(pointer, ends))
        };
        let to_path =
            |points: &[Vec3]| points.windows(2).map(to_line).fold(f32::INFINITY, f32::min);
        match &self.shape {
            Shape::Path(points) => to_path(points),
            Shape::Arrow([start, end]) | Shape::Lever([start, end]) => {
                to_path(&[start.lerp(*end, APART), *end])
            }
            Shape::Stem {
                ends: [start, end],
                radius,
            } => {
                let button = (to_line(&[*end, *end]) - radius).max(0.0);
                button.min(to_path(&[start.lerp(*end, APART), *end]))
            }
            Shape::Area(corners) => {
                let middle = self.grip();
                to_path(corners).min(to_line(&[middle, middle]))
            }
            Shape::Dot(place) | Shape::Square(place) => to_line(&[*place, *place]),
        }
    }
}

/// The length in the world of a length on the screen, where something is. `None` behind the user.
///
/// # Arguments
///
/// * `ctx` - Where the user works.
/// * `place` - Where it is.
/// * `points` - The length on the screen.
pub fn on_screen(ctx: &ToolContext, place: Vec3, points: f32) -> Option<f32> {
    Some(ctx.projection.length_at(place)? * points)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ring_shows_the_side_of_the_user() {
        let half = ring(Vec3::ONE, Vec3::Y, 2.0, Some(Vec3::Z));
        assert!(half.iter().all(|point| point.z > 1.0 - 1e-4));
        let far = |point: &Vec3| (point.distance(Vec3::ONE) - 2.0).abs() < 1e-4 && point.y == 1.0;
        assert!(half.iter().all(far));
        let whole = ring(Vec3::ZERO, Vec3::Z, 1.0, None);
        assert!(whole[0].distance(whole[whole.len() - 1]) < 1e-4);
        let seen_from_above = ring(Vec3::ZERO, Vec3::Y, 1.0, Some(Vec3::Y));
        assert!(seen_from_above[0].distance(seen_from_above[64]) < 1e-4);
    }
}
