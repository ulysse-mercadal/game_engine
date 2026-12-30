use crate::lessons;
use edit_mesh_types::EditMesh;
use editor_api::egui::{Key, Pos2, Ui};
use editor_api::ui_kit::Icon;
use engine_api::ResourceMap;
use engine_api::ecs::Resource;
use glam::{Affine3A, Mat3, Vec3};
use modeling_editor_types::{
    Drawn, MeshTool, MeshToolContext, MeshToolLook, Sketch, ToolChoices, ToolStep, WorkOn,
    families, sections,
};
use scene_editor_types::Projection;
use serde_json::{Value, json};

const ID: &str = "cut_tools.bisect";
const OPERATION: &str = "mesh.bisect";

/// Cuts the selection along a plane, that the user draws as a line.
pub struct BisectTool;

/// Where the line starts on the screen.
#[derive(Resource)]
#[resource(id = "cut_tools.bisect")]
struct Start(Pos2);

impl MeshTool for BisectTool {
    fn look(&self) -> MeshToolLook {
        let look = MeshToolLook::new(ID, "Cut in two", Icon::Bisect, &sections::CUT, 40);
        look.does(OPERATION, &["point", "normal", "seen_from"])
            .only_on(WorkOn::Mesh)
            .in_family(&families::CUT)
            .taught_by(lessons::BISECT)
    }

    fn drawn(&self, _: &EditMesh, places: &[Vec3], projection: &Projection) -> Option<Drawn> {
        let [start, end] = places else {
            return None;
        };
        let line = [projection.point(*start)?, projection.point(*end)?];
        plane(&Affine3A::IDENTITY, projection, line).map(Drawn::Settings)
    }

    fn leave(&self, session: &mut ResourceMap) {
        session.remove::<Start>();
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut MeshToolContext) -> ToolStep {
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
        if let Some(mut settings) = plane(&edited.place, ctx.tool.projection, [start, end]) {
            let choices = ctx.tool.session.get_or_default::<ToolChoices>();
            choices.fill(ID, &mut settings);
            let action = edited.operate(OPERATION, settings);
            ctx.tool.commands.act(&action);
        }
        ToolStep::Done
    }
}

/// The settings of the plane that goes through a line of the screen. `None` if it is too short to mean something.
///
/// # Arguments
///
/// * `place` - Where the object of the mesh is.
/// * `projection` - How the view shows the world.
/// * `line` - The ends of the line.
fn plane(place: &Affine3A, projection: &Projection, line: [Pos2; 2]) -> Option<Value> {
    const SHORTEST: f32 = 4.0;
    let [start, end] = line;
    if start.distance(end) < SHORTEST {
        return None;
    }
    let depth = Vec3::from(place.translation);
    let ahead = || {
        let start = projection.ray(start);
        start.origin + start.direction * start.start.max(1.0)
    };
    let depth = projection.point(depth).map_or_else(ahead, |_| depth);
    let from = projection.level_with(start, depth)?;
    let to = projection.level_with(end, depth)?;
    let normal = (to - from).cross(projection.ray(start).direction);
    let normal = (Mat3::from(place.matrix3).transpose() * normal).try_normalize()?;
    let to_mesh = place.inverse();
    let eye = projection.eye_place();
    let seen_from = json!({
        "eye": eye.map(|eye| to_mesh.transform_point3(eye)),
        "direction": to_mesh.transform_vector3(projection.forward()),
    });
    Some(json!({
        "point": to_mesh.transform_point3(from),
        "normal": normal,
        "seen_from": seen_from,
    }))
}
