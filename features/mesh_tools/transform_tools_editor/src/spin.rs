use editor_api::egui::Ui;
use editor_api::ui_kit::{Icon, tr};
use modeling_editor_types::{
    Cursor, Handle, MeshTool, MeshToolContext, MeshToolLook, Shape, StartMotion, ToolStep, WorkOn,
    along, color_of, on_screen, ring, sections, use_handles,
};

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
        look.only_on(WorkOn::Mesh).selects()
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut MeshToolContext) -> ToolStep {
        const RADIUS: f32 = 90.0;
        let help = tr("Drag a circle to extrude the selection around the cursor.");
        ctx.hint(ui, tr("Spin"), help);
        let center = ctx.tool.session.get_or_default::<Cursor>().0;
        let Some(radius) = on_screen(ctx.tool, center, RADIUS) else {
            return ToolStep::Waits;
        };
        let eye = -ctx.tool.projection.forward();
        let circle = |axis: usize| {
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
        };
        use_handles(ui, ctx, &[0, 1, 2].map(circle))
    }
}
