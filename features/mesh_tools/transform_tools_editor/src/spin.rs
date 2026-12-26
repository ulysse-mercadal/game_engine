use crate::lessons;
use editor_api::egui::Ui;
use editor_api::ui_kit::{Icon, tr};
use glam::Vec3;
use modeling_editor_types::{
    Cursor, Gizmo, Handle, MeshTool, MeshToolContext, MeshToolLook, Shape, StartMotion, ToolStep,
    WorkOn, along, color_of, on_screen, ring, sections, use_handles,
};

/// The radius of the circles, on the screen.
const RADIUS: f32 = 90.0;

/// Circles around the cursor, that extrude the selection several times around an axis.
pub struct SpinTool;

impl MeshTool for SpinTool {
    fn look(&self) -> MeshToolLook {
        let look = MeshToolLook::new(
            "transform_tools.spin",
            "Spin",
            Icon::Spin,
            &sections::BUILD,
            50,
        );
        let look = look.does("mesh.spin", &["angle", "axis", "center", "stretch"]);
        look.only_on(WorkOn::Mesh)
            .selects()
            .taught_by(lessons::SPIN)
    }

    fn handles(&self, gizmo: &Gizmo, _: [Vec3; 2]) -> Vec<Handle> {
        circles(gizmo.center, RADIUS * gizmo.unit, gizmo.eye).into()
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut MeshToolContext) -> ToolStep {
        let help = tr("Drag a circle to extrude the selection around the cursor.");
        ctx.hint(ui, tr("Spin"), help);
        let center = ctx.tool.session.get_or_default::<Cursor>().0;
        let Some(radius) = on_screen(ctx.tool, center, RADIUS) else {
            return ToolStep::Waits;
        };
        let eye = -ctx.tool.projection.forward();
        use_handles(ui, ctx, &circles(center, radius, eye))
    }
}

/// The circles around a point, one for each axis.
///
/// # Arguments
///
/// * `center` - The point.
/// * `radius` - Their radius, in the world.
/// * `eye` - Towards the user.
fn circles(center: Vec3, radius: f32, eye: Vec3) -> [Handle; 3] {
    [0, 1, 2].map(|axis| {
        let around = along(axis, false).direction(axis, &Default::default());
        Handle {
            shape: Shape::Path(ring(center, around, radius, Some(eye))),
            color: color_of(axis),
            motion: StartMotion {
                operation: "mesh.spin",
                center: Some(center),
                limit: Some(along(axis, false)),
                is_straight: false,
            },
        }
    })
}
