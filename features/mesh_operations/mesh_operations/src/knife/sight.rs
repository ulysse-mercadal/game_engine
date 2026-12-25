//! How the user sees the mesh that they cut.

use glam::{Vec2, Vec3};
use mesh_tools_types::MeshRays;

/// Two points are at the same distance if they are closer than this part of it.
const SAME: f32 = 1e-3;

/// An eye, or a direction for a view without perspective.
#[derive(Clone, Copy, Debug)]
pub struct Sight {
    eye: Option<Vec3>,
    /// Where the user looks, of length 1.
    direction: Vec3,
}

/// A line as it is seen: the plane through the eye that has it.
#[derive(Clone, Copy, Debug)]
pub struct Segment {
    sight: Sight,
    ends: [Vec3; 2],
    normal: Vec3,
}

impl Sight {
    /// `None` if the user looks nowhere.
    ///
    /// # Arguments
    ///
    /// * `eye` - Where they look from, with perspective.
    /// * `direction` - Where they look, without perspective. Its length does not matter.
    pub fn new(eye: Option<Vec3>, direction: Vec3) -> Option<Self> {
        let is_right = eye.is_none_or(|eye| eye.is_finite());
        let direction = match eye {
            Some(_) => direction.normalize_or(Vec3::NEG_Z),
            None => direction.try_normalize()?,
        };
        is_right.then_some(Self { eye, direction })
    }

    /// Where the user looks to see a point.
    ///
    /// # Arguments
    ///
    /// * `point` - The point.
    fn to(&self, point: Vec3) -> Vec3 {
        self.eye.map_or(self.direction, |eye| point - eye)
    }

    /// The plane of a line. `None` if it is seen as a point, or if a part of it is behind the eye.
    ///
    /// # Arguments
    ///
    /// * `ends` - The ends of the line.
    pub fn segment(&self, ends: [Vec3; 2]) -> Option<Segment> {
        let [a, b] = ends;
        self.seen(a).and(self.seen(b))?;
        let normal = (b - a).cross(self.to(a)).try_normalize()?;
        Some(Segment {
            sight: *self,
            ends,
            normal,
        })
    }

    /// Whether nothing hides a point of the surface.
    ///
    /// # Arguments
    ///
    /// * `rays` - The surface.
    /// * `point` - The point.
    pub fn sees(&self, rays: &MeshRays, point: Vec3) -> bool {
        let (from, direction, distance, start) = match self.eye {
            Some(eye) => {
                let distance = eye.distance(point);
                (eye, (point - eye) / distance, distance, 0.0)
            }
            None => (point, self.direction, 0.0, f32::NEG_INFINITY),
        };
        let near = distance
            .max(point.abs().max_element())
            .max(f32::MIN_POSITIVE)
            * SAME;
        rays.hit(from, direction, start..distance - near).is_none()
    }

    /// Where a point is in the image. The size of the image does not matter. `None` if the point is
    /// behind the eye.
    ///
    /// # Arguments
    ///
    /// * `point` - The point.
    pub fn seen(&self, point: Vec3) -> Option<Vec2> {
        let (right, up) = self.direction.any_orthonormal_pair();
        let place = |way: Vec3| Vec2::new(way.dot(right), way.dot(up));
        match self.eye {
            None => Some(place(point)),
            Some(eye) => {
                let way = point - eye;
                let far = way.dot(self.direction);
                (far > 0.0).then(|| place(way) / far)
            }
        }
    }
}

impl Segment {
    /// How far a point is from the plane.
    ///
    /// # Arguments
    ///
    /// * `point` - The point.
    pub fn away(&self, point: Vec3) -> f32 {
        (point - self.ends[0]).dot(self.normal)
    }

    /// How far along the line a point of the plane is seen: 0 is the start, and 1 the end. `None` if
    /// it is behind the eye.
    ///
    /// # Arguments
    ///
    /// * `point` - The point.
    pub fn along(&self, point: Vec3) -> Option<f32> {
        let [a, b] = self.ends;
        let way = self.sight.to(point);
        let side = self.normal.cross(way);
        let is_ahead = self.sight.eye.is_none() || way.dot(self.sight.to(a)) > 0.0 || {
            way.dot(self.sight.to(b)) > 0.0
        };
        let along = (point - a).dot(side) / (b - a).dot(side);
        (is_ahead && along.is_finite()).then_some(along)
    }

    /// The point of a flat surface that is seen behind a point of the line. `None` if there is none.
    ///
    /// # Arguments
    ///
    /// * `along` - Where the point is on the line, from 0 to 1.
    /// * `origin` - A point of the surface.
    /// * `normal` - Where the surface looks.
    pub fn on_plane(&self, along: f32, origin: Vec3, normal: Vec3) -> Option<Vec3> {
        let point = self.ends[0].lerp(self.ends[1], along);
        let way = self.sight.to(point);
        let far = (origin - point).dot(normal) / way.dot(normal);
        let found = point + way * far;
        found.is_finite().then_some(found)
    }
}
