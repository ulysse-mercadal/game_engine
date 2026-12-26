use editor_api::egui::{Pos2, Rect, pos2};
use editor_api::{Lens, Viewpoint};
use glam::{Mat4, Vec2, Vec3};

#[derive(Clone, Copy, Debug)]
pub struct Ray {
    pub origin: Vec3,
    /// Not always of length 1: distances are counted in lengths of it.
    pub direction: Vec3,
    /// Nothing is hit closer than this distance. It is negative if the eye also sees what
    /// is behind it.
    pub start: f32,
}

impl Ray {
    /// The ray that goes through a point of an image, away from the eye.
    ///
    /// It starts at the eye, or beside it without perspective. Seen from the eye, the third
    /// number of its direction is -1, so distances are depths.
    ///
    /// # Arguments
    ///
    /// * `eye` - What the image is seen from.
    /// * `point` - The point, from (0, 0) at the top left of the image to (1, 1).
    /// * `ratio` - The width of the image, divided by its height.
    pub fn through(eye: &Viewpoint, point: Vec2, ratio: f32) -> Self {
        let x = (point.x * 2.0 - 1.0) * ratio;
        let y = 1.0 - point.y * 2.0;
        let (origin, direction) = match eye.lens {
            Lens::Perspective { field_of_view } => {
                let half = (field_of_view / 2.0).tan();
                (Vec3::ZERO, Vec3::new(x * half, y * half, -1.0))
            }
            Lens::Orthographic { height, .. } => (Vec3::new(x, y, 0.0) * height / 2.0, Vec3::NEG_Z),
        };
        let to_world = eye.to_eye().inverse();
        Self {
            origin: to_world.transform_point3(origin),
            direction: to_world.transform_vector3(direction),
            start: eye.near,
        }
    }
}

/// Finds where the points of the world are on the screen.
#[derive(Clone)]
pub struct Projection {
    eye: Viewpoint,
    area: Rect,
    to_eye: Mat4,
    scale: f32,
    near: f32,
    center: Pos2,
}

impl Projection {
    /// How an eye shows the world on the screen.
    ///
    /// # Arguments
    ///
    /// * `eye` - What the image is seen from.
    /// * `area` - Where the image is on the screen.
    pub fn new(eye: &Viewpoint, area: Rect) -> Self {
        Self {
            eye: *eye,
            area,
            to_eye: eye.to_eye(),
            scale: match eye.lens {
                Lens::Perspective { field_of_view } => {
                    area.height() / 2.0 / (field_of_view / 2.0).tan()
                }
                Lens::Orthographic { height, .. } => area.height() / height,
            },
            near: match eye.lens {
                Lens::Perspective { .. } => eye.near.max(1e-4),
                Lens::Orthographic { .. } => eye.near,
            },
            center: area.center(),
        }
    }

    /// What the image is seen from.
    pub fn eye(&self) -> &Viewpoint {
        &self.eye
    }

    /// Where the user looks from, in the world. `None` without perspective.
    pub fn eye_place(&self) -> Option<Vec3> {
        let has_place = matches!(self.eye.lens, Lens::Perspective { .. });
        has_place.then(|| self.eye.place.translation.into())
    }

    /// The direction that the user looks to in the middle of the view, in the world.
    pub fn forward(&self) -> Vec3 {
        self.eye.place.transform_vector3(Vec3::NEG_Z)
    }

    /// What is up on the screen, in the world.
    pub fn up(&self) -> Vec3 {
        self.eye.place.transform_vector3(Vec3::Y)
    }

    /// The point that the user sees at a place of the screen, as far from them as another one. `None` if
    /// that is behind them.
    ///
    /// # Arguments
    ///
    /// * `point` - The place of the screen.
    /// * `depth` - The other point.
    pub fn level_with(&self, point: Pos2, depth: Vec3) -> Option<Vec3> {
        let ray = self.ray(point);
        let view = self.forward();
        let far = (depth - ray.origin).dot(view) / ray.direction.dot(view);
        let found = ray.origin + ray.direction * far;
        (far > ray.start && found.is_finite()).then_some(found)
    }

    /// Where the image is on the screen.
    pub fn area(&self) -> Rect {
        self.area
    }

    /// Points for a length of 1, at a distance of 1 if it depends on it.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// The ray that goes through a point of the screen, see [`Ray::through`].
    ///
    /// # Arguments
    ///
    /// * `point` - The point.
    pub fn ray(&self, point: Pos2) -> Ray {
        let inside = (point - self.area.min) / self.area.size();
        let inside = Vec2::new(inside.x, inside.y);
        Ray::through(&self.eye, inside, self.area.aspect_ratio())
    }

    /// Where a point of the world is on the screen. `None` for what the eye cannot see,
    /// being behind it.
    ///
    /// # Arguments
    ///
    /// * `point` - The point.
    pub fn point(&self, point: Vec3) -> Option<Pos2> {
        let seen = self.to_eye.transform_point3(point);
        (-seen.z >= self.near).then(|| self.on_screen(seen))
    }

    /// Where a line of the world is on the screen. Only the part that is in front of
    /// the eye is there. `None` if there is none.
    ///
    /// # Arguments
    ///
    /// * `ends` - The ends of the line.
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
    ///
    /// # Arguments
    ///
    /// * `axis` - The axis.
    pub fn direction(&self, axis: Vec3) -> Vec3 {
        self.to_eye.transform_vector3(axis)
    }

    /// The length in the world, at the depth of a point, that is one point of the screen.
    /// `None` for what the eye cannot see, being behind it.
    ///
    /// # Arguments
    ///
    /// * `point` - The point.
    pub fn length_at(&self, point: Vec3) -> Option<f32> {
        let depth = -self.to_eye.transform_point3(point).z;
        (depth >= self.near).then(|| 1.0 / self.scale_at(depth))
    }

    /// How many points of the screen a length of 1 takes.
    ///
    /// # Arguments
    ///
    /// * `depth` - How far it is from the eye.
    fn scale_at(&self, depth: f32) -> f32 {
        match self.eye.lens {
            Lens::Perspective { .. } => self.scale / depth,
            Lens::Orthographic { .. } => self.scale,
        }
    }

    /// Where something that is in front of the eye goes on the screen.
    ///
    /// # Arguments
    ///
    /// * `seen` - Its place, from the eye.
    fn on_screen(&self, seen: Vec3) -> Pos2 {
        let scale = self.scale_at(-seen.z);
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

    const PERSPECTIVE: Lens = Lens::Perspective { field_of_view: 0.8 };
    const PLAN: Lens = Lens::Orthographic {
        height: 4.0,
        far: 100.0,
    };

    /// An eye that is turned and moved, with an image of 200 by 100.
    ///
    /// # Arguments
    ///
    /// * `lens` - The lens of the eye.
    fn projection(lens: Lens) -> (Viewpoint, Projection) {
        let eye = Viewpoint {
            place: Affine3A::from_rotation_translation(Quat::from_rotation_y(0.7), Vec3::X),
            lens,
            near: 0.1,
        };
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(200.0, 100.0));
        (eye, Projection::new(&eye, area))
    }

    /// The passes that draw the image put the point at the same place.
    #[test]
    fn a_point_is_drawn_where_it_can_be_clicked() {
        for lens in [PERSPECTIVE, PLAN] {
            let (eye, projection) = projection(lens);
            let ray = projection.ray(pos2(50.0, 80.0));
            let place = ray.origin + ray.direction * 5.0;
            let point = projection.point(place).unwrap();
            assert!(point.distance(pos2(50.0, 80.0)) < 1e-2, "{point:?}");
            let drawn = eye.projection(2.0).project_point3(place);
            assert!((drawn.x + 0.5).abs() < 1e-4 && (drawn.y + 0.6).abs() < 1e-4);
        }
    }

    #[test]
    fn a_line_stops_in_front_of_the_eye() {
        let (eye, projection) = projection(PERSPECTIVE);
        let ahead = eye.place.transform_point3(Vec3::NEG_Z * 2.0);
        let behind = eye.place.transform_point3(Vec3::new(1.0, 0.0, 3.0));
        assert_eq!(projection.point(behind), None);
        assert_eq!(projection.line([behind, behind]), None);
        let [start, end] = projection.line([ahead, behind]).unwrap();
        assert!(start.distance(pos2(100.0, 50.0)) < 1e-2);
        assert!(end.x.is_finite() && end.x > 100.0);
    }
}
