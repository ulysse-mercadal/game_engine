use editor_api::Viewpoint;
use editor_api::egui::{Pos2, Rect, pos2};
use glam::{Mat4, Vec2, Vec3};

#[derive(Clone, Copy, Debug)]
pub struct Ray {
    pub origin: Vec3,
    /// Not always of length 1: distances are counted in lengths of it.
    pub direction: Vec3,
    /// Nothing is hit closer than this distance.
    pub start: f32,
}

impl Ray {
    /// Goes through a point of an image, from (0, 0) at its top left to (1, 1).
    pub fn through(eye: &Viewpoint, point: Vec2, ratio: f32) -> Self {
        let height = (eye.field_of_view / 2.0).tan();
        let x = (point.x * 2.0 - 1.0) * height * ratio;
        let y = (1.0 - point.y * 2.0) * height;
        // The third number is -1, so distances are depths.
        let direction = eye
            .to_eye()
            .inverse()
            .transform_vector3(Vec3::new(x, y, -1.0));
        Self {
            origin: eye.place.translation.into(),
            direction,
            start: eye.near,
        }
    }
}

/// Finds where the points of the world are on the screen.
pub struct Projection {
    eye: Viewpoint,
    area: Rect,
    to_eye: Mat4,
    /// Points for a length of 1 at a distance of 1.
    scale: f32,
    near: f32,
    center: Pos2,
}

impl Projection {
    /// `area` is where the image is on the screen.
    pub fn new(eye: &Viewpoint, area: Rect) -> Self {
        Self {
            eye: *eye,
            area,
            to_eye: eye.to_eye(),
            scale: area.height() / 2.0 / (eye.field_of_view / 2.0).tan(),
            near: eye.near.max(1e-4),
            center: area.center(),
        }
    }

    /// From the eye, through a point of the screen.
    pub fn ray(&self, point: Pos2) -> Ray {
        let inside = (point - self.area.min) / self.area.size();
        let inside = Vec2::new(inside.x, inside.y);
        Ray::through(&self.eye, inside, self.area.aspect_ratio())
    }

    /// `None` for what is behind the eye.
    pub fn point(&self, point: Vec3) -> Option<Pos2> {
        let seen = self.to_eye.transform_point3(point);
        (-seen.z >= self.near).then(|| self.on_screen(seen))
    }

    /// The part of a line that is in front of the eye.
    pub fn line(&self, ends: [Vec3; 2]) -> Option<[Pos2; 2]> {
        let [a, b] = ends.map(|end| self.to_eye.transform_point3(end));
        let is_seen = |point: Vec3| -point.z >= self.near;
        let cut = || a.lerp(b, (-self.near - a.z) / (b.z - a.z));
        let ends = match (is_seen(a), is_seen(b)) {
            (true, true) => [a, b],
            (true, false) => [a, cut()],
            (false, true) => [cut(), b],
            (false, false) => return None,
        };
        Some(ends.map(|end| self.on_screen(end)))
    }

    /// The direction of an axis of the world, seen from the eye: right, up and towards
    /// the user.
    pub fn direction(&self, axis: Vec3) -> Vec3 {
        self.to_eye.transform_vector3(axis)
    }

    /// The length in the world, at the depth of a point, that is one point of the screen.
    /// `None` behind the eye.
    pub fn length_at(&self, point: Vec3) -> Option<f32> {
        let depth = -self.to_eye.transform_point3(point).z;
        (depth >= self.near).then(|| depth / self.scale)
    }

    fn on_screen(&self, seen: Vec3) -> Pos2 {
        let scale = self.scale / -seen.z;
        pos2(
            self.center.x + seen.x * scale,
            self.center.y - seen.y * scale,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_api::egui::vec2;
    use glam::{Affine3A, Quat};

    fn projection() -> (Viewpoint, Projection) {
        let eye = Viewpoint {
            place: Affine3A::from_rotation_translation(Quat::from_rotation_y(0.7), Vec3::X),
            field_of_view: 0.8,
            near: 0.1,
        };
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(200.0, 100.0));
        (eye, Projection::new(&eye, area))
    }

    #[test]
    fn a_point_is_drawn_where_it_can_be_clicked() {
        let (_, projection) = projection();
        let ray = projection.ray(pos2(50.0, 80.0));
        let point = projection.point(ray.origin + ray.direction * 5.0).unwrap();
        assert!(point.distance(pos2(50.0, 80.0)) < 1e-2, "{point:?}");
    }

    #[test]
    fn a_line_stops_in_front_of_the_eye() {
        let (eye, projection) = projection();
        let ahead = eye.place.transform_point3(Vec3::NEG_Z * 2.0);
        let behind = eye.place.transform_point3(Vec3::new(1.0, 0.0, 3.0));
        assert_eq!(projection.point(behind), None);
        assert_eq!(projection.line([behind, behind]), None);
        let [start, end] = projection.line([ahead, behind]).unwrap();
        assert!(start.distance(pos2(100.0, 50.0)) < 1e-2);
        assert!(end.x.is_finite() && end.x > 100.0);
    }
}
