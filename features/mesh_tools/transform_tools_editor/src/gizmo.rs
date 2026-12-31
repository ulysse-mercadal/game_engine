use crate::lessons;
use crate::selected::{Known, Selected};
use editor_api::egui::Ui;
use editor_api::ui_kit::Icon;
use engine_api::ResourceMap;
use glam::Vec3;
use modeling_editor_types::{
    Gizmo, Handle, MeshTool, MeshToolContext, MeshToolLook, ToolStep, families, on_screen,
    sections, use_handles,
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
            Self::Move | Self::All => look.does("mesh.move", &["offset"]),
            Self::Rotate => look.does("mesh.rotate", &["angle", "axis", "center", "stretch"]),
            Self::Resize => look
                .in_family(&families::SIZE)
                .does("mesh.resize", &["factors", "center"]),
        }
        .taught_by(match self {
            Self::Move => lessons::MOVE,
            Self::Rotate => lessons::ROTATE,
            Self::Resize => lessons::RESIZE,
            Self::All => lessons::ALL,
        })
    }

    fn handles(&self, gizmo: &Gizmo, _: [Vec3; 2]) -> Vec<Handle> {
        gizmo.handles_of(self.operation())
    }

    fn leave(&self, session: &mut ResourceMap) {
        session.remove::<Known>();
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut MeshToolContext) -> ToolStep {
        let axes = ctx.tool.session.get_or_default::<ToolSettings>().axes;
        let Some(selected) = Selected::of(ctx) else {
            return ToolStep::Waits;
        };
        let Some(unit) = on_screen(ctx.tool, selected.center, 1.0) else {
            return ToolStep::Waits;
        };
        let gizmo = Gizmo {
            center: selected.center,
            axes: selected.axes,
            object: selected.object,
            eye: -ctx.tool.projection.forward(),
            unit,
            is_local: axes.is_local(),
        };
        let handles = self.handles(&gizmo, [selected.center; 2]);
        use_handles(ui, ctx, &handles)
    }
}
