use crate::handle::{Handle, Shape, along, color_of, on_screen, ring, use_handles};
use crate::selected::{Known, Selected};
use editor_api::egui::Ui;
use editor_api::ui_kit::{Icon, tr};
use engine_api::ResourceMap;
use glam::{Affine3A, Vec3};
use modeling_editor_types::{
    HeldAxis, MeshTool, MeshToolContext, MeshToolLook, Sketch, StartMotion, ToolStep,
};
use scene_editor_types::ToolSettings;

/// Handles that move, turn and resize what is selected, all at once.
pub struct GizmoTool;

impl MeshTool for GizmoTool {
    fn look(&self) -> MeshToolLook {
        let look = MeshToolLook::new("transform_tools.gizmo", "All in one", Icon::Transform, 20);
        look.selects()
    }

    fn leave(&self, session: &mut ResourceMap) {
        session.remove::<Known>();
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut MeshToolContext) -> ToolStep {
        let help = tr("Arrows move, circles turn, points resize along an axis.");
        ctx.hint(ui, tr("All in one"), help);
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
        use_handles(ui, ctx, &gizmo.handles())
    }
}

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
    /// Every handle, those that are the hardest to press at the end.
    fn handles(&self) -> Vec<Handle> {
        /// The radius of the circles, on the screen.
        const RING: f32 = 74.0;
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
        gizmo.eye = Vec3::Z;
        assert_eq!(gizmo.handles().len(), 10);
    }
}
