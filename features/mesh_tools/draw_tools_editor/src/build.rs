use crate::lessons;
use edit_mesh_types::{Domain, EditMesh, Topology, names};
use editor_api::egui::{Key, Pos2, Ui};
use editor_api::ui_kit::{Icon, tr};
use engine_api::ResourceMap;
use engine_api::ecs::{Entity, Resource};
use glam::{Affine3A, Vec3};
use modeling_editor_types::{
    Drawn, MeshInView, MeshTool, MeshToolContext, MeshToolLook, Operate, Sketch, ToolChoices,
    ToolStep, WorkOn, sections,
};
use scene_editor_types::{Projection, ToolContext, distance_to_line};
use serde_json::json;
use std::sync::Arc;

const ID: &str = "draw_tools.build";
const OPERATION: &str = "mesh.build_face";

/// Builds a surface face by face: each click adds a triangle to the closest border. A vertex is moved by
/// dragging it, and Shift removes what is under the mouse.
pub struct BuildTool;

/// The edges that can get a face. They are found once for each mesh.
#[derive(Resource, Clone)]
#[resource(id = "draw_tools.border")]
struct Border {
    mesh: Arc<EditMesh>,
    edges: Arc<[BorderEdge]>,
}

/// An edge that can get a face.
#[derive(Clone, Copy)]
struct BorderEdge {
    edge: u32,
    /// The one that it has already.
    face: Option<u32>,
}

/// Where the user pressed the mouse.
#[derive(Resource, Clone)]
#[resource(id = "draw_tools.pressed")]
struct Pressed {
    /// What they work on. Nothing is done if it changes meanwhile.
    object: Entity,
    mesh: Arc<EditMesh>,
    at: Pos2,
    /// The vertex that was there.
    vertex: Option<u32>,
}

impl MeshTool for BuildTool {
    fn look(&self) -> MeshToolLook {
        let look = MeshToolLook::new(ID, "Free faces", Icon::Build, &sections::BUILD, 40);
        look.does(OPERATION, &["edge", "point", "direction"])
            .only_on(WorkOn::Mesh)
            .taught_by(lessons::BUILD)
    }

    fn drawn(&self, mesh: &EditMesh, places: &[Vec3], projection: &Projection) -> Option<Drawn> {
        let point = *places.last()?;
        let pointer = projection.point(point)?;
        let edge = closest(
            &border_of(mesh),
            mesh,
            &Affine3A::IDENTITY,
            projection,
            pointer,
        )?;
        let direction = projection.forward();
        let settings = json!({ "edge": edge, "point": point, "direction": direction });
        Some(Drawn::Settings(settings))
    }

    fn leave(&self, session: &mut ResourceMap) {
        session.remove::<Border>();
        session.remove::<Pressed>();
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut MeshToolContext) -> ToolStep {
        let help =
            tr("Click to add a face to the border, drag a vertex to move it, Shift removes.");
        ctx.hint(ui, tr("Build faces"), help);
        let pointer = ui.input(|input| input.pointer.latest_pos());
        let (Some(edited), Some(pointer)) = (ctx.edited.clone(), pointer) else {
            return ToolStep::Waits;
        };
        let pressed = ctx.tool.session.remove::<Pressed>();
        let Some(pressed) = pressed else {
            return hover(ui, ctx, &edited, pointer);
        };
        let is_same = pressed.object == edited.object && Arc::ptr_eq(&pressed.mesh, &edited.mesh);
        let is_given_up =
            ui.input(|input| input.key_pressed(Key::Escape) || input.pointer.secondary_pressed());
        if !is_same || is_given_up {
            return ToolStep::Done;
        }
        let action = match pressed.vertex.filter(|_| is_far(pressed.at, pointer)) {
            Some(vertex) => drag(ui, ctx.tool, &edited, vertex, pointer),
            None => build(ui, ctx.tool, &edited, pressed.vertex, pointer),
        };
        if ui.input(|input| input.pointer.primary_down()) {
            ctx.tool.session.insert(pressed);
            return ToolStep::Busy;
        }
        if let Some(action) = action {
            ctx.tool.commands.act(&action);
        }
        ToolStep::Done
    }
}

/// Whether the user drags, rather than clicks.
///
/// # Arguments
///
/// * `from` - Where they pressed the mouse.
/// * `to` - Where the mouse is.
fn is_far(from: Pos2, to: Pos2) -> bool {
    const SHORTEST: f32 = 4.0;
    from.distance(to) >= SHORTEST
}

/// Shows what a click would do, and starts it.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `edited` - The mesh.
/// * `pointer` - Where the mouse is.
fn hover(ui: &Ui, ctx: &mut MeshToolContext, edited: &MeshInView, pointer: Pos2) -> ToolStep {
    if !ctx.tool.view.contains_pointer() {
        return ToolStep::Waits;
    }
    let press = ctx.press(ui, false);
    let vertex = vertex_at(ctx.tool, edited, pointer);
    if !ui.input(|input| input.modifiers.shift) {
        build(ui, ctx.tool, edited, vertex, pointer);
        let Some(at) = press else {
            return ToolStep::Waits;
        };
        ctx.tool.session.insert(Pressed {
            object: edited.object,
            mesh: edited.mesh.clone(),
            at,
            vertex,
        });
        return ToolStep::Busy;
    }
    let vertex = vertex.map(|vertex| (Domain::Vertex, vertex));
    let face = || Some((Domain::Face, edited.sight.at(Domain::Face, pointer)?));
    let Some((domain, element)) = vertex.or_else(face) else {
        return ToolStep::Waits;
    };
    show(ui, ctx.tool, edited, domain, element);
    if press.is_none() {
        return ToolStep::Waits;
    }
    let what = if domain == Domain::Vertex {
        "Vertices"
    } else {
        "Faces"
    };
    let settings = json!({ "what": what, "element": element });
    ctx.tool
        .commands
        .act(&edited.operate("mesh.remove_element", settings));
    ToolStep::Done
}

/// Shows an element that will be removed.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - Where the user works.
/// * `edited` - The mesh.
/// * `domain` - Whether it is a vertex or a face.
/// * `element` - Its number.
fn show(ui: &Ui, ctx: &ToolContext, edited: &MeshInView, domain: Domain, element: u32) {
    let sketch = Sketch::new(ui, ctx, Sketch::STILL);
    let place = |vertex: u32| {
        let place = edited.mesh.position(vertex);
        edited.place.transform_point3(place)
    };
    if domain == Domain::Vertex {
        sketch.dot(place(element), 4.0);
        return;
    }
    let mut around: Vec<_> = edited.mesh.face(element).vertices().map(place).collect();
    around.extend(around.first().copied());
    sketch.path(&around);
}

/// The vertex that is very close to the mouse.
///
/// # Arguments
///
/// * `ctx` - Where the user works.
/// * `edited` - The mesh.
/// * `pointer` - Where the mouse is.
fn vertex_at(ctx: &ToolContext, edited: &MeshInView, pointer: Pos2) -> Option<u32> {
    let vertex = edited.sight.at(Domain::Vertex, pointer)?;
    let shown = edited.on_screen(ctx, edited.mesh.position(vertex))?;
    (shown.distance(pointer) <= MeshInView::REACH).then_some(vertex)
}

/// Shows a vertex where the mouse takes it, and returns what puts it there.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - Where the user works.
/// * `edited` - The mesh.
/// * `vertex` - The vertex.
/// * `pointer` - Where the mouse is.
fn drag(
    ui: &Ui,
    ctx: &ToolContext,
    edited: &MeshInView,
    vertex: u32,
    pointer: Pos2,
) -> Option<Operate> {
    let old = edited.place.transform_point3(edited.mesh.position(vertex));
    let new = ctx.projection.level_with(pointer, old)?;
    let sketch = Sketch::new(ui, ctx, Sketch::DRAWN);
    for [a, b] in edited.mesh.edges() {
        let other = if *a == vertex { *b } else { *a };
        if *a == vertex || *b == vertex {
            let other = edited.place.transform_point3(edited.mesh.position(other));
            sketch.line([other, new]);
        }
    }
    sketch.dot(new, 4.0);
    let point = edited.place.inverse().transform_point3(new);
    let settings = json!({ "vertex": vertex, "point": point });
    Some(edited.operate("mesh.place_vertex", settings))
}

/// Shows the face between the closest border and the mouse, and returns what adds it. `None` if there is
/// no border.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - Where the user works.
/// * `edited` - The mesh.
/// * `vertex` - The vertex that the face goes to, if there is one under the mouse.
/// * `pointer` - Where the mouse is.
fn build(
    ui: &Ui,
    ctx: &mut ToolContext,
    edited: &MeshInView,
    vertex: Option<u32>,
    pointer: Pos2,
) -> Option<Operate> {
    let mesh = &edited.mesh;
    let place = |vertex: u32| edited.place.transform_point3(mesh.position(vertex));
    let ends_of = |edge: u32| mesh.edges()[edge as usize];
    let has = |it: &BorderEdge, vertex: u32| {
        let is_around = |face| mesh.face(face).vertices().any(|other| other == vertex);
        ends_of(it.edge).contains(&vertex) || it.face.is_some_and(is_around)
    };
    let edges = border(ctx, mesh);
    let edges = edges.iter().copied();
    let edges = edges.filter(|it| vertex.is_none_or(|vertex| !has(it, vertex)));
    let edges: Vec<_> = edges.collect();
    let edge = closest(&edges, mesh, &edited.place, ctx.projection, pointer)?;
    let [a, b] = ends_of(edge).map(place);
    let point = match vertex {
        Some(vertex) => place(vertex),
        None => ctx.projection.level_with(pointer, a.midpoint(b))?,
    };
    let sketch = Sketch::new(ui, ctx, Sketch::DRAWN);
    sketch.path(&[a, point, b, a]);
    sketch.dot(point, 4.0);
    let to_mesh = edited.place.inverse();
    let point = vertex.map_or_else(
        || to_mesh.transform_point3(point),
        |vertex| mesh.position(vertex),
    );
    let direction = to_mesh.transform_vector3(ctx.projection.forward());
    let mut settings = json!({ "edge": edge, "point": point, "direction": direction });
    let choices = ctx.session.get_or_default::<ToolChoices>();
    choices.fill(ID, &mut settings);
    Some(edited.operate(OPERATION, settings))
}

/// The visible edges that have one face at most.
///
/// # Arguments
///
/// * `ctx` - What the tool remembers.
/// * `mesh` - The mesh.
fn border(ctx: &mut ToolContext, mesh: &Arc<EditMesh>) -> Arc<[BorderEdge]> {
    let known = ctx.session.get::<Border>();
    if let Some(known) = known.filter(|known| Arc::ptr_eq(&known.mesh, mesh)) {
        return known.edges.clone();
    }
    let border = Border {
        mesh: mesh.clone(),
        edges: border_of(mesh).into(),
    };
    let edges = border.edges.clone();
    ctx.session.insert(border);
    edges
}

/// The same, without remembering them.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn border_of(mesh: &EditMesh) -> Vec<BorderEdge> {
    let topology = Topology::new(mesh);
    let hidden = mesh.values::<bool>(Domain::Edge, names::HIDDEN);
    let is_seen = |edge: &u32| hidden.is_none_or(|hidden| !hidden[*edge as usize]);
    let edges = (0..mesh.count(Domain::Edge) as u32).filter(is_seen);
    let edges = edges.filter_map(|edge| match topology.edge_corners(edge) {
        [] => Some(BorderEdge { edge, face: None }),
        [corner] => Some(BorderEdge {
            edge,
            face: Some(topology.corner_face(*corner)),
        }),
        _ => None,
    });
    edges.collect()
}

/// The edge that is the closest to the mouse on the screen.
///
/// # Arguments
///
/// * `edges` - The edges to choose from.
/// * `mesh` - The mesh.
/// * `object` - Where its object is.
/// * `projection` - How the view shows the world.
/// * `pointer` - Where the mouse is.
fn closest(
    edges: &[BorderEdge],
    mesh: &EditMesh,
    object: &Affine3A,
    projection: &Projection,
    pointer: Pos2,
) -> Option<u32> {
    let place = |vertex: u32| object.transform_point3(mesh.position(vertex));
    let distance = |edge: u32| {
        let ends = projection.line(mesh.edges()[edge as usize].map(place))?;
        Some(distance_to_line(pointer, ends))
    };
    let edges = edges.iter();
    let edges = edges.filter_map(|it| Some((it.edge, distance(it.edge)?)));
    let (edge, _) = edges.min_by(|(_, a), (_, b)| a.total_cmp(b))?;
    Some(edge)
}
