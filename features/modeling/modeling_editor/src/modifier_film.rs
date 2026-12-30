//! Plays the example of a modifier: applies the real one to a small mesh, while its settings change.

use crate::lesson::{LessonCard, Stage};
use crate::lesson_play::{eye, part};
use edit_mesh_types::{Domain, EditMesh, FaceCorners};
use editor_api::egui::{
    Color32, Label, Mesh, Painter, Pos2, Rect, Response, RichText, Role, Sense, Shape, Ui,
    WidgetInfo, vec2,
};
use editor_api::ui_kit::{self, Theme, semibold, tr};
use editor_api::{PanelContext, WorldView};
use engine_api::ecs::Resource;
use glam::{Vec2, Vec3};
use modeling_editor_types::{ModifierLesson, Paint, Sample, SampleObject, Sketch};
use scene_editor_types::Projection;
use std::sync::Arc;

/// How many different pictures an example has.
const STEPS: usize = 30;
/// When the settings start to change, in seconds from the start.
const START: f64 = 0.2;
/// When they stop.
const STOP: f64 = 1.4;
/// When everything starts again.
const END: f64 = 2.3;
/// The width of the card, in points.
const WIDTH: f32 = 272.0;
/// What tells the picture apart from the one of the tool that is held.
const STAGE: &str = "modifier";

/// The example of a modifier that is on the screen. It is in the session.
#[derive(Resource)]
#[resource(id = "modeling_editor.modifier_film")]
struct Film {
    component: &'static str,
    since: f64,
    /// The last frame of the editor that showed it. It starts again if there was one without it.
    frame: u64,
    /// The pictures that were made until now.
    pictures: Vec<Option<Picture>>,
}

/// What an example looks like at some point.
#[derive(Clone)]
struct Picture {
    mesh: Arc<EditMesh>,
    /// The colors over the mesh.
    patches: Vec<Patch>,
    lines: Vec<Vec<Vec3>>,
    dots: Vec<Vec3>,
    says: String,
}

/// A part of a face with a color at each corner.
#[derive(Clone)]
struct Patch {
    corners: Vec<(Vec3, Color32)>,
}

/// Shows the example of a modifier on the left of its line, while the mouse is over the line.
///
/// # Arguments
///
/// * `line` - The line, or the title.
/// * `ctx` - What the panel can read and change.
/// * `cards` - Draws the pictures.
/// * `component` - The one of the modifier.
/// * `lesson` - The example.
pub fn show_beside(
    line: &Response,
    ctx: &mut PanelContext,
    cards: &LessonCard,
    component: &'static str,
    lesson: &ModifierLesson,
) {
    ui_kit::show_beside(line, |ui| {
        ui.set_width(WIDTH);
        let title = tr(crate::modifiers_panel::label(ctx.looks, component));
        let color = Theme::of(ui).text;
        let title = RichText::new(title).font(semibold(13.0)).color(color);
        ui.add(Label::new(title).selectable(false));
        let size = vec2(WIDTH, WIDTH * LessonCard::RATIO);
        let (area, response) = ui.allocate_exact_size(size, Sense::hover());
        let name = tr("Example of the modifier");
        response.widget_info(|| WidgetInfo::labeled(Role::Image, true, name));
        play(ui, ctx, cards, area, (component, lesson));
        let purpose = RichText::new(tr(lesson.purpose)).size(12.0).color(color);
        ui.add(Label::new(purpose).wrap().selectable(false));
    });
}

/// Draws the picture of now.
///
/// # Arguments
///
/// * `ui` - The card.
/// * `ctx` - What the panel can read and change.
/// * `cards` - Draws the pictures.
/// * `area` - Where to draw.
/// * `component` - The component of the modifier.
/// * `lesson` - Its example.
fn play(
    ui: &Ui,
    ctx: &mut PanelContext,
    cards: &LessonCard,
    area: Rect,
    (component, lesson): (&'static str, &ModifierLesson),
) {
    let (now, frame) = (ui.input(|input| input.time), ui.ctx().cumulative_frame_nr());
    let film = ctx.session.remove::<Film>();
    let is_it = |film: &Film| film.component == component;
    let mut film = film.filter(is_it).unwrap_or_else(|| Film {
        component,
        since: now,
        frame,
        pictures: vec![None; STEPS + 1],
    });
    if film.frame + 1 < frame {
        film.since = now;
    }
    film.frame = frame;
    let progress = match lesson.is_loop {
        true => (((now - film.since) / END) % 1.0) as f32,
        false => part((now - film.since) % END, START, STOP),
    };
    let step = (progress * STEPS as f32).round() as usize;
    let known = &mut film.pictures[step];
    if known.is_none() {
        *known = picture(ctx.world, component, lesson, step as f32 / STEPS as f32).ok();
    }
    let picture = known.clone();
    ctx.session.insert(film);
    ui.request_repaint();
    let Some(picture) = picture else {
        return;
    };
    let projection = Projection::new(&eye(0.0), area);
    let stage = Stage {
        name: STAGE,
        area,
        selects: Domain::Edge,
    };
    if cards.draw(ui, ctx, &stage, &projection, picture.mesh.clone()) {
        picture.show(&ui.painter_at(area), area, &projection);
    }
}

/// What the modifier does at some point of its example.
///
/// # Arguments
///
/// * `world` - The scene, which has the modifiers.
/// * `component` - The one of the modifier.
/// * `lesson` - The example.
/// * `part` - From 0 at the start to 1 at the end.
///
/// # Errors
///
/// Fails if the plugin of the modifier is gone, or if the modifier refuses the settings or the mesh of the example.
fn picture(
    world: WorldView,
    component: &str,
    lesson: &ModifierLesson,
    part: f32,
) -> Result<Picture, String> {
    let sample = (lesson.sample)(part);
    let mesh = sample.applied(world, component)?;
    let mesh = match sample.gap > 0.0 {
        true => spread(&mesh, sample.gap),
        false => mesh,
    };
    let mut lines = sample.lines.clone();
    let mut patches = patches(&mesh, sample.paint);
    for object in &sample.objects {
        match &object.mesh {
            Some(mesh) if sample.paint == Paint::Weights => {
                patches.extend(self::patches(mesh, sample.paint));
            }
            _ => lines.extend(lines_of(object)),
        }
    }
    Ok(Picture {
        mesh: Arc::new(mesh),
        patches,
        lines,
        dots: sample.dots,
        says: sample.says,
    })
}

/// What shows another object: the edges of its mesh, or a cross.
///
/// # Arguments
///
/// * `object` - The object.
fn lines_of(object: &SampleObject) -> Vec<Vec<Vec3>> {
    const HALF: f32 = 0.13;
    let place = |at: Vec3| object.place.transform_point3(at);
    match &object.mesh {
        Some(mesh) => {
            let edges = mesh.edges().iter();
            let edges = edges.map(|ends| ends.map(|end| place(mesh.position(end))).to_vec());
            edges.collect()
        }
        None => Vec3::AXES
            .map(|axis| vec![place(-axis * HALF), place(axis * HALF)])
            .to_vec(),
    }
}

/// A mesh whose faces are away from each other, except those that share vertices.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `gap` - How far each vertex goes, in meters.
fn spread(mesh: &EditMesh, gap: f32) -> EditMesh {
    let mut away = vec![Vec3::ZERO; mesh.positions().len()];
    for (index, face) in (0..).zip(mesh.faces()) {
        let normal = mesh.face_normal(index).normalize_or_zero();
        face.vertices()
            .for_each(|vertex| away[vertex as usize] += normal);
    }
    let mut mesh = mesh.clone();
    for (position, away) in mesh.positions_mut().iter_mut().zip(away) {
        *position += away.normalize_or_zero() * gap;
    }
    mesh
}

/// The colors over a mesh.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `paint` - What the colors show.
fn patches(mesh: &EditMesh, paint: Paint) -> Vec<Patch> {
    match paint {
        Paint::Light => Vec::new(),
        Paint::Weights => {
            let weights = mesh.weights();
            let group = weights.group(Sample::GROUP);
            let color = |vertex| heat(group.map_or(0.0, |group| weights.value(vertex, group)));
            let faces = mesh.faces().map(|face| Patch {
                corners: face
                    .vertices()
                    .map(|vertex| (mesh.position(vertex), color(vertex)))
                    .collect(),
            });
            faces.collect()
        }
        Paint::Squares => mesh.faces().flat_map(|face| squares(mesh, &face)).collect(),
    }
}

/// The squares of a face, from its texture coordinates. Nothing for a face that does not have four corners.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `face` - The face.
fn squares(mesh: &EditMesh, face: &FaceCorners) -> Vec<Patch> {
    /// How many pieces each side of the face is cut into.
    const PIECES: u8 = 16;
    /// How many squares an image has along a side.
    const SQUARES: f32 = 5.0;
    const LIGHT: Color32 = Color32::from_rgb(0xEC, 0xEE, 0xF2);
    const DARK: Color32 = Color32::from_rgb(0x3A, 0x96, 0x60);
    let map = mesh.drawn_uv().unwrap_or_default();
    let corners = face.indices().zip(face.vertices());
    let corners = corners.map(|(corner, vertex)| {
        let uv: Vec2 = mesh.value(Domain::Corner, map, corner);
        (mesh.position(vertex), uv)
    });
    let Ok(corners) = <[_; 4]>::try_from(corners.collect::<Vec<_>>()) else {
        return Vec::new();
    };
    let at = |across: f32, up: f32| {
        let [a, b, c, d] = corners;
        let mix =
            |a: (Vec3, Vec2), b: (Vec3, Vec2), part| (a.0.lerp(b.0, part), a.1.lerp(b.1, part));
        mix(mix(a, b, across), mix(d, c, across), up)
    };
    let along = |step: f32| step / f32::from(PIECES);
    let pieces = (0..PIECES).flat_map(|row| (0..PIECES).map(move |column| (column, row)));
    let pieces = pieces.map(|(column, row)| {
        let (left, low) = (f32::from(column), f32::from(row));
        let (_, uv) = at(along(left + 0.5), along(low + 0.5));
        let square = (uv * SQUARES).floor();
        let color = match (square.x + square.y).rem_euclid(2.0) < 1.0 {
            true => LIGHT,
            false => DARK,
        };
        let sides = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
        let places = sides.map(|(x, y)| at(along(left + x), along(low + y)).0);
        Patch {
            corners: places.map(|place| (place, color)).to_vec(),
        }
    });
    pieces.collect()
}

/// The color of a weight: blue for 0, then green, and red for 1.
///
/// # Arguments
///
/// * `weight` - The weight.
fn heat(weight: f32) -> Color32 {
    const COLORS: [Color32; 5] = [
        Color32::from_rgb(52, 92, 225),
        Color32::from_rgb(40, 190, 215),
        Color32::from_rgb(60, 205, 95),
        Color32::from_rgb(240, 205, 60),
        Color32::from_rgb(235, 75, 60),
    ];
    let last = COLORS.len() - 1;
    let along = weight.clamp(0.0, 1.0) * last as f32;
    let before = (along as usize).min(last - 1);
    COLORS[before].lerp_to_gamma(COLORS[before + 1], along - before as f32)
}

impl Picture {
    /// Draws the colors, the other objects and the text over the picture of the mesh.
    ///
    /// # Arguments
    ///
    /// * `painter` - Where to draw.
    /// * `area` - Where the picture is.
    /// * `projection` - How the picture shows the mesh.
    fn show(&self, painter: &Painter, area: Rect, projection: &Projection) {
        const LINES: Color32 = Color32::from_rgb(0xFF, 0xD3, 0x4D);
        const DOT: f32 = 3.4;
        let mut colors = Mesh::default();
        for patch in &self.patches {
            patch.add_to(&mut colors, projection);
        }
        painter.add(Shape::mesh(colors));
        let sketch = Sketch::over(painter.clone(), projection, LINES);
        for line in &self.lines {
            sketch.path(line);
        }
        for place in &self.dots {
            sketch.dot(*place, DOT);
        }
        if self.says.is_empty() {
            return;
        }
        let middle = area.right_top() + vec2(-34.0, 16.0);
        let sketch = Sketch::over(painter.clone(), projection, Sketch::STILL);
        sketch.text_on_screen(middle, &self.says);
    }
}

impl Patch {
    /// Adds the triangles of the patch, unless it looks away.
    ///
    /// # Arguments
    ///
    /// * `colors` - Gets the triangles.
    /// * `projection` - How the picture shows the mesh.
    fn add_to(&self, colors: &mut Mesh, projection: &Projection) {
        let places = self.corners.iter();
        let places = places.map(|(place, _)| projection.point(*place));
        let Some(places) = places.collect::<Option<Vec<Pos2>>>() else {
            return;
        };
        let turns = places.windows(3).map(|corner| {
            let (before, after) = (corner[1] - corner[0], corner[2] - corner[1]);
            before.x * after.y - before.y * after.x
        });
        if turns.sum::<f32>() >= 0.0 {
            return;
        }
        let first = colors.vertices.len() as u32;
        for (place, (_, color)) in places.iter().zip(&self.corners) {
            colors.colored_vertex(*place, *color);
        }
        for corner in 2..places.len() as u32 {
            colors.add_triangle(first, first + corner - 1, first + corner);
        }
    }
}
