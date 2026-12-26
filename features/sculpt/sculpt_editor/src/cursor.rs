use crate::size::BrushSize;
use crate::target::Space;
use editor_api::egui::{Color32, Painter, Pos2, Shape, Stroke};
use glam::{Quat, Vec3};
use scene_editor_types::Projection;
use sculpt_types::SculptSurface;
use std::f32::consts::TAU;

/// How many sides the circles have.
const SIDES: u32 = 48;

/// Where the brush is on the surface, in the world.
#[derive(Clone, Copy, Debug)]
pub struct Cursor {
    pub center: Vec3,
    pub radius: f32,
    /// Where the surface looks.
    pub normal: Vec3,
    /// The face of the mesh.
    pub face: u32,
}

impl Cursor {
    /// Finds the surface at a place of the screen. `None` if there is none.
    ///
    /// # Arguments
    ///
    /// * `surface` - What the user sculpts.
    /// * `space` - Where it is.
    /// * `projection` - Where points are on the screen.
    /// * `place` - The place.
    /// * `size` - The one of the brush.
    pub fn find(
        surface: &SculptSurface,
        space: &Space,
        projection: &Projection,
        place: Pos2,
        size: &BrushSize,
    ) -> Option<Self> {
        let ray = projection.ray(place);
        let distances = ray.start..f32::INFINITY;
        let hit = surface.hit(space.ray(ray.origin, ray.direction), distances)?;
        let center = ray.origin + ray.direction * hit.distance;
        let turn = space.to_world.matrix3.inverse().transpose();
        Some(Self {
            center,
            radius: size.in_scene(projection.length_at(center)?),
            normal: (turn * hit.normal).normalize_or_zero(),
            face: hit.face,
        })
    }

    /// A circle on the surface.
    ///
    /// # Arguments
    ///
    /// * `projection` - Where points are on the screen.
    /// * `radius` - Its size, in the world.
    fn circle(&self, projection: &Projection, radius: f32) -> Vec<Pos2> {
        let turn = Quat::from_rotation_arc(Vec3::Z, self.normal);
        let sides = (0..SIDES).map(|side| side as f32 / SIDES as f32 * TAU);
        let points = sides.map(|angle| Vec3::new(angle.cos(), angle.sin(), 0.0));
        let points = points.map(|point| self.center + turn * point * radius);
        points.filter_map(|point| projection.point(point)).collect()
    }
}

/// Draws the brush on the surface: its size, its strength, and where the surface looks.
///
/// # Arguments
///
/// * `painter` - What draws it.
/// * `projection` - Where points are on the screen.
/// * `cursor` - Where it is.
/// * `strength` - From 0 to 1.
pub fn draw(painter: &Painter, projection: &Projection, cursor: &Cursor, strength: f32) {
    let dark = Stroke::new(2.5, Color32::from_black_alpha(110));
    let light = Stroke::new(1.2, Color32::from_white_alpha(230));
    let faint = Stroke::new(1.0, Color32::from_white_alpha(120));
    let border = cursor.circle(projection, cursor.radius);
    painter.add(Shape::closed_line(border.clone(), dark));
    painter.add(Shape::closed_line(border, light));
    if strength < 1.0 {
        let inside = cursor.circle(projection, cursor.radius * strength);
        painter.add(Shape::closed_line(inside, faint));
    }
    let end = cursor.center + cursor.normal * cursor.radius * 0.5;
    if let Some(line) = projection.line([cursor.center, end]) {
        painter.line_segment(line, light);
    }
}

/// Draws a point at each place that the symmetry adds.
///
/// # Arguments
///
/// * `painter` - What draws them.
/// * `projection` - Where points are on the screen.
/// * `places` - Where they are, in the world.
pub fn draw_others(painter: &Painter, projection: &Projection, places: &[Vec3]) {
    /// In points.
    const RADIUS: f32 = 2.5;
    let border = Stroke::new(1.0, Color32::from_black_alpha(110));
    for place in places.iter().filter_map(|place| projection.point(*place)) {
        painter.circle(place, RADIUS, Color32::from_white_alpha(230), border);
    }
}
