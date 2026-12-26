//! The box that shows how to use the tool that the user holds.

use crate::display::{Display, show_lessons};
use crate::keys;
use crate::last_operation::hold_shortcuts;
use crate::lesson_play::{Frame, Play};
use crate::operations::Choice;
use crate::pipeline;
use crate::state::Modeling;
use edit_mesh_types::{Domain, EditMesh, EditableMesh, StoredMesh};
use editor_api::egui::epaint::RectShape;
use editor_api::egui::{
    Align, Color32, Label, Layout, Pos2, Rect, Response, RichText, Role, Sense, Shape, Stroke, Ui,
    UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};
use editor_api::ui_kit::{Icon, Theme, icon_button, round_toggle, semibold, size, tr};
use editor_api::{PanelContext, ViewRequest};
use engine_api::ecs::{Entity, World};
use engine_api::{Assets, ResourceMap};
use glam::Vec3;
use light_types::DirectionalLight;
use modeling_editor_types::{Lesson, MODELING, Sketch, color_of};
use modeling_types::{EditedMesh, MeshDetails};
use render_api::Pipeline;
use scene_editor_types::{BoxSide, ViewBox};
use scene_types::{GlobalTransform, MeshInstance, Transform};
use std::sync::Arc;

/// The name of the cube in the world of the example.
const CUBE: &str = "lesson";

/// Plays the [`Lesson`] of the tool that the user holds, until they close it.
pub struct LessonBox {
    picture: Arc<Pipeline>,
    cage: Arc<Pipeline>,
}

impl Default for LessonBox {
    fn default() -> Self {
        Self {
            picture: pipeline(include_str!("lesson.json")),
            cage: pipeline(include_str!("cage.json")),
        }
    }
}

impl ViewBox for LessonBox {
    fn workspace(&self) -> Option<&str> {
        Some(MODELING)
    }

    fn side(&self) -> BoxSide {
        BoxSide::Left
    }

    fn is_shown(&self, ctx: &PanelContext) -> bool {
        let display = ctx.session.get::<Display>();
        display.is_some_and(|display| display.lessons) && held(ctx.session).is_some()
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut PanelContext) {
        let Some((choice, name, lesson)) = held(ctx.session) else {
            return;
        };
        let theme = Theme::of(ui);
        ui.horizontal(|ui| {
            let title = RichText::new(tr(name)).font(semibold(12.0));
            ui.add(Label::new(title.color(theme.text)).selectable(false));
            let keys = RichText::new(keys::name(ui, &choice.entry.shortcuts)).size(12.0);
            ui.add(Label::new(keys.color(theme.muted)).selectable(false));
            let close = tr("Hide the example");
            let space = vec2(ui.available_width(), ui.available_height());
            let layout = Layout::right_to_left(Align::Center);
            let button = |ui: &mut Ui| icon_button(ui, Icon::Close, close);
            let button = ui.allocate_ui_with_layout(space, layout, button).inner;
            if button.clicked() {
                show_lessons(ui, ctx, false);
            }
        });
        let picture = self.play(ui, ctx, &choice, lesson);
        if bulb(ui, &picture) {
            for line in lesson.lines {
                ui.label(RichText::new(tr(line)).size(12.0).color(theme.secondary));
            }
        }
        if ui.ui_contains_pointer() {
            hold_shortcuts(ctx);
        }
    }
}

impl LessonBox {
    /// The moving picture. Returns where it is.
    ///
    /// # Arguments
    ///
    /// * `ui` - The box.
    /// * `ctx` - What the editor gives to the box.
    /// * `choice` - The operation of the tool.
    /// * `lesson` - What to show of it.
    fn play(
        &self,
        ui: &mut Ui,
        ctx: &mut PanelContext,
        choice: &Choice,
        lesson: Lesson,
    ) -> Response {
        const RATIO: f32 = 0.62;
        const ROUND: f32 = 6.0;
        let width = ui.available_width();
        let (area, response) = ui.allocate_exact_size(vec2(width, width * RATIO), Sense::hover());
        let play = ctx.session.remove::<Play>();
        let mut play = Play::go_on(play, ui, choice, lesson);
        let frame = play.frame(ui, ctx.world, choice, lesson, area);
        ctx.session.insert(play);
        let Some(frame) = frame else {
            return response;
        };
        response.widget_info(|| WidgetInfo::labeled(Role::Image, true, tr("Example of the tool")));
        let scale = ui.pixels_per_point();
        let size = [area.width(), area.height()].map(|side| (side * scale).round() as u32);
        let mut request = ViewRequest::new(size, Some(*frame.projection.eye()));
        request.pipeline = Some(self.picture.clone());
        request.overlays = vec![self.cage.clone()];
        let mesh = frame.mesh.clone();
        let selects = match lesson.selects {
            Domain::Vertex => Domain::Vertex,
            _ => Domain::Edge,
        };
        let texture = ctx.view.draw_stage(CUBE, request, move |world, settings| {
            if let Some(object) = put(world, mesh) {
                settings.insert(EditedMesh {
                    object,
                    selects,
                    sees_through: false,
                    scale,
                    details: MeshDetails::default(),
                    findings: None,
                });
            }
        });
        if let Some(texture) = texture {
            let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            let image = RectShape::filled(area, ROUND, Color32::WHITE);
            ui.painter().add(image.with_texture(texture, whole));
            show(ui, area, &frame);
        }
        response
    }
}

/// A button in the corner of the picture while the mouse is over it, that shows or hides what there is to know
/// about the tool. Returns whether it is shown.
///
/// # Arguments
///
/// * `ui` - The box.
/// * `picture` - Where the picture is.
fn bulb(ui: &mut Ui, picture: &Response) -> bool {
    const MARGIN: f32 = 4.0;
    let corner = picture.rect.right_bottom() - Vec2::splat(MARGIN);
    let place = Rect::from_min_max(corner - Vec2::splat(size::ROW), corner);
    let id = ui.scope_id().with("bulb");
    let is_open = ui.data(|data| data.get_temp::<bool>(id)).unwrap_or(false);
    let is_seen = is_open || ui.rect_contains_pointer(picture.rect);
    let mut corner = ui.new_child(UiBuilder::new().max_rect(place));
    corner.set_opacity(if is_seen { 1.0 } else { 0.0 });
    let name = tr("How to use this tool");
    let is_clicked = round_toggle(&mut corner, Icon::PointLight, name, is_open).clicked();
    let is_open = is_open != is_clicked;
    ui.data_mut(|data| data.insert_temp(id, is_open));
    is_open
}

/// The operation that the user holds as a tool, the name of this tool, and what shows how to use it. `None` if there is nothing to show.
///
/// # Arguments
///
/// * `session` - What has the tool.
fn held(session: &ResourceMap) -> Option<(Choice, &'static str, Lesson)> {
    let choice = session.get::<Modeling>()?.held_operation.as_ref()?;
    let tool = choice.entry.tool.as_ref()?;
    Some((choice.clone(), tool.label, tool.lesson?))
}

/// Puts the cube of the example in its world, with a light. Returns it, or `None` if the world has no room.
///
/// # Arguments
///
/// * `world` - The world. It is empty the first time.
/// * `mesh` - What the cube looks like now.
fn put(world: &mut World, mesh: Arc<EditMesh>) -> Option<Entity> {
    const SUN: Vec3 = Vec3::new(-0.5, -1.0, -0.7);
    let known = {
        let cubes = world.query::<(Entity, &EditableMesh)>();
        cubes.iter().map(|(entity, _)| entity).next()
    };
    let object = match known {
        Some(object) => object,
        None => {
            let sun = Transform::default().looking_at(SUN).affine();
            let sun = GlobalTransform { affine: sun };
            world.spawn((DirectionalLight::default(), sun)).ok()?;
            let source = EditableMesh {
                path: CUBE.to_owned(),
            };
            let look = MeshInstance {
                mesh: CUBE.to_owned(),
                ..MeshInstance::default()
            };
            world
                .spawn((source, look, GlobalTransform::default()))
                .ok()?
        }
    };
    let mut assets = world.resource_mut::<Assets>()?;
    let old = assets.get::<StoredMesh>(CUBE);
    if old.is_none_or(|old| !Arc::ptr_eq(&old.0, &mesh)) {
        let part = mesh.parts().into_iter().next()?;
        assets.insert(CUBE, part.mesh);
        assets.insert(CUBE, StoredMesh(mesh));
    }
    Some(object)
}

/// Draws the handles, the mouse and what it gives over the picture.
///
/// # Arguments
///
/// * `ui` - The box.
/// * `area` - Where the picture is.
/// * `frame` - What happens now.
fn show(ui: &Ui, area: Rect, frame: &Frame) {
    let painter = ui.painter_at(area);
    let sketch = |color| Sketch::over(painter.clone(), &frame.projection, color);
    for (axis, line) in &frame.axes {
        sketch(color_of(*axis)).line(*line);
    }
    for (index, handle) in frame.handles.iter().enumerate() {
        let is_lit = frame.lit == Some(index);
        handle.show(&sketch(handle.color_when(is_lit)));
    }
    if let Some(on_edge) = &frame.on_edge {
        on_edge.show(&sketch(Sketch::DRAWN));
    }
    if let Some((place, value)) = &frame.value {
        sketch(Sketch::STILL).text_on_screen(*place, value);
    }
    if frame.is_pressed {
        let ring = Stroke::new(2.0, Sketch::DRAWN);
        painter.circle_stroke(frame.pointer, 8.0, ring);
    }
    painter.extend(mouse(frame.pointer));
}

/// The arrow of a mouse. It is not a single shape because it has a hollow.
///
/// # Arguments
///
/// * `tip` - What it points at.
fn mouse(tip: Pos2) -> [Shape; 3] {
    let [low, hollow, right] = [(0.0, 15.0), (4.2, 11.3), (10.6, 10.6)];
    let [low, hollow, right] = [low, hollow, right].map(|(x, y)| tip + vec2(x, y));
    let part =
        |corners: [Pos2; 3]| Shape::convex_polygon(corners.to_vec(), Color32::WHITE, Stroke::NONE);
    let around = vec![tip, low, hollow, right];
    [
        part([tip, low, hollow]),
        part([tip, hollow, right]),
        Shape::closed_line(around, Stroke::new(1.2, Color32::BLACK)),
    ]
}
