use crate::handle::{Handle, Shape, along, color_of, ring};
use crate::{HeldAxis, Sketch, StartMotion};
use glam::{Affine3A, Vec3};

/// The radius of the circles, on the screen.
const RING: f32 = 74.0;
/// The length of the arrows, on the screen.
const ARROW: f32 = 111.0;

/// The handles that move, turn and resize something, around a point of the world.
pub struct Gizmo {
    pub center: Vec3,
    /// Of the object that gives the local axes.
    pub place: Affine3A,
    /// Towards the user.
    pub eye: Vec3,
    /// The length in the world of a point of the screen.
    pub unit: f32,
    pub is_local: bool,
    /// Whether sizes are along the local axes. An object has no others.
    pub grows_local: bool,
}

impl Gizmo {
    /// The handles of an operation, or every one.
    ///
    /// # Arguments
    ///
    /// * `operation` - The operation. `None` for every one.
    pub fn handles_of(&self, operation: Option<&str>) -> Vec<Handle> {
        let Some(operation) = operation else {
            return self.handles();
        };
        if operation == "mesh.move" {
            return self.moves();
        }
        let mut handles = self.handles();
        handles.retain(|handle| handle.motion.operation == operation);
        if operation == "mesh.resize" {
            handles.push(self.circle());
        }
        handles
    }

    /// What moves, as for the objects of a scene: arrows from the center, and upright planes only.
    fn moves(&self) -> Vec<Handle> {
        let planes = [0, 2].into_iter().filter_map(|axis| self.plane(axis));
        let arrows = (0..3).filter_map(|axis| {
            let limit = along(axis, self.is_local);
            self.arrow(limit.direction(axis, &self.place), Some(limit))
        });
        planes.chain(arrows).collect()
    }

    /// The circle that resizes everything.
    pub fn circle(&self) -> Handle {
        let around = ring(self.center, self.eye, RING * self.unit, None);
        self.handle("mesh.resize", Shape::Path(around), None)
    }

    /// The point in the middle, that goes anywhere.
    pub fn middle(&self) -> Handle {
        self.handle("mesh.move", Shape::Dot(self.center), None)
    }

    /// The arrow that goes from the center in a direction. `None` if it goes straight to the user.
    ///
    /// # Arguments
    ///
    /// * `way` - The direction, of length 1.
    /// * `limit` - What it is held to.
    pub fn arrow(&self, way: Vec3, limit: Option<HeldAxis>) -> Option<Handle> {
        self.arrow_from(0.0, way, limit)
    }

    /// The same without what is close to the center.
    ///
    /// # Arguments
    ///
    /// * `start` - Where it starts, on the screen.
    /// * `way` - The direction, of length 1.
    /// * `limit` - What it is held to.
    fn arrow_from(&self, start: f32, way: Vec3, limit: Option<HeldAxis>) -> Option<Handle> {
        let ends = [start, ARROW].map(|far| self.center + way * far * self.unit);
        let arrow = || self.handle("mesh.move", Shape::Arrow(ends), limit);
        self.is_seen(way).then(arrow)
    }

    /// Whether the user sees a direction from its side.
    ///
    /// # Arguments
    ///
    /// * `way` - The direction, of length 1.
    fn is_seen(&self, way: Vec3) -> bool {
        const SHORTEST: f32 = 0.1;
        way.cross(self.eye).length() >= SHORTEST
    }

    /// Every handle, those that are the hardest to press at the end.
    fn handles(&self) -> Vec<Handle> {
        const VIEW_RING: f32 = 122.0;
        let turn = |axis: usize| {
            let around = along(axis, self.is_local).direction(axis, &self.place);
            let ring = ring(self.center, around, RING * self.unit, Some(self.eye));
            self.handle(
                "mesh.rotate",
                Shape::Path(ring),
                Some(along(axis, self.is_local)),
            )
        };
        let view = ring(self.center, self.eye, VIEW_RING * self.unit, None);
        let all = [
            self.handle("mesh.rotate", Shape::Path(view), None),
            self.middle(),
        ];
        let turns = (0..3).map(turn);
        let planes = (0..3).filter_map(|axis| self.plane(axis));
        let lines = (0..3).flat_map(|axis| self.line(axis));
        let [view, center] = all;
        let all = [view].into_iter().chain(turns).chain(planes).chain(lines);
        all.chain([center]).collect()
    }

    /// A handle of the gizmo.
    ///
    /// # Arguments
    ///
    /// * `operation` - What it starts.
    /// * `shape` - What it looks like.
    /// * `limit` - What it is held to.
    fn handle(&self, operation: &'static str, shape: Shape, limit: Option<HeldAxis>) -> Handle {
        Handle {
            shape,
            color: limit.map_or(Sketch::STILL, |limit| color_of(limit.axis)),
            motion: StartMotion {
                operation,
                center: None,
                limit,
                is_straight: false,
            },
        }
    }

    /// The arrow that moves along an axis, out of the circles, and the point that resizes along it. Nothing if the axis goes
    /// straight to the user.
    ///
    /// # Arguments
    ///
    /// * `axis` - The number of the axis.
    fn line(&self, axis: usize) -> Vec<Handle> {
        const POINT: f32 = 56.0;
        const START: f32 = 82.0;
        let [moves, grows] = [self.is_local, self.grows_local].map(|is_local| {
            let limit = along(axis, is_local);
            (limit, limit.direction(axis, &self.place))
        });
        let moves = self.arrow_from(START, moves.1, Some(moves.0));
        let grows = self.is_seen(grows.1).then(|| {
            let point = Shape::Dot(self.center + grows.1 * POINT * self.unit);
            self.handle("mesh.resize", point, Some(grows.0))
        });
        moves.into_iter().chain(grows).collect()
    }

    /// The square that moves everything except along an axis. `None` if it is seen from its side.
    ///
    /// # Arguments
    ///
    /// * `axis` - The number of the axis.
    fn plane(&self, axis: usize) -> Option<Handle> {
        const MIDDLE: f32 = 34.0;
        const HALF: f32 = 9.0;
        const FLATTEST: f32 = 0.15;
        let limit = HeldAxis {
            is_plane: true,
            ..along(axis, self.is_local)
        };
        let [across, up] = [1, 2].map(|by| limit.direction((axis + by) % 3, &self.place));
        let normal = across.cross(up).normalize_or_zero();
        if normal.dot(self.eye).abs() < FLATTEST {
            return None;
        }
        let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        let corners = corners.map(|(x, y)| {
            let place = across * (MIDDLE + x * HALF) + up * (MIDDLE + y * HALF);
            self.center + place * self.unit
        });
        Some(self.handle("mesh.move", Shape::Area(corners.to_vec()), Some(limit)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_that_go_to_the_eye_are_left_out() {
        let mut gizmo = Gizmo {
            center: Vec3::ZERO,
            place: Affine3A::IDENTITY,
            eye: Vec3::ONE.normalize(),
            unit: 0.01,
            is_local: false,
            grows_local: false,
        };
        assert_eq!(gizmo.handles().len(), 14);
        let count = |operation| gizmo.handles_of(Some(operation)).len();
        let counts = ["mesh.move", "mesh.rotate", "mesh.resize"].map(count);
        assert_eq!(counts, [5, 4, 4]);
        let moves = gizmo.handles_of(Some("mesh.move"));
        let starts = |handle: &&Handle| matches!(handle.shape, Shape::Arrow([Vec3::ZERO, _]));
        assert_eq!(moves.iter().filter(starts).count(), 3);
        let far = |handle: &Handle| match &handle.shape {
            Shape::Path(points) => points[0].length(),
            Shape::Dot(place) => place.length(),
            _ => panic!("nothing else resizes"),
        };
        let resize = gizmo.handles_of(Some("mesh.resize"));
        assert!(resize.iter().all(|handle| far(handle) > 0.5));
        gizmo.eye = Vec3::Z;
        assert_eq!(gizmo.handles().len(), 10);
    }
}
