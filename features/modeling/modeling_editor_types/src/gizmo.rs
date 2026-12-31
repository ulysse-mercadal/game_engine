use crate::handle::{Handle, Shape, along, color_of, ring};
use crate::{HeldAxis, Sketch, StartMotion};
use glam::{Affine3A, Vec3};

/// The radius of the circles, on the screen.
const RING: f32 = 75.0;
/// The length of what goes along the axes, on the screen.
const ARROW: f32 = 106.0;

/// The handles that move, turn and resize something, around a point of the world.
pub struct Gizmo {
    pub center: Vec3,
    /// What gives the local axes.
    pub axes: Affine3A,
    /// The object that is resized, which only grows along its own axes. `None` for a mesh.
    pub object: Option<Affine3A>,
    /// Towards the user.
    pub eye: Vec3,
    /// The length in the world of a point of the screen.
    pub unit: f32,
    pub is_local: bool,
}

impl Gizmo {
    /// The handles of an operation, or every one. The last ones are in front.
    ///
    /// # Arguments
    ///
    /// * `operation` - The operation. `None` for every one.
    pub fn handles_of(&self, operation: Option<&str>) -> Vec<Handle> {
        match operation {
            Some("mesh.move") => self.moves(),
            Some("mesh.rotate") => self.turns(),
            Some("mesh.resize") => self.sizes(),
            Some(_) => Vec::new(),
            None => self.all(),
        }
    }

    /// Arrows, the squares between them and the point in the middle.
    fn moves(&self) -> Vec<Handle> {
        let planes = (0..3).filter_map(|axis| self.plane("mesh.move", axis));
        let arrows = (0..3).filter_map(|axis| self.arrow(axis));
        let all = planes.chain(arrows).chain([self.middle("mesh.move")]);
        all.collect()
    }

    /// A circle around each axis, and one that turns as the user sees it.
    fn turns(&self) -> Vec<Handle> {
        const VIEW_RING: f32 = 92.0;
        let view = ring(self.center, self.eye, VIEW_RING * self.unit, None);
        let view = self.handle("mesh.rotate", Shape::Path(view), None);
        [view].into_iter().chain(self.rings()).collect()
    }

    /// The same as [`moves`](Self::moves) to resize, with squares at the ends.
    fn sizes(&self) -> Vec<Handle> {
        let planes = (0..3).filter_map(|axis| self.plane("mesh.resize", axis));
        let levers = (0..3).filter_map(|axis| {
            let (limit, way) = self.along("mesh.resize", axis);
            let lever = Shape::Lever([0.0, ARROW].map(|far| self.at(way, far)));
            let lever = || self.handle("mesh.resize", lever, Some(limit));
            self.is_seen(way).then(lever)
        });
        let all = planes.chain(levers).chain([self.middle("mesh.resize")]);
        all.collect()
    }

    /// What moves, turns and resizes along the axes, those that are the hardest to press at the end.
    fn all(&self) -> Vec<Handle> {
        const SQUARE: f32 = 51.0;
        let arrows = (0..3).filter_map(|axis| self.arrow(axis));
        let squares = (0..3).filter_map(|axis| {
            let (limit, way) = self.along("mesh.resize", axis);
            let square = Shape::Square(self.at(way, SQUARE));
            let square = || self.handle("mesh.resize", square, Some(limit));
            self.is_seen(way).then(square)
        });
        let all = self.rings().into_iter().chain(arrows).chain(squares);
        all.chain([self.middle("mesh.move")]).collect()
    }

    /// The side that the user sees of the circles that turn around the axes.
    fn rings(&self) -> [Handle; 3] {
        [0, 1, 2].map(|axis| {
            let (limit, around) = self.along("mesh.rotate", axis);
            let ring = ring(self.center, around, RING * self.unit, Some(self.eye));
            self.handle("mesh.rotate", Shape::Path(ring), Some(limit))
        })
    }

    /// The circle that resizes everything.
    pub fn circle(&self) -> Handle {
        let around = ring(self.center, self.eye, RING * self.unit, None);
        self.handle("mesh.resize", Shape::Path(around), None)
    }

    /// The point in the middle, that is held to nothing.
    ///
    /// # Arguments
    ///
    /// * `operation` - What it starts.
    pub fn middle(&self, operation: &'static str) -> Handle {
        self.handle(operation, Shape::Dot(self.center), None)
    }

    /// The stem that goes out of what is selected, for the size of the handles in the view.
    ///
    /// # Arguments
    ///
    /// * `way` - Where it goes, of length 1.
    /// * `radius` - The size of its button, in points of the screen.
    pub fn stem(&self, way: Vec3, radius: f32) -> Handle {
        const LENGTH: f32 = 74.0;
        let ends = [0.0, LENGTH].map(|far| self.at(way, far));
        let mut stem = self.handle("mesh.move", Shape::Stem { ends, radius }, None);
        stem.color = color_of(1);
        stem.motion.is_straight = self.is_seen(way);
        stem
    }

    /// The arrow that moves along an axis. `None` if it goes straight to the user.
    ///
    /// # Arguments
    ///
    /// * `axis` - The number of the axis.
    fn arrow(&self, axis: usize) -> Option<Handle> {
        let (limit, way) = self.along("mesh.move", axis);
        let ends = [0.0, ARROW].map(|far| self.at(way, far));
        let arrow = || self.handle("mesh.move", Shape::Arrow(ends), Some(limit));
        self.is_seen(way).then(arrow)
    }

    /// What a handle is held to for an axis, and the direction of this axis in the world.
    ///
    /// # Arguments
    ///
    /// * `operation` - What the handle starts.
    /// * `axis` - The number of the axis.
    fn along(&self, operation: &str, axis: usize) -> (HeldAxis, Vec3) {
        let (axes, is_local) = self.axes_of(operation);
        let limit = along(axis, is_local);
        (limit, limit.direction(axis, &axes))
    }

    /// What gives the local axes of an operation, and whether it follows them.
    ///
    /// # Arguments
    ///
    /// * `operation` - The operation.
    fn axes_of(&self, operation: &str) -> (Affine3A, bool) {
        match self.object.filter(|_| operation == "mesh.resize") {
            Some(object) => (object, true),
            None => (self.axes, self.is_local),
        }
    }

    /// A point in a direction from the center.
    ///
    /// # Arguments
    ///
    /// * `way` - The direction, of length 1.
    /// * `far` - How far, on the screen.
    fn at(&self, way: Vec3, far: f32) -> Vec3 {
        self.center + way * far * self.unit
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

    /// The square that follows two axes at once. `None` if it is seen from its side.
    ///
    /// # Arguments
    ///
    /// * `operation` - What it starts.
    /// * `axis` - The number of the other axis.
    fn plane(&self, operation: &'static str, axis: usize) -> Option<Handle> {
        const MIDDLE: f32 = 34.0;
        const HALF: f32 = 8.0;
        const FLATTEST: f32 = 0.2;
        let (axes, is_local) = self.axes_of(operation);
        let limit = HeldAxis {
            is_plane: true,
            ..along(axis, is_local)
        };
        let [across, up] = [1, 2].map(|by| limit.direction((axis + by) % 3, &axes));
        let normal = across.cross(up).normalize_or_zero();
        if normal.dot(self.eye).abs() < FLATTEST {
            return None;
        }
        let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        let corners = corners.map(|(x, y)| {
            let place = across * (MIDDLE + x * HALF) + up * (MIDDLE + y * HALF);
            self.center + place * self.unit
        });
        Some(self.handle(operation, Shape::Area(corners.to_vec()), Some(limit)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Quat;

    fn gizmo() -> Gizmo {
        Gizmo {
            center: Vec3::ZERO,
            axes: Affine3A::IDENTITY,
            object: None,
            eye: Vec3::ONE.normalize(),
            unit: 0.01,
            is_local: false,
        }
    }

    #[test]
    fn handles_that_go_to_the_eye_are_left_out() {
        let mut gizmo = gizmo();
        let counts = |gizmo: &Gizmo| {
            let operations = ["mesh.move", "mesh.rotate", "mesh.resize"].map(Some);
            let [moves, turns, sizes] = operations.map(|it| gizmo.handles_of(it).len());
            [moves, turns, sizes, gizmo.handles_of(None).len()]
        };
        assert_eq!(counts(&gizmo), [7, 4, 7, 10]);
        gizmo.eye = Vec3::Z;
        assert_eq!(counts(&gizmo), [4, 4, 4, 8]);
    }

    #[test]
    fn an_object_only_grows_along_its_own_axes() {
        let gizmo = Gizmo {
            object: Some(Affine3A::from_quat(Quat::from_rotation_z(1.0))),
            ..gizmo()
        };
        let handles = gizmo.handles_of(None).into_iter();
        for handle in handles.filter(|handle| handle.motion.limit.is_some()) {
            let limit = handle.motion.limit.unwrap();
            assert_eq!(limit.is_local, handle.motion.operation == "mesh.resize");
        }
    }

    #[test]
    fn a_stem_ends_with_a_button() {
        let stem = gizmo().stem(Vec3::Y, 11.0);
        assert_eq!(stem.grip(), Vec3::Y * 0.74);
        assert!(stem.motion.is_straight);
        assert!(!gizmo().stem(Vec3::ONE.normalize(), 11.0).motion.is_straight);
    }
}
