use editor_api::ActionSettings;
use editor_api::egui::{Key, Pos2, Ui};
use editor_api::ui_kit::{Icon, tr};
use engine_api::ResourceMap;
use engine_api::ecs::Resource;
use glam::{Mat3, Vec3};
use modeling_editor_types::{
    MeshInView, MeshTool, MeshToolContext, MeshToolLook, Operate, Sketch, ToolStep, WorkOn,
};
use scene_editor_types::Projection;
use serde_json::json;

/// Cuts the selection along a plane, that the user draws as a line.
pub struct BisectTool;

/// Where the line starts on the screen.
#[derive(Resource)]
#[resource(id = "cut_tools.bisect")]
struct Start(Pos2);

impl MeshTool for BisectTool {
    fn look(&self) -> MeshToolLook {
        let look = MeshToolLook::new("cut_tools.bisect", "Cut in two", Icon::Bisect, 110);
        look.only_on(WorkOn::Mesh)
    }

    fn leave(&self, session: &mut ResourceMap) {
        session.remove::<Start>();
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut MeshToolContext) -> ToolStep {
        let help = tr("Drag a line over the selection. Escape cancels.");
        ctx.hint(ui, tr("Cut in two"), help);
        let start = ctx.tool.session.remove::<Start>();
        let Some(Start(start)) = start else {
            let Some(start) = ctx.press(ui, false) else {
                return ToolStep::Waits;
            };
            ctx.tool.session.insert(Start(start));
            return ToolStep::Busy;
        };
        let (Some(edited), Some(end)) = (&ctx.edited, ui.input(|it| it.pointer.latest_pos()))
        else {
            return ToolStep::Done;
        };
        if ui.input(|input| input.key_pressed(Key::Escape)) {
            return ToolStep::Done;
        }
        Sketch::new(ui, ctx.tool, Sketch::DRAWN).on_screen([start, end]);
        if ui.input(|input| input.pointer.primary_down()) {
            ctx.tool.session.insert(Start(start));
            return ToolStep::Busy;
        }
        if let Some(action) = cut(edited, ctx.tool.projection, [start, end]) {
            ctx.tool.commands.act(&action);
        }
        ToolStep::Done
    }
}

/// What cuts along a line of the screen. `None` if it is too short to mean something.
///
/// # Arguments
///
/// * `edited` - The mesh.
/// * `projection` - How the view shows the world.
/// * `line` - The ends of the line.
fn cut(edited: &MeshInView, projection: &Projection, line: [Pos2; 2]) -> Option<Operate> {
    const SHORTEST: f32 = 4.0;
    let [start, end] = line;
    if start.distance(end) < SHORTEST {
        return None;
    }
    let depth = Vec3::from(edited.place.translation);
    let ahead = || {
        let start = projection.ray(start);
        start.origin + start.direction * start.start.max(1.0)
    };
    let depth = projection.point(depth).map_or_else(ahead, |_| depth);
    let from = projection.level_with(start, depth)?;
    let to = projection.level_with(end, depth)?;
    let normal = (to - from).cross(projection.ray(start).direction);
    let normal = (Mat3::from(edited.place.matrix3).transpose() * normal).try_normalize()?;
    let point = edited.place.inverse().transform_point3(from);
    let settings = json!({ "point": point, "normal": normal });
    Some(Operate {
        object: Some(edited.object),
        kind: "mesh.bisect".to_owned(),
        settings: ActionSettings(settings),
        ..Operate::default()
    })
}
