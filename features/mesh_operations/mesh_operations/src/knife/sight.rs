//! How the user sees the mesh that they cut.

use glam::{Vec2, Vec3};
use mesh_tools_types::MeshRays;

/// What is this close to a point does not hide it, as a part of the distances around it.
const SAME: f32 = 1e-5;
/// A face that looks this little to the user is only a line for them, as a cosine.
const EDGE_ON: f32 = 1e-4;

/// An eye, or a direction for a view without perspective.
#[derive(Clone, Copy, Debug)]
pub struct Sight {
    eye: Option<Vec3>,
    /// Where the user looks, of length 1.
    direction: Vec3,
}

/// A line as it is seen: a part of the plane that goes through the eye.
#[derive(Clone, Copy, Debug)]
pub struct Segment {
    ends: [Vec3; 2],
    /// Of the plane, with a length of 1.
    pub normal: Vec3,
    /// In the plane, away from what is seen before the first end and after the last one.
    inwards: [Vec3; 2],
}

/// Where a part of a line stops.
#[derive(Clone, Copy, Debug)]
pub struct Stop {
    /// 0 at the start of the line, and 1 at its end.
    pub part: f32,
    /// The end of what the user drew that is seen there. `None` if the line goes on.
    pub at: Option<Vec3>,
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
        let before = self.to(a).cross(normal).normalize_or_zero();
        let after = normal.cross(self.to(b)).normalize_or_zero();
        Some(Segment {
            ends,
            normal,
            inwards: [before, after],
        })
    }

    /// The point of a face that is seen behind a point. `None` if there is none.
    ///
    /// # Arguments
    ///
    /// * `point` - The point.
    /// * `triangles` - The triangles of the face.
    pub fn on_face(&self, point: Vec3, triangles: &[[Vec3; 3]]) -> Option<Vec3> {
        let way = self.to(point);
        let outside = |[a, b, c]: &[Vec3; 3]| {
            let normal = (b - a).cross(c - a);
            let found = point + way * ((a - point).dot(normal) / way.dot(normal));
            let sides = [[a, b], [b, c], [c, a]];
            let parts = sides.map(|[from, to]| (to - from).cross(found - from).dot(normal));
            let least = parts.into_iter().fold(f32::INFINITY, f32::min);
            found
                .is_finite()
                .then(|| (least / normal.length_squared(), found))
        };
        let found = triangles.iter().filter_map(outside);
        let best = found.max_by(|a, b| a.0.total_cmp(&b.0));
        best.map(|(_, found)| found)
    }

    /// Whether nothing hides a point of a face.
    ///
    /// # Arguments
    ///
    /// * `rays` - The surface.
    /// * `face` - The face, which hides nothing.
    /// * `point` - The point.
    pub fn sees(&self, rays: &MeshRays, face: u32, point: Vec3) -> bool {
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
        let hit = rays.hit(from, direction, start..distance - near);
        hit.is_none_or(|hit| hit.face == face)
    }

    /// Whether a face looks to the user, or away from them. It is only a line in the image if it does not.
    ///
    /// # Arguments
    ///
    /// * `normal` - Where the face looks, of length 1.
    /// * `point` - A point of the face.
    pub fn is_across(&self, normal: Vec3, point: Vec3) -> bool {
        self.to(point).normalize_or_zero().dot(normal).abs() > EDGE_ON
    }

    /// Whether nothing hides a line of a face, or a part of it.
    ///
    /// # Arguments
    ///
    /// * `rays` - The surface.
    /// * `face` - The face, which hides nothing.
    /// * `ends` - The ends of the line.
    pub fn sees_line(&self, rays: &MeshRays, face: u32, ends: [Vec3; 2]) -> bool {
        let [from, to] = ends;
        let mut places = [0.5, 0.1, 0.9, 0.3, 0.7]
            .map(|part| from.lerp(to, part))
            .into_iter();
        places.any(|place| self.sees(rays, face, place))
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

    /// The part of a line of the plane that is seen between the ends. `None` if there is none.
    ///
    /// # Arguments
    ///
    /// * `line` - The ends of the line.
    pub fn part_of(&self, line: [Vec3; 2]) -> Option<[Stop; 2]> {
        let mut stops = [0.0, 1.0].map(|part| Stop { part, at: None });
        for (end, inwards) in self.ends.iter().zip(self.inwards) {
            let [from, to] = line.map(|it| (it - end).dot(inwards));
            if from.max(to) <= 0.0 {
                return None;
            }
            let stop = Stop {
                part: from / (from - to),
                at: Some(*end),
            };
            if from < 0.0 && stop.part > stops[0].part {
                stops[0] = stop;
            }
            if to < 0.0 && stop.part < stops[1].part {
                stops[1] = stop;
            }
        }
        (stops[0].part < stops[1].part).then_some(stops)
    }
}
