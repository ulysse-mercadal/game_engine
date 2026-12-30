//! What the user holds in the view to start the operation that is their tool, and what they see while they
//! pull it.

use crate::drag::Drag;
use crate::operations::Choice;
use crate::state::{Edited, Modeling};
use edit_mesh_types::{Domain, EditMesh};
use editor_api::egui::{Ui, vec2};
use editor_api::{FieldKind, FieldLook};
use engine_api::ecs::{Resource, Value};
use glam::{Affine3A, Vec3};
use mesh_tools_types::Selection;
use modeling_editor_types::{
    Cursor, Gizmo, Handle, MeshToolContext, MotionHandle, Pivot, Sketch, Target, ToolStep, along,
    readable_length, use_handles,
};
use scene_editor_types::{Projection, ToolContext, ToolSettings};
use std::sync::Arc;

/// Where the handles of the last frame were. Going through a large mesh at each frame would be slow. It is in
/// the session.
#[derive(Resource)]
#[resource(id = "modeling_editor.known_anchor")]
pub struct KnownAnchor {
    mesh: Arc<EditMesh>,
    kind: MotionHandle,
    around: Around,
    anchor: Option<Anchor>,
}

/// The point that an operation takes as the middle of the selection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Around {
    Selection,
    /// The one that the user chose, with the 3D cursor in the mesh.
    Pivot {
        pivot: Pivot,
        selects: Domain,
        cursor: Vec3,
    },
}

/// Where handles are, in the mesh.
#[derive(Clone, Debug, PartialEq)]
pub struct Anchor {
    center: Vec3,
    /// Where the selection looks.
    normal: Vec3,
    has_faces: bool,
    /// The middle of each selected edge, or each selected vertex if there is no edge. Only for
    /// [`MotionHandle::Closest`].
    places: Vec<Vec3>,
}

impl Around {
    /// The point that an operation uses.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where the user works.
    /// * `choice` - The operation.
    /// * `edited` - The mesh.
    /// * `selects` - The kind of the elements that the user selects.
    fn of(ctx: &mut ToolContext, choice: &Choice, edited: &Edited, selects: Domain) -> Self {
        let settings = choice.settings(ctx.world, None);
        if settings.is_none_or(|settings| settings.get("center").is_none()) {
            return Self::Selection;
        }
        let cursor = ctx.session.get_or_default::<Cursor>().0;
        Self::Pivot {
            pivot: *ctx.session.get_or_default::<Pivot>(),
            selects,
            cursor: edited.place.inverse().transform_point3(cursor),
        }
    }
}

impl Anchor {
    /// Where the handles are for a mesh. `None` if nothing is selected.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `around` - The point to take as the middle.
    /// * `kind` - The handles.
    pub fn of(mesh: &EditMesh, around: Around, kind: MotionHandle) -> Option<Self> {
        let selection = Selection::of(mesh);
        selection.elements(Domain::Vertex).next()?;
        Some(Self {
            center: match around {
                Around::Selection => selection.center(mesh),
                Around::Pivot {
                    pivot,
                    selects,
                    cursor,
                } => pivot.in_mesh(mesh, selects, cursor),
            },
            normal: selection.normal(mesh),
            has_faces: selection.faces.contains(&true),
            places: match kind {
                MotionHandle::Closest => places(mesh, &selection),
                _ => Vec::new(),
            },
        })
    }

    /// The point that the operation is around, in the mesh.
    pub fn center(&self) -> Vec3 {
        self.center
    }
}

/// How an image shows the handles.
#[derive(Clone, Copy)]
pub struct Seen<'a> {
    pub projection: &'a Projection,
    /// Whether they are along the axes of the object.
    pub is_local: bool,
    /// Their size, where 1 is the one of the view.
    pub size: f32,
}

/// The handles of an operation.
///
/// # Arguments
///
/// * `seen` - How to show them.
/// * `kind` - What to show.
/// * `place` - Where the object of the mesh is.
/// * `anchor` - Where the handles are in the mesh.
pub fn handles(seen: Seen, kind: MotionHandle, place: &Affine3A, anchor: &Anchor) -> Vec<Handle> {
    let in_world = |it: &Vec3| place.transform_point3(*it);
    let forward = seen.projection.forward();
    let depth = |it: &Vec3| it.dot(forward);
    let places = anchor.places.iter().map(in_world);
    let closest = places.min_by(|a, b| depth(a).total_cmp(&depth(b)));
    let center = closest.unwrap_or_else(|| in_world(&anchor.center));
    let Some(unit) = seen.projection.length_at(center) else {
        return Vec::new();
    };
    let gizmo = Gizmo {
        center,
        place: *place,
        eye: -forward,
        unit: unit * seen.size,
        is_local: seen.is_local,
        grows_local: seen.is_local,
    };
    match kind {
        MotionHandle::Move => gizmo.handles_of(Some("mesh.move")),
        MotionHandle::Pull => {
            let out = place.transform_vector3(anchor.normal);
            let out = out.try_normalize().filter(|_| anchor.has_faces);
            let mut handles = gizmo.handles_of(Some("mesh.move"));
            let out = out.filter(|out| !is_on_axis(&gizmo, *out));
            handles.extend(out.and_then(|out| gizmo.arrow(out, None)));
            handles
        }
        MotionHandle::Out => {
            let out = place.transform_vector3(anchor.normal).try_normalize();
            let arrow = out.and_then(|out| gizmo.arrow(out, None));
            vec![arrow.unwrap_or_else(|| gizmo.middle())]
        }
        MotionHandle::Size => {
            let mut circle = gizmo.circle();
            circle.motion.is_straight = true;
            vec![circle]
        }
        MotionHandle::Middle | MotionHandle::Closest => vec![gizmo.middle()],
        MotionHandle::AlongEdge => Vec::new(),
    }
}

/// Whether one of the arrows of the axes already goes in a direction or in the opposite one.
///
/// # Arguments
///
/// * `gizmo` - What has the arrows.
/// * `way` - The direction, of length 1.
fn is_on_axis(gizmo: &Gizmo, way: Vec3) -> bool {
    const SAME: f32 = 0.999;
    let mut axes = (0..3).map(|axis| along(axis, gizmo.is_local).direction(axis, &gizmo.place));
    axes.any(|axis| axis.dot(way).abs() > SAME)
}

/// The middle of each selected edge, or each selected vertex if there is no edge.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `selection` - What is selected.
fn places(mesh: &EditMesh, selection: &Selection) -> Vec<Vec3> {
    let edges = selection.elements(Domain::Edge).map(|edge| {
        let [a, b] = mesh.edges()[edge as usize].map(|end| mesh.position(end));
        a.midpoint(b)
    });
    let edges: Vec<_> = edges.collect();
    if !edges.is_empty() {
        return edges;
    }
    let vertices = selection.elements(Domain::Vertex);
    vertices.map(|vertex| mesh.position(vertex)).collect()
}

/// Shows the handles of the operation that the user holds, and starts it when they press one.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
/// * `edited` - The mesh that they change.
pub fn use_operation(
    ui: &Ui,
    ctx: &mut ToolContext,
    state: &Modeling,
    edited: &Edited,
) -> ToolStep {
    let choice = state.held_operation.as_ref();
    let Some((choice, kind)) = choice.and_then(|it| Some((it, it.entry.handle?))) else {
        return ToolStep::Waits;
    };
    let around = Around::of(ctx, choice, edited, state.selects);
    let known = ctx.session.remove::<KnownAnchor>();
    let is_it = |it: &KnownAnchor| {
        Arc::ptr_eq(&it.mesh, &edited.mesh) && (it.kind, it.around) == (kind, around)
    };
    let known = known.filter(is_it).unwrap_or_else(|| KnownAnchor {
        mesh: edited.mesh.clone(),
        kind,
        around,
        anchor: Anchor::of(&edited.mesh, around, kind),
    });
    let seen = Seen {
        projection: ctx.projection,
        is_local: ctx.session.get_or_default::<ToolSettings>().is_local,
        size: 1.0,
    };
    let anchor = known.anchor.as_ref();
    let handles = anchor.map(|anchor| handles(seen, kind, &edited.place, anchor));
    let mut handles = handles.unwrap_or_default();
    ctx.session.insert(known);
    for handle in &mut handles {
        handle.motion.operation = choice.look.id();
    }
    let mut ctx = MeshToolContext {
        tool: ctx,
        edited: None,
        has_keys: false,
    };
    use_handles(ui, &mut ctx, &handles)
}

/// Shows the value that the user gives by pulling a handle, and the edge that an operation slides along.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - Where the user works.
/// * `drag` - The operation.
pub fn show_pulled(ui: &Ui, ctx: &ToolContext, drag: &Drag) {
    let motion = drag.motion();
    if !motion.is_held() {
        return;
    }
    let edited = drag.before();
    let on_edge = on_edge(drag.choice(), drag.settings(), &edited.mesh, &edited.place);
    if let Some(on_edge) = on_edge {
        on_edge.show(&Sketch::new(ui, ctx, Sketch::DRAWN));
    }
    if let Some(text) = value(drag.choice(), drag.settings()) {
        const ABOVE: f32 = 26.0;
        let view = ctx.view.rect;
        let pointer = Some(motion.pointer()).filter(|pointer| view.contains(*pointer));
        let pointer = pointer.or_else(|| ui.input(|input| input.pointer.latest_pos()));
        let place = pointer.unwrap_or(view.center()) - vec2(0.0, ABOVE);
        Sketch::new(ui, ctx, Sketch::STILL).text_on_screen(place, &text);
    }
}

/// The edge that an operation slides along, in the world.
pub struct OnEdge {
    ends: [Vec3; 2],
    /// Where the operation is on it.
    place: Vec3,
}

impl OnEdge {
    /// Draws it.
    ///
    /// # Arguments
    ///
    /// * `sketch` - What draws.
    pub fn show(&self, sketch: &Sketch) {
        sketch.line(self.ends);
        sketch.dot(self.place, 4.5);
    }
}

/// The edge that an operation slides along. `None` for another operation, or until there is an edge.
///
/// # Arguments
///
/// * `choice` - The operation.
/// * `settings` - Its settings now.
/// * `mesh` - The mesh before the operation.
/// * `object` - Where the object of the mesh is.
pub fn on_edge(
    choice: &Choice,
    settings: &Value,
    mesh: &EditMesh,
    object: &Affine3A,
) -> Option<OnEdge> {
    let is_it = choice.entry.handle == Some(MotionHandle::AlongEdge);
    let Some(Target::Edge(setting)) = choice.entry.target.filter(|_| is_it) else {
        return None;
    };
    let edge = settings.get(setting)?.as_u64()? as usize;
    let ends = mesh.edges().get(edge)?;
    let ends = ends.map(|end| object.transform_point3(mesh.position(end)));
    let slide = settings.get("slide")?.as_f64()? as f32;
    let cuts = settings.get("cuts")?.as_f64()? as f32;
    Some(OnEdge {
        ends,
        place: ends[0].lerp(ends[1], 0.5 + slide / (cuts + 1.0)),
    })
}

/// What the mouse gives now to the operation, to read beside it. For a size, it is the factor of the
/// axis that changes the most.
///
/// # Arguments
///
/// * `choice` - The operation.
/// * `settings` - Its settings now.
pub fn value(choice: &Choice, settings: &Value) -> Option<String> {
    let name = *choice.entry.by_mouse.first()?;
    let mut fields = choice.look.settings.fields.iter();
    let look = fields.find(|field| field.name == name)?;
    let value = settings.get(name)?;
    if let Some(number) = value.as_f64() {
        return Some(readable(number as f32, look));
    }
    let numbers = value.as_array()?.iter().map(Value::as_f64);
    let numbers: Vec<f64> = numbers.collect::<Option<_>>()?;
    if let [x, _, _, _, y, _, _, _, z] = numbers[..] {
        let factors = [x, y, z].into_iter();
        let most = factors.max_by(|a, b| (a - 1.0).abs().total_cmp(&(b - 1.0).abs()))?;
        return Some(readable(most as f32, look));
    }
    let [x, y, z] = numbers[..] else {
        return None;
    };
    let offset = Vec3::new(x as f32, y as f32, z as f32);
    let along = offset.abs().max_position();
    let is_on_axis = offset.length() - offset[along].abs() < 1e-5;
    let length = if is_on_axis {
        offset[along]
    } else {
        offset.length()
    };
    Some(readable(length, look))
}

/// A number with its unit.
///
/// # Arguments
///
/// * `number` - The number, as the operation has it.
/// * `look` - What it means.
fn readable(number: f32, look: &FieldLook) -> String {
    let sign = if number < 0.0 { "-" } else { "" };
    match look.kind {
        FieldKind::Angle => format!("{:.1}°", number.to_degrees()),
        _ if look.unit == "m" => format!("{sign}{}", readable_length(number.abs())),
        _ => format!("{number:.3}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_have_their_unit() {
        let length = FieldLook::new("width", "Width").unit("m");
        assert_eq!(readable(-0.25, &length), "-25.00 cm");
        let angle = FieldLook::new("angle", "Angle").kind(FieldKind::Angle);
        assert_eq!(readable(1.0_f32.to_radians(), &angle), "1.0°");
        assert_eq!(readable(0.5, &FieldLook::new("slide", "Slide")), "0.500");
    }
}
