use edit_mesh_types::{Domain, EditMesh, Topology, names};
use editor_api::ActionSettings;
use editor_api::egui::{Key, Pos2, Ui};
use editor_api::ui_kit::{Icon, tr};
use engine_api::ResourceMap;
use engine_api::ecs::Resource;
use modeling_editor_types::{
    MeshInView, MeshTool, MeshToolContext, MeshToolLook, Operate, Sketch, ToolStep, WorkOn,
};
use scene_editor_types::ToolContext;
use serde_json::{Value, json};
use std::sync::Arc;

/// Builds a surface face by face: each click adds a triangle to the closest border. A vertex is moved by
/// dragging it, and Shift removes what is under the mouse.
pub struct BuildTool;

/// The edges that can get a face. They are found once for each mesh.
#[derive(Resource, Clone)]
#[resource(id = "draw_tools.border")]
struct Border {
    mesh: Arc<EditMesh>,
    edges: Arc<[u32]>,
}

/// Where the user pressed the mouse.
#[derive(Resource, Clone, Copy)]
#[resource(id = "draw_tools.pressed")]
struct Pressed {
    at: Pos2,
    /// The vertex that was there.
    vertex: Option<u32>,
}

impl MeshTool for BuildTool {
    fn look(&self) -> MeshToolLook {
        let look = MeshToolLook::new("draw_tools.build", "Build faces", Icon::Build, 300);
        look.only_on(WorkOn::Mesh)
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
        if ui.input(|input| input.key_pressed(Key::Escape) || input.pointer.secondary_pressed()) {
            return ToolStep::Done;
        }
        let action = match pressed.vertex.filter(|_| is_far(pressed.at, pointer)) {
            Some(vertex) => drag(ui, ctx.tool, &edited, vertex, pointer),
            None => build(ui, ctx.tool, &edited, pointer),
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
        build(ui, ctx.tool, edited, pointer);
        let Some(at) = press else {
            return ToolStep::Waits;
        };
        ctx.tool.session.insert(Pressed { at, vertex });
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
        .act(&operate(edited, "mesh.remove_element", settings));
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
    Some(operate(edited, "mesh.place_vertex", settings))
}

/// Shows the face between the closest border and the mouse, and returns what adds it. `None` if there is
/// no border.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - Where the user works.
/// * `edited` - The mesh.
/// * `pointer` - Where the mouse is.
fn build(ui: &Ui, ctx: &mut ToolContext, edited: &MeshInView, pointer: Pos2) -> Option<Operate> {
    let vertex = vertex_at(ctx, edited, pointer);
    let edges = border(ctx, &edited.mesh);
    let mesh = &edited.mesh;
    let place = |vertex: u32| edited.place.transform_point3(mesh.position(vertex));
    let ends_of = |edge: u32| mesh.edges()[edge as usize];
    let distance = |edge: u32| {
        let ends = ctx.projection.line(ends_of(edge).map(place))?;
        Some(distance(ends, pointer))
    };
    let edges = edges.iter().copied();
    let edges = edges.filter(|edge| vertex.is_none_or(|vertex| !ends_of(*edge).contains(&vertex)));
    let edges = edges.filter_map(|edge| Some((edge, distance(edge)?)));
    let (edge, _) = edges.min_by(|(_, a), (_, b)| a.total_cmp(b))?;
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
    let settings = json!({ "edge": edge, "point": point, "direction": direction });
    Some(operate(edited, "mesh.build_face", settings))
}

/// How far a point is from a line.
///
/// # Arguments
///
/// * `line` - The ends of the line.
/// * `point` - The point.
fn distance(line: [Pos2; 2], point: Pos2) -> f32 {
    let [a, b] = line;
    let way = b - a;
    let along = (point - a).dot(way) / way.length_sq().max(f32::MIN_POSITIVE);
    point.distance(a + way * along.clamp(0.0, 1.0))
}

/// The visible edges that have one face at most.
///
/// # Arguments
///
/// * `ctx` - What the tool remembers.
/// * `mesh` - The mesh.
fn border(ctx: &mut ToolContext, mesh: &Arc<EditMesh>) -> Arc<[u32]> {
    let known = ctx.session.get::<Border>();
    if let Some(known) = known.filter(|known| Arc::ptr_eq(&known.mesh, mesh)) {
        return known.edges.clone();
    }
    let topology = Topology::new(mesh);
    let hidden = mesh.values::<bool>(Domain::Edge, names::HIDDEN);
    let is_seen = |edge: &u32| hidden.is_none_or(|hidden| !hidden[*edge as usize]);
    let edges = (0..mesh.count(Domain::Edge) as u32).filter(is_seen);
    let edges = edges.filter(|edge| topology.edge_corners(*edge).len() < 2);
    let border = Border {
        mesh: mesh.clone(),
        edges: edges.collect(),
    };
    let edges = border.edges.clone();
    ctx.session.insert(border);
    edges
}

/// An operation on the mesh.
///
/// # Arguments
///
/// * `edited` - The mesh.
/// * `kind` - The operation.
/// * `settings` - Its settings.
fn operate(edited: &MeshInView, kind: &str, settings: Value) -> Operate {
    Operate {
        object: Some(edited.object),
        kind: kind.to_owned(),
        settings: ActionSettings(settings),
        ..Operate::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_api::egui::pos2;

    #[test]
    fn a_line_is_as_far_as_its_closest_point() {
        let line = [pos2(0.0, 0.0), pos2(10.0, 0.0)];
        assert_eq!(distance(line, pos2(5.0, 3.0)), 3.0);
        assert_eq!(distance(line, pos2(13.0, 4.0)), 5.0);
        assert_eq!(distance([line[0]; 2], pos2(3.0, 4.0)), 5.0);
    }
}
