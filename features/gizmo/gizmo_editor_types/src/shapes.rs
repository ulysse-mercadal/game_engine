//! What the handles look like, and where they can be held.

use crate::gizmo::{Gizmo, GizmoKind, Handle, LENGTH, closest_on_line, perpendicular};
use editor_api::egui::{Color32, Painter, Pos2, Shape, Stroke, Vec2, vec2};
use editor_api::ui_kit::view;
use glam::Vec3;
use scene_editor_types::Projection;
use std::f32::consts::TAU;

/// How close the mouse has to be, in points.
const REACH: f32 = 7.0;
const RING: f32 = 96.0;
const HEAD: f32 = 14.0;
/// Middle and half of the side of a plane.
const PLANE: (f32, f32) = (34.0, 9.0);
/// Planes seen from the side cannot be used either. As the sine of an angle.
const FLATTEST_PLANE: f32 = 0.12;
const SQUARE: f32 = 9.0;
/// Axes that go almost straight to the eye cannot be used.
const SHORTEST: f32 = 12.0;

/// A handle on the screen.
pub struct Drawn {
    pub kind: GizmoKind,
    pub handle: Handle,
    pub outline: Outline,
}

pub enum Outline {
    /// Ends with the shape of the tool.
    Line([Pos2; 2]),
    /// Turns in the positive direction around its axis.
    Ring(Vec<[Pos2; 2]>),
    Area(Vec<Pos2>),
}

/// The handles that do something, the ones to hold first at the end. A move has upright planes
/// only: the ground is easier to follow with two arrows.
///
/// # Arguments
///
/// * `kind` - What they do.
/// * `gizmo` - The gizmo.
/// * `projection` - Where things are on the screen.
pub fn handles(kind: GizmoKind, gizmo: &Gizmo, projection: &Projection) -> Vec<Drawn> {
    let ends = [0.0, LENGTH];
    let axes = || (0..3).filter_map(|axis| line(kind, gizmo, projection, axis, ends));
    let middle = projection.point(gizmo.center);
    match kind {
        GizmoKind::Move => {
            let planes = [0, 2].into_iter();
            let planes = planes.filter_map(|axis| plane(gizmo, projection, axis));
            planes.chain(axes()).collect()
        }
        GizmoKind::Turn => {
            let rings = (0..3).map(|axis| ring(gizmo, projection, Handle::Axis(axis), RING));
            let all = ring(gizmo, projection, Handle::All, LENGTH);
            std::iter::once(all).chain(rings).collect()
        }
        GizmoKind::Scale => axes().chain(middle.map(square)).collect(),
    }
}

/// The handles that move, turn and resize at once, the ones to hold first at the end.
///
/// # Arguments
///
/// * `gizmo` - The gizmo.
/// * `projection` - Where things are on the screen.
pub fn all_handles(gizmo: &Gizmo, projection: &Projection) -> Vec<Drawn> {
    const AROUND: f32 = 122.0;
    const INNER_RING: f32 = 74.0;
    const ARROW: [f32; 2] = [82.0, LENGTH];
    const SIZE: [f32; 2] = [0.0, 56.0];
    let line =
        |kind, ends| (0..3).filter_map(move |axis| line(kind, gizmo, projection, axis, ends));
    let around = ring(gizmo, projection, Handle::All, AROUND);
    let rings = (0..3).map(|axis| ring(gizmo, projection, Handle::Axis(axis), INNER_RING));
    let middle = projection.point(gizmo.center).map(square);
    let all = [around].into_iter().chain(rings);
    let all = all.chain(line(GizmoKind::Scale, SIZE));
    all.chain(line(GizmoKind::Move, ARROW))
        .chain(middle)
        .collect()
}

/// The handle that follows an axis. `None` if it goes straight to the eye.
///
/// # Arguments
///
/// * `kind` - What it does.
/// * `gizmo` - The gizmo.
/// * `projection` - Where things are on the screen.
/// * `axis` - The number of the axis.
/// * `ends` - How far its start and its end are from the center, in points of the screen.
fn line(
    kind: GizmoKind,
    gizmo: &Gizmo,
    projection: &Projection,
    axis: usize,
    ends: [f32; 2],
) -> Option<Drawn> {
    let ends = projection.line(ends.map(|far| gizmo.at(Vec3::AXES[axis] * far)))?;
    let is_long = ends[0].distance(ends[1]) > SHORTEST;
    is_long.then_some(Drawn {
        kind,
        handle: Handle::Axis(axis),
        outline: Outline::Line(ends),
    })
}

/// The handle that follows a plane. `None` if the eye sees it from its side.
///
/// # Arguments
///
/// * `gizmo` - The gizmo.
/// * `projection` - Where things are on the screen.
/// * `axis` - The number of the axis that goes out of the plane.
fn plane(gizmo: &Gizmo, projection: &Projection, axis: usize) -> Option<Drawn> {
    if gizmo.axes.col(axis).dot(gizmo.towards_eye).abs() < FLATTEST_PLANE {
        return None;
    }
    let (middle, half) = PLANE;
    let (across, up) = (Vec3::AXES[(axis + 1) % 3], Vec3::AXES[(axis + 2) % 3]);
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let corners = corners.map(|(x, y)| across * (middle + x * half) + up * (middle + y * half));
    let corners = corners.map(|corner| projection.point(gizmo.at(corner)));
    let corners: Option<Vec<_>> = corners.into_iter().collect();
    Some(Drawn {
        kind: GizmoKind::Move,
        handle: Handle::Plane(axis),
        outline: Outline::Area(corners?),
    })
}

/// The handle that turns around an axis. Only the half in front is drawn, except for
/// the one that goes around the others.
///
/// # Arguments
///
/// * `gizmo` - The gizmo.
/// * `projection` - Where things are on the screen.
/// * `handle` - Which handle it is.
/// * `radius` - Its radius, in points of the screen.
fn ring(gizmo: &Gizmo, projection: &Projection, handle: Handle, radius: f32) -> Drawn {
    const PARTS: usize = 96;
    let axis = gizmo.around(handle);
    let (right, up) = axis.any_orthonormal_pair();
    let radius = gizmo.unit * radius;
    let direction = |index: usize| {
        let (sine, cosine) = (index as f32 / PARTS as f32 * TAU).sin_cos();
        right * cosine + up * sine
    };
    let is_front =
        |direction: Vec3| handle == Handle::All || direction.dot(gizmo.towards_eye) > -0.02;
    let parts = (0..PARTS).map(|index| [direction(index), direction(index + 1)]);
    let parts = parts.filter(|ends| ends.iter().all(|end| is_front(*end)));
    let parts = parts.map(|ends| ends.map(|end| gizmo.center + end * radius));
    Drawn {
        kind: GizmoKind::Turn,
        handle,
        outline: Outline::Ring(parts.filter_map(|ends| projection.line(ends)).collect()),
    }
}

/// The handle in the middle, for the whole size.
///
/// # Arguments
///
/// * `middle` - Its middle.
fn square(middle: Pos2) -> Drawn {
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let corners = corners.map(|(x, y)| middle + vec2(x, y) * SQUARE / 2.0);
    Drawn {
        kind: GizmoKind::Scale,
        handle: Handle::All,
        outline: Outline::Area(corners.into()),
    }
}

/// The handle under the mouse. The last one wins between equals.
///
/// # Arguments
///
/// * `handles` - The handles.
/// * `pointer` - Where the mouse is.
pub fn under(handles: &[Drawn], pointer: Pos2) -> Option<&Drawn> {
    let distances = handles.iter().map(|it| (it, it.distance(pointer)));
    let near = distances.filter(|(_, distance)| *distance <= REACH);
    let closest = near.rev().min_by(|(_, a), (_, b)| a.total_cmp(b));
    closest.map(|(handle, _)| handle)
}

impl Drawn {
    /// How far the mouse is from the handle.
    ///
    /// # Arguments
    ///
    /// * `pointer` - Where the mouse is.
    fn distance(&self, pointer: Pos2) -> f32 {
        let to = |ends: [Pos2; 2]| pointer.distance(closest_on_line(pointer, ends));
        match &self.outline {
            Outline::Line(ends) => to(*ends),
            Outline::Ring(parts) => parts.iter().copied().map(to).fold(f32::INFINITY, f32::min),
            Outline::Area(corners) if contains(corners, pointer) => 0.0,
            Outline::Area(corners) => sides(corners).map(to).fold(f32::INFINITY, f32::min),
        }
    }

    /// The direction on the screen in which a ring turns, close to the mouse.
    ///
    /// # Arguments
    ///
    /// * `pointer` - Where the mouse is.
    pub fn tangent(&self, pointer: Pos2) -> Option<Vec2> {
        let Outline::Ring(parts) = &self.outline else {
            return None;
        };
        let distance = |ends: &[Pos2; 2]| pointer.distance(closest_on_line(pointer, *ends));
        let closest = parts
            .iter()
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))?;
        Some((closest[1] - closest[0]).normalized())
    }

    /// Draws the handle.
    ///
    /// # Arguments
    ///
    /// * `painter` - What draws.
    /// * `is_lit` - Whether the mouse is over it or holds it.
    pub fn paint(&self, painter: &Painter, is_lit: bool) {
        let color = match (self.handle, is_lit) {
            (Handle::All, true) => Color32::WHITE,
            (Handle::All, false) => Color32::from_gray(200),
            (Handle::Axis(axis) | Handle::Plane(axis), false) => view::AXES[axis],
            (Handle::Axis(axis) | Handle::Plane(axis), true) => {
                view::AXES[axis].lerp_to_gamma(Color32::WHITE, 0.6)
            }
        };
        let width = match self.handle {
            Handle::All => 1.5,
            _ => 2.5,
        };
        let stroke = Stroke::new(width, color);
        match &self.outline {
            Outline::Line(ends) => {
                painter.line_segment(*ends, stroke);
                painter.add(end_of(self.kind, *ends, color));
            }
            Outline::Ring(parts) => {
                let lines = parts.iter().map(|ends| Shape::line_segment(*ends, stroke));
                painter.extend(lines);
            }
            Outline::Area(corners) => {
                let fill = match self.handle {
                    Handle::All => color,
                    _ => color.gamma_multiply(if is_lit { 0.7 } else { 0.4 }),
                };
                let line = Stroke::new(1.0, color);
                painter.add(Shape::convex_polygon(corners.clone(), fill, line));
            }
        }
    }
}

/// The head of an arrow, or a square to resize.
///
/// # Arguments
///
/// * `kind` - What the handle does.
/// * `start` - The start of the line.
/// * `end` - Its end.
/// * `color` - The color.
fn end_of(kind: GizmoKind, [start, end]: [Pos2; 2], color: Color32) -> Shape {
    let forward = (end - start).normalized();
    let side = perpendicular(forward);
    let points = match kind {
        GizmoKind::Scale => {
            let half = SQUARE / 2.0;
            let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
            let corners = corners.map(|(x, y)| end + (forward * x + side * y) * half);
            corners.into()
        }
        GizmoKind::Move | GizmoKind::Turn => {
            let base = end - forward * HEAD;
            vec![end, base + side * HEAD * 0.4, base - side * HEAD * 0.4]
        }
    };
    Shape::convex_polygon(points, color, Stroke::NONE)
}

/// The sides of a shape.
///
/// # Arguments
///
/// * `corners` - The corners of the shape, in order.
fn sides(corners: &[Pos2]) -> impl Iterator<Item = [Pos2; 2]> {
    let next = corners.iter().cycle().skip(1);
    corners.iter().zip(next).map(|(a, b)| [*a, *b])
}

/// Whether a point is inside of a shape without hollows.
///
/// # Arguments
///
/// * `corners` - The corners of the shape, in order.
/// * `point` - The point.
fn contains(corners: &[Pos2], point: Pos2) -> bool {
    let turns = sides(corners).map(|[a, b]| perpendicular(b - a).dot(point - a));
    let turns: Vec<_> = turns.collect();
    turns.iter().all(|turn| *turn >= 0.0) || turns.iter().all(|turn| *turn <= 0.0)
}
