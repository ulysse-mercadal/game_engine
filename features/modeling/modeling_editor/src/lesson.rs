//! The card that shows how to use a tool, and the box of the one that the user holds.

use crate::cursor_tool::mark;
use crate::display::{Display, LessonBeside, show_lessons};
use crate::keys;
use crate::last_operation::hold_shortcuts;
use crate::lesson_example::Example;
use crate::lesson_play::{Frame, Play};
use crate::pipeline;
use crate::wrap::arrow;
use edit_mesh_types::{Domain, EditMesh, EditableMesh, StoredMesh};
use editor_api::egui::epaint::RectShape;
use editor_api::egui::{
    Align, Color32, Label, Layout, Rect, RichText, Role, Sense, Shape, Stroke, Ui, WidgetInfo,
    pos2, vec2,
};
use editor_api::ui_kit::{Icon, Theme, icon_button, key_cap, semibold, size, tr};
use editor_api::{PanelContext, ViewRequest};
use engine_api::Assets;
use engine_api::ecs::{Entity, World};
use glam::Vec3;
use light_types::DirectionalLight;
use modeling_editor_types::{Lesson, MODELING, Sketch, Switch, color_of};
use modeling_types::{EditedMesh, MeshDetails};
use render_api::Pipeline;
use scene_editor_types::{BoxSide, Projection, ViewBox};
use scene_types::{GlobalTransform, MeshInstance, Transform};
use std::sync::Arc;

/// The name of the cube in the world of the example.
const CUBE: &str = "lesson";

/// What draws the examples of the tools: the one that the user holds, or the one under the mouse.
#[derive(Clone)]
pub struct LessonCard {
    picture: Arc<Pipeline>,
    cage: Arc<Pipeline>,
}

impl Default for LessonCard {
    fn default() -> Self {
        Self {
            picture: pipeline(include_str!("lesson.json")),
            cage: pipeline(include_str!("cage.json")),
        }
    }
}

/// Plays the [`Lesson`] of the tool that the user holds, or of the operation that they started with a key, until
/// they close it. A round button is then there instead, to open it again. It hides while the one of another tool is
/// beside the list of the tools.
pub struct LessonBox(pub LessonCard);

impl ViewBox for LessonBox {
    fn workspace(&self) -> Option<&str> {
        Some(MODELING)
    }

    fn side(&self) -> BoxSide {
        BoxSide::Left
    }

    fn is_shown(&self, ctx: &PanelContext) -> bool {
        let beside = ctx.session.get::<LessonBeside>();
        beside.is_none_or(|beside| !beside.0) && Example::of_used(ctx).is_some()
    }

    fn has_panel(&self, ctx: &PanelContext) -> bool {
        let display = ctx.session.get::<Display>();
        display.is_some_and(|display| display.lessons)
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut PanelContext) {
        if !self.has_panel(ctx) {
            if help_button(ui) {
                show_lessons(ui, ctx, true);
            }
            return;
        }
        let Some(example) = Example::of_used(ctx) else {
            return;
        };
        if self.0.show(ui, ctx, &example, true) {
            show_lessons(ui, ctx, false);
        }
        if ui.ui_contains_pointer() {
            hold_shortcuts(ctx);
        }
    }
}

/// A round button that opens the example of the tool. Returns whether the user clicks it.
///
/// # Arguments
///
/// * `ui` - Where to draw.
fn help_button(ui: &mut Ui) -> bool {
    const SIZE: f32 = 40.0;
    const ICON: f32 = 20.0;
    let theme = Theme::of(ui);
    let name = tr("Show how the tool works");
    let (area, response) = ui.allocate_exact_size(vec2(SIZE, SIZE), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    let fill = match response.hovered() {
        true => theme.green_hover,
        false => theme.green,
    };
    ui.painter().circle_filled(area.center(), SIZE / 2.0, fill);
    Icon::Help.paint(ui, area.center(), ICON, theme.on_green);
    response.on_hover_text(name).clicked()
}

impl LessonCard {
    /// Draws the name of the tool, its example, what it does and its keys. Returns whether the user closes it.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `ctx` - What the editor gives to the box.
    /// * `example` - What to show.
    /// * `can_close` - Whether there is a button that closes it.
    pub fn show(
        &self,
        ui: &mut Ui,
        ctx: &mut PanelContext,
        example: &Example,
        can_close: bool,
    ) -> bool {
        let is_closed = heading(ui, example, can_close);
        self.play(ui, ctx, example);
        help(ui, &example.lesson, example.switches());
        is_closed
    }
}

/// The name of the tool with its key. Returns whether the user closes the example.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `example` - What is shown.
/// * `can_close` - Whether there is a button that closes it.
fn heading(ui: &mut Ui, example: &Example, can_close: bool) -> bool {
    let theme = Theme::of(ui);
    let line = vec2(ui.available_width(), size::ROW);
    let layout = Layout::left_to_right(Align::Center);
    let shown = ui.allocate_ui_with_layout(line, layout, |ui| {
        let title = RichText::new(tr(example.name)).font(semibold(13.0));
        ui.add(Label::new(title.color(theme.text)).selectable(false));
        key_cap(ui, &keys::name(ui, example.shortcuts()));
        if !can_close {
            return false;
        }
        let space = vec2(ui.available_width(), ui.available_height());
        let layout = Layout::right_to_left(Align::Center);
        let button = |ui: &mut Ui| icon_button(ui, Icon::Close, tr("Hide the example"));
        let button = ui.allocate_ui_with_layout(space, layout, button).inner;
        button.clicked()
    });
    shown.inner
}

impl LessonCard {
    /// The height of the pictures, for a width of 1.
    pub const RATIO: f32 = 0.58;

    /// The moving picture.
    ///
    /// # Arguments
    ///
    /// * `ui` - The box.
    /// * `ctx` - What the editor gives to the box.
    /// * `example` - What to show.
    fn play(&self, ui: &mut Ui, ctx: &mut PanelContext, example: &Example) {
        let width = ui.available_width();
        let (area, response) =
            ui.allocate_exact_size(vec2(width, width * Self::RATIO), Sense::hover());
        let play = ctx.session.remove::<Play>();
        let mut play = Play::go_on(play, ui, example);
        let frame = play.frame(ui, example, area);
        ctx.session.insert(play);
        let Some(frame) = frame else {
            return;
        };
        response.widget_info(|| WidgetInfo::labeled(Role::Image, true, tr("Example of the tool")));
        let selects = match example.lesson.selects {
            Domain::Vertex => Domain::Vertex,
            _ => Domain::Edge,
        };
        let stage = Stage {
            name: CUBE,
            area,
            selects,
        };
        if self.draw(ui, ctx, &stage, &frame.projection, frame.mesh.clone()) {
            show(ui, area, &frame);
        }
    }

    /// Draws a mesh with its edges. Returns whether it is there: the first picture takes some time.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `ctx` - What the editor gives to a panel.
    /// * `stage` - What the picture is for.
    /// * `projection` - How the picture shows the mesh.
    /// * `mesh` - The mesh.
    pub fn draw(
        &self,
        ui: &Ui,
        ctx: &mut PanelContext,
        stage: &Stage,
        projection: &Projection,
        mesh: Arc<EditMesh>,
    ) -> bool {
        const ROUND: f32 = 6.0;
        let (name, area, selects) = (stage.name, stage.area, stage.selects);
        let scale = ui.pixels_per_point();
        let size = [area.width(), area.height()].map(|side| (side * scale).round() as u32);
        let mut request = ViewRequest::new(size, Some(*projection.eye()));
        request.pipeline = Some(self.picture.clone());
        request.overlays = vec![self.cage.clone()];
        let texture = ctx.view.draw_stage(name, request, move |world, settings| {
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
        let Some(texture) = texture else {
            return false;
        };
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        let image = RectShape::filled(area, ROUND, Color32::WHITE);
        ui.painter().add(image.with_texture(texture, whole));
        true
    }
}

/// What a small picture is for.
pub struct Stage {
    /// Tells it apart from the other ones that are drawn at the same time.
    pub name: &'static str,
    /// Where it is.
    pub area: Rect,
    /// The elements that are shown.
    pub selects: Domain,
}

/// What the tool does, then its keys.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `lesson` - Has the texts.
/// * `switches` - The keys of the operation.
fn help(ui: &mut Ui, lesson: &Lesson, switches: &[Switch]) {
    let theme = Theme::of(ui);
    let purpose = RichText::new(tr(lesson.purpose)).size(12.0);
    ui.add(
        Label::new(purpose.color(theme.text))
            .wrap()
            .selectable(false),
    );
    ui.spacing_mut().item_spacing.y = 1.0;
    let (last, others) = match lesson.keys.split_last() {
        Some((last, others)) => (Some(last), others),
        None => (None, &[][..]),
    };
    let switches = switches.iter().map(|switch| &switch.help);
    for keys in others.iter().chain(switches).chain(last) {
        keys.show(ui);
    }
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
    if let Some(around) = &frame.around {
        painter.add(Shape::convex_polygon(
            around.clone(),
            Sketch::DRAWN.gamma_multiply(0.14),
            Stroke::NONE,
        ));
        painter.add(Shape::closed_line(
            around.clone(),
            Stroke::new(1.5, Sketch::DRAWN),
        ));
    }
    if let Some(place) = frame.cursor.and_then(|place| frame.projection.point(place)) {
        mark(&painter, place);
    }
    if frame.drawn.len() > 1 {
        let sketch = sketch(Sketch::DRAWN);
        sketch.path(&frame.drawn);
        if frame.has_corners {
            frame.drawn.iter().for_each(|place| sketch.dot(*place, 2.5));
        }
    }
    if let Some((place, value)) = &frame.value {
        sketch(Sketch::STILL).text_on_screen(*place, value);
    }
    if frame.is_pressed {
        let ring = Stroke::new(2.0, Sketch::DRAWN);
        painter.circle_stroke(frame.pointer, 8.0, ring);
    }
    painter.extend(arrow(frame.pointer));
}
