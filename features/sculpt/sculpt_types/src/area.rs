use crate::area_volume::AreaStart;
use crate::{SculptCamera, SculptInput, SculptSymmetry};
use edit_mesh_types::Domain;
use glam::{Affine3A, Vec2, Vec3};
use mesh_tools_types::in_parallel;

/// What the user drew over the view. The places are at a distance of 1 in front of the eye, or in meters without
/// perspective, with X to the right and Y up.
#[derive(Clone, Debug, PartialEq)]
pub enum Outline {
    /// All that is inside. The last point is joined to the first one. What it goes around twice is outside again.
    Loop(Vec<Vec2>),
    /// All that is on the right of a line, seen from its start.
    Line {
        ends: [Vec2; 2],
        /// Whether it stops at the ends of the line. Otherwise the line has no end.
        is_limited: bool,
    },
}

/// A part of the view that goes through a whole mesh, on each side of its symmetry.
#[derive(Clone, Debug)]
pub struct Area {
    pub(crate) outline: Outline,
    /// Around the points of the outline.
    bounds: [Vec2; 2],
    pub(crate) is_flat: bool,
    /// Whether it has what is out of the outline on every side instead. It does not change a line.
    pub is_outside: bool,
    /// Whether it leaves out what does not face the user.
    pub is_front_only: bool,
    pub(crate) sides: Vec<AreaSide>,
}

/// One of the sides of the symmetry.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AreaSide {
    /// See [`SculptCamera::to_eye`].
    pub to_eye: Affine3A,
    pub to_mesh: Affine3A,
}

/// What a tool that works on an area starts from.
pub struct AreaInput<'a> {
    pub sculpture: SculptInput<'a>,
    pub area: &'a Area,
    /// Whether the user wants the opposite of what the tool usually does.
    pub is_opposite: bool,
    /// Where they started, in the mesh. `None` beside it.
    pub start: Option<AreaStart>,
    /// What they chose for each option of the tool, by number.
    pub options: &'a [usize],
}

impl Area {
    /// All that is in an outline.
    ///
    /// # Arguments
    ///
    /// * `outline` - What the user drew.
    /// * `camera` - What they see.
    /// * `symmetry` - Where else the same is taken. Only its mirrors and its copies around an axis count.
    pub fn new(outline: Outline, camera: SculptCamera, symmetry: &SculptSymmetry) -> Self {
        let points = match &outline {
            Outline::Loop(points) => &points[..],
            Outline::Line { ends, .. } => ends,
        };
        let far = Vec2::splat(f32::INFINITY);
        let bounds = points.iter().fold([far, -far], |[low, high], point| {
            [low.min(*point), high.max(*point)]
        });
        let turns = symmetry.turns().into_iter();
        let sides = turns.map(|turn| {
            let to_eye = camera.to_eye * Affine3A::from_mat3(turn.inverse());
            AreaSide {
                to_eye,
                to_mesh: to_eye.inverse(),
            }
        });
        Self {
            bounds,
            is_flat: camera.is_flat,
            is_outside: false,
            is_front_only: false,
            sides: sides.collect(),
            outline,
        }
    }

    /// Whether it has what is out of a loop. A line has no outside, only another side.
    pub fn is_inverted(&self) -> bool {
        self.is_outside && matches!(self.outline, Outline::Loop(_))
    }

    /// Whether a place of the mesh is in the area.
    ///
    /// # Arguments
    ///
    /// * `place` - The place.
    /// * `normal` - Where the surface looks there.
    pub fn contains(&self, place: Vec3, normal: Vec3) -> bool {
        let is_shown =
            |side: &AreaSide| !self.is_front_only || self.faces_user(side, place, normal);
        let is_inside = |side: &AreaSide| self.is_inside(side.to_eye.transform_point3(place));
        match self.is_inverted() {
            true => !self.sides.iter().any(is_inside) && self.sides.iter().any(is_shown),
            false => self
                .sides
                .iter()
                .any(|side| is_shown(side) && is_inside(side)),
        }
    }

    /// Lays a place on the plane that goes through the line and the eye, if it is in the area. A place that is on several
    /// sides goes on the plane of each one, in order. It stays there if the outline is not a line.
    ///
    /// # Arguments
    ///
    /// * `place` - The place.
    /// * `normal` - Where the surface looks there.
    pub fn flatten(&self, place: Vec3, normal: Vec3) -> Vec3 {
        let Outline::Line { ends, .. } = &self.outline else {
            return place;
        };
        let (way, distance) = self.plane(*ends);
        self.sides.iter().fold(place, |place, side| {
            let seen = side.to_eye.transform_point3(place);
            let is_shown = !self.is_front_only || self.faces_user(side, place, normal);
            if !is_shown || !self.is_inside(seen) {
                return place;
            }
            let laid = seen - way * (seen.dot(way) - distance);
            side.to_mesh.transform_point3(laid)
        })
    }

    /// Whether the surface looks toward the user.
    ///
    /// # Arguments
    ///
    /// * `side` - The side of the symmetry.
    /// * `place` - Where the surface is.
    /// * `normal` - Where it looks.
    fn faces_user(&self, side: &AreaSide, place: Vec3, normal: Vec3) -> bool {
        let ahead = match self.is_flat {
            true => side.to_mesh.transform_vector3(Vec3::NEG_Z),
            false => place - Vec3::from(side.to_mesh.translation),
        };
        ahead.dot(normal) < 0.0
    }

    /// Whether a place is in the outline.
    ///
    /// # Arguments
    ///
    /// * `seen` - The place, as the user sees it.
    fn is_inside(&self, seen: Vec3) -> bool {
        let on_screen = || match self.is_flat {
            true => Some(seen.truncate()),
            false => (seen.z < 0.0).then(|| seen.truncate() / -seen.z),
        };
        match &self.outline {
            Outline::Loop(points) => on_screen().is_some_and(|point| {
                let [low, high] = self.bounds;
                let is_near = point.cmpge(low).all() && point.cmple(high).all();
                is_near && is_around(points, point)
            }),
            Outline::Line { ends, is_limited } => {
                let (way, distance) = self.plane(*ends);
                let [start, end] = *ends;
                let along = end - start;
                let is_beside = |point: Vec2| {
                    (0.0..=along.length_squared()).contains(&(point - start).dot(along))
                };
                let is_right = seen.dot(way) > distance;
                is_right && (!is_limited || on_screen().is_some_and(is_beside))
            }
        }
    }

    /// The plane that goes through a line and the eye, as the user sees it: the way to its right side, with a length of 1,
    /// and how far it is from the eye that way.
    ///
    /// # Arguments
    ///
    /// * `ends` - The ends of the line.
    fn plane(&self, ends: [Vec2; 2]) -> (Vec3, f32) {
        let [start, end] = ends;
        let right = -(end - start).perp();
        if self.is_flat {
            let way = right.normalize_or_zero();
            return (way.extend(0.0), way.dot(start));
        }
        let way = right.extend(right.dot(start));
        (way.normalize_or_zero(), 0.0)
    }
}

impl AreaInput<'_> {
    /// What the user chose for an option of the tool. 0 if they did not.
    ///
    /// # Arguments
    ///
    /// * `option` - The number of the option.
    pub fn option(&self, option: usize) -> usize {
        self.options.get(option).copied().unwrap_or(0)
    }

    /// Whether each vertex is in the area.
    pub fn vertices(&self) -> Vec<bool> {
        let mesh = self.sculpture.mesh;
        in_parallel(mesh.count(Domain::Vertex), |vertex| {
            let vertex = vertex as u32;
            self.area
                .contains(mesh.position(vertex), self.normal(vertex))
        })
    }

    /// Whether the middle of each face is in the area.
    pub fn faces(&self) -> Vec<bool> {
        let mesh = self.sculpture.mesh;
        in_parallel(mesh.count(Domain::Face), |face| {
            let face = face as u32;
            self.area
                .contains(mesh.face_center(face), mesh.face_normal(face))
        })
    }

    /// Where the surface looks at a vertex, if the area needs to know it. It does not have a length of 1.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    pub fn normal(&self, vertex: u32) -> Vec3 {
        if !self.area.is_front_only {
            return Vec3::ZERO;
        }
        let faces = self.sculpture.topology.vertex_faces(vertex);
        faces
            .map(|face| self.sculpture.mesh.face_normal(face))
            .sum()
    }
}

/// Whether a loop goes around a point.
///
/// # Arguments
///
/// * `points` - The points of the loop, in order.
/// * `point` - The one to look for.
pub fn is_around(points: &[Vec2], point: Vec2) -> bool {
    let next = points.iter().cycle().skip(1);
    let is_on_the_left = |(a, b): &(&Vec2, &Vec2)| {
        let is_level = (a.y > point.y) != (b.y > point.y);
        is_level && a.x + (b.x - a.x) * (point.y - a.y) / (b.y - a.y) < point.x
    };
    points.iter().zip(next).filter(is_on_the_left).count() % 2 == 1
}
