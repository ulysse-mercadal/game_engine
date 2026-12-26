use crate::handle::{Handle, Shape, along, color_of, on_screen, ring, use_handles};
use crate::selected::{Known, Selected};
use editor_api::egui::Ui;
use editor_api::ui_kit::{Icon, tr};
use engine_api::ResourceMap;
use glam::{Affine3A, Vec3};
use modeling_editor_types::{
    HeldAxis, MeshTool, MeshToolContext, MeshToolLook, Sketch, StartMotion, ToolStep, sections,
};
use scene_editor_types::ToolSettings;

/// Handles that move, turn or resize what is selected.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GizmoTool {
    Move,
    Rotate,
    Resize,
    /// All of them at once.
    All,
}

impl GizmoTool {
    /// The operation of its handles. `None` for all of them.
    fn operation(self) -> Option<&'static str> {
        match self {
            Self::Move => Some("mesh.move"),
            Self::Rotate => Some("mesh.rotate"),
            Self::Resize => Some("mesh.resize"),
            Self::All => None,
        }
    }

    /// How to use it, in English.
    fn help(self) -> &'static str {
        match self {
            Self::Move => "Drag an arrow to move along an axis, or the center to go anywhere.",
            Self::Rotate => {
                "Drag a circle to turn around an axis, or the large one to turn in the view."
            }
            Self::Resize => {
                "Drag a point to resize along an axis, or the circle to resize everything."
            }
            Self::All => "Arrows move, circles turn, points resize along an axis.",
        }
    }
}

impl MeshTool for GizmoTool {
    fn look(&self) -> MeshToolLook {
        let (id, label, icon, order) = match self {
            Self::Move => ("transform_tools.move", "Move", Icon::Move, 10),
            Self::Rotate => ("transform_tools.rotate", "Rotate", Icon::Rotate, 20),
            Self::Resize => ("transform_tools.resize", "Resize", Icon::Scale, 30),
            Self::All => ("transform_tools.gizmo", "All in one", Icon::Transform, 50),
        };
        let look = MeshToolLook::new(id, label, icon, &sections::TRANSFORM, order).selects();
        match self {
            Self::Move => look.does("mesh.move", &["offset"]),
            Self::Rotate => look.does("mesh.rotate", &["angle", "axis", "center", "stretch"]),
            Self::Resize => look.does("mesh.resize", &["factors", "center"]),
            Self::All => look,
        }
    }

    fn leave(&self, session: &mut ResourceMap) {
        session.remove::<Known>();
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut MeshToolContext) -> ToolStep {
        ctx.hint(ui, tr(self.look().label), tr(self.help()));
        let is_local = ctx.tool.session.get_or_default::<ToolSettings>().is_local;
        let Some(selected) = Selected::of(ctx) else {
            return ToolStep::Waits;
        };
        let Some(unit) = on_screen(ctx.tool, selected.center, 1.0) else {
            return ToolStep::Waits;
        };
        let gizmo = Gizmo {
            center: selected.center,
            place: selected.place,
            eye: -ctx.tool.projection.forward(),
            unit,
            is_local,
            grows_local: is_local || ctx.edited.is_none(),
        };
        use_handles(ui, ctx, &gizmo.handles_of(self.operation()))
    }
}

/// The radius of the circles, on the screen.
const RING: f32 = 74.0;

/// Where the handles are.
struct Gizmo {
    center: Vec3,
    /// Of the object that gives the local axes.
    place: Affine3A,
    /// Towards the user.
    eye: Vec3,
    /// The length in the world of a point of the screen.
    unit: f32,
    is_local: bool,
    /// Whether sizes are along the local axes. An object has no others.
    grows_local: bool,
}

impl Gizmo {
    /// The handles of an operation, or every one.
    ///
    /// # Arguments
    ///
    /// * `operation` - The operation. `None` for every one.
    fn handles_of(&self, operation: Option<&str>) -> Vec<Handle> {
        let mut handles = self.handles();
        if let Some(operation) = operation {
            handles.retain(|handle| handle.motion.operation == operation);
        }
        if operation == Some("mesh.resize") {
            let around = ring(self.center, self.eye, RING * self.unit, None);
            handles.push(self.handle("mesh.resize", Shape::Path(around), None));
        }
        handles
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
            self.handle("mesh.move", Shape::Dot(self.center), None),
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
            },
        }
    }

    /// The arrow that moves along an axis, and the point that resizes along it. Nothing if the axis goes
    /// straight to the user.
    ///
    /// # Arguments
    ///
    /// * `axis` - The number of the axis.
    fn line(&self, axis: usize) -> Vec<Handle> {
        const POINT: f32 = 56.0;
        const ARROW: [f32; 2] = [82.0, 112.0];
        const SHORTEST: f32 = 0.1;
        let [moves, grows] = [self.is_local, self.grows_local].map(|is_local| {
            let limit = along(axis, is_local);
            let way = limit.direction(axis, &self.place);
            (way.cross(self.eye).length() >= SHORTEST).then_some((limit, way))
        });
        let at = |way: Vec3, far: f32| self.center + way * far * self.unit;
        let moves = moves.map(|(limit, way)| {
            let arrow = Shape::Arrow(ARROW.map(|far| at(way, far)));
            self.handle("mesh.move", arrow, Some(limit))
        });
        let grows = grows.map(|(limit, way)| {
            let point = Shape::Dot(at(way, POINT));
            self.handle("mesh.resize", point, Some(limit))
        });
        moves.into_iter().chain(grows).collect()
    }

    /// The square that moves everything except along an axis. `None` if it is seen from its side.
    ///
    /// # Arguments
    ///
    /// * `axis` - The number of the axis.
    fn plane(&self, axis: usize) -> Option<Handle> {
        const MIDDLE: f32 = 32.0;
        const HALF: f32 = 7.0;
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
        assert_eq!(counts, [7, 4, 4]);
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
