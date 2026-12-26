//! What is written over the view about the meshes: how many elements they have, and the sizes of what is
//! selected.

use crate::display::{Display, Measures};
use crate::state::{Edited, Modeling};
use edit_mesh_types::{Domain, EditMesh, Topology};
use editor_api::egui::{
    Align, Color32, Frame, Label, Layout, Margin, Rect, RichText, Ui, UiBuilder, vec2,
};
use editor_api::ui_kit::tr;
use engine_api::Assets;
use engine_api::ecs::Resource;
use glam::{Affine3A, Vec3};
use mesh_tools_types::{Selection, angle_between};
use modeling_editor_types::{Sketch, readable_area, readable_length};
use modeling_types::ModifiedMeshes;
use scene_editor_types::ToolContext;
use scene_types::{Mesh, MeshInstance};
use std::sync::Arc;

/// Above this, sizes would hide each other and the mesh.
const MOST_SIZES: usize = 500;

/// What was computed about the mesh that is edited, for as long as it does not change. It is in the session.
#[derive(Resource, Default)]
#[resource(id = "modeling_editor.readout")]
pub struct Readout(Option<Known>);

struct Known {
    mesh: Arc<EditMesh>,
    place: Affine3A,
    measures: Measures,
    selection: Selection,
    /// `None` if there are too many.
    sizes: Option<Vec<Size>>,
}

/// Something to write at a place of the world.
#[derive(Debug, PartialEq)]
struct Size {
    place: Vec3,
    text: String,
}

/// Writes what the user asked for.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read.
/// * `state` - What the user is doing.
pub fn show(ui: &mut Ui, ctx: &mut ToolContext, state: &Modeling) {
    let display = *ctx.session.get_or_default::<Display>();
    let edited = state.edited(ctx.world, ctx.selection.main());
    let readout = ctx.session.remove::<Readout>().unwrap_or_default();
    let is_known = |known: &Known| {
        edited.as_ref().is_some_and(|edited| {
            Arc::ptr_eq(&known.mesh, &edited.mesh)
                && known.place == edited.place
                && known.measures == display.measures
        })
    };
    let known = readout.0.filter(is_known);
    let known = known.or_else(|| Some(Known::of(edited.as_ref()?, display.measures)));
    let mut lines = Vec::new();
    if let Some(known) = &known {
        let sketch = Sketch::new(ui, ctx, Sketch::STILL);
        let sizes = known.sizes.iter().flatten();
        sizes.for_each(|size| sketch.text(size.place, &size.text));
        if known.sizes.is_none() {
            lines.push(tr("Select less to read its sizes").to_owned());
        }
    }
    if display.counts {
        lines.extend(match &known {
            Some(known) => Some(counts_of_selection(&known.mesh, &known.selection)),
            None => counts_of_objects(ctx),
        });
    }
    write(ui, ctx.view.rect, &lines.join("\n"));
    ctx.session.insert(Readout(known));
}

/// Writes lines at the bottom of the view, above what tools say.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `area` - Where the view is.
/// * `text` - The lines. Nothing is drawn without any.
fn write(ui: &mut Ui, area: Rect, text: &str) {
    const ABOVE_THE_HINT: f32 = 40.0;
    if text.is_empty() {
        return;
    }
    let bottom = area.bottom() - ABOVE_THE_HINT;
    let place = area.with_max_y(bottom).shrink2(vec2(10.0, 0.0));
    let layout = Layout::bottom_up(Align::Min);
    let mut ui = ui.new_child(UiBuilder::new().max_rect(place).layout(layout));
    let frame = Frame::new()
        .fill(Color32::from_black_alpha(120))
        .corner_radius(8)
        .inner_margin(Margin::symmetric(8, 4));
    frame.show(&mut ui, |ui| {
        let text = RichText::new(text).monospace().size(11.0);
        ui.add(Label::new(text.color(Color32::WHITE)).selectable(false));
    });
}

/// How many vertices, edges and faces there are, and how many are selected.
///
/// # Arguments
///
/// * `mesh` - The mesh that is edited.
/// * `selection` - What is selected in it.
fn counts_of_selection(mesh: &EditMesh, selection: &Selection) -> String {
    let names = [
        (Domain::Vertex, "Vertices"),
        (Domain::Edge, "Edges"),
        (Domain::Face, "Faces"),
    ];
    let counts = names.map(|(domain, name)| {
        let selected = selection.elements(domain).count();
        format!("{} {selected} / {}", tr(name), mesh.count(domain))
    });
    let triangles = format!("{} {}", tr("Triangles"), triangles(mesh));
    format!("{}   {triangles}", counts.join("   "))
}

/// How many triangles draw a mesh.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn triangles(mesh: &EditMesh) -> usize {
    mesh.count(Domain::Corner) - 2 * mesh.count(Domain::Face)
}

/// How many vertices and triangles the selected objects have, with their modifiers. `None` if they have none.
///
/// # Arguments
///
/// * `ctx` - Where the objects are.
fn counts_of_objects(ctx: &ToolContext) -> Option<String> {
    let modified = ctx.world.resource::<ModifiedMeshes>();
    let assets = ctx.world.resource::<Assets>();
    let objects = ctx.selection.entities().iter();
    let counts = objects.filter_map(|object| {
        let modified = modified.as_ref().and_then(|all| all.0.get(object));
        if let Some(modified) = modified {
            let mesh = &modified.mesh;
            return Some([mesh.count(Domain::Vertex), triangles(mesh)]);
        }
        let instance = ctx.world.get::<MeshInstance>(*object)?;
        let mesh = assets.as_ref()?.get::<Mesh>(&instance.mesh)?;
        Some([mesh.vertices().len(), mesh.indices().len() / 3])
    });
    let counts: Vec<_> = counts.collect();
    let [vertices, triangles] = [0, 1].map(|kind| counts.iter().map(|it| it[kind]).sum::<usize>());
    let lines = [
        ("Objects", counts.len()),
        ("Vertices", vertices),
        ("Triangles", triangles),
    ];
    let lines = lines.map(|(name, count)| format!("{} {count}", tr(name)));
    (!counts.is_empty()).then(|| lines.join("   "))
}

impl Known {
    /// Computes what to write about a mesh.
    ///
    /// # Arguments
    ///
    /// * `edited` - The mesh.
    /// * `measures` - The sizes that the user wants.
    fn of(edited: &Edited, measures: Measures) -> Self {
        let selection = Selection::of(&edited.mesh);
        Self {
            sizes: sizes(edited, &selection, measures),
            mesh: edited.mesh.clone(),
            place: edited.place,
            measures,
            selection,
        }
    }
}

/// The sizes of what is selected, as they are in the world. `None` if there are too many.
///
/// # Arguments
///
/// * `edited` - The mesh.
/// * `selection` - What is selected in it.
/// * `measures` - The sizes that the user wants.
fn sizes(edited: &Edited, selection: &Selection, measures: Measures) -> Option<Vec<Size>> {
    let count = |domain, is_wanted: bool| match is_wanted {
        true => selection.elements(domain).take(MOST_SIZES + 1).count(),
        false => 0,
    };
    let edges = count(Domain::Edge, measures.edge_lengths || measures.edge_angles);
    let faces = count(Domain::Face, measures.face_areas || measures.corner_angles);
    if edges.max(faces) > MOST_SIZES {
        return None;
    }
    let mut sizes = Vec::new();
    if edges > 0 {
        let topology = measures.edge_angles.then(|| Topology::new(&edited.mesh));
        let edges = selection.elements(Domain::Edge);
        sizes.extend(edges.filter_map(|edge| {
            let length = measures.edge_lengths.then(|| edge_length(edited, edge));
            let angle = topology.as_ref();
            let angle = angle.and_then(|topology| edge_angle(edited, topology, edge));
            let texts: Vec<_> = length.into_iter().chain(angle).collect();
            (!texts.is_empty()).then(|| Size {
                place: edited.edge_center(edge),
                text: texts.join("  "),
            })
        }));
    }
    if faces > 0 {
        let faces = selection.elements(Domain::Face);
        sizes.extend(faces.flat_map(|face| face_sizes(edited, face, measures)));
    }
    Some(sizes)
}

/// The length of an edge.
///
/// # Arguments
///
/// * `edited` - The mesh.
/// * `edge` - The edge.
fn edge_length(edited: &Edited, edge: u32) -> String {
    let ends = edited.mesh.edges()[edge as usize].map(|end| place_of(edited, end));
    readable_length(ends[0].distance(ends[1]))
}

/// How much the surface turns at an edge. `None` if it is not between two faces.
///
/// # Arguments
///
/// * `edited` - The mesh.
/// * `topology` - Its topology.
/// * `edge` - The edge.
fn edge_angle(edited: &Edited, topology: &Topology, edge: u32) -> Option<String> {
    let faces: Vec<_> = topology.edge_faces(edge).collect();
    let [one, other] = faces[..] else {
        return None;
    };
    let [one, other] = [one, other].map(|face| area(&corners(edited, face)));
    Some(degrees(angle_between(one, other)))
}

/// The area of a face and the angles of its corners.
///
/// # Arguments
///
/// * `edited` - The mesh.
/// * `face` - The face.
/// * `measures` - The sizes that the user wants.
fn face_sizes(edited: &Edited, face: u32, measures: Measures) -> Vec<Size> {
    const INSIDE: f32 = 0.2;
    let corners = corners(edited, face);
    let center = corners.iter().sum::<Vec3>() / corners.len() as f32;
    let whole = measures.face_areas.then(|| Size {
        place: center,
        text: readable_area(area(&corners).length()),
    });
    let count = if measures.corner_angles {
        corners.len()
    } else {
        0
    };
    let angles = (0..count).map(|index| {
        let corner = corners[index];
        let before = corners[(index + count - 1) % count] - corner;
        let after = corners[(index + 1) % count] - corner;
        let turn = angle_between(before, after);
        let is_hollow = before.cross(after).dot(area(&corners)) > 0.0;
        let whole_turn = std::f32::consts::TAU;
        Size {
            place: corner.lerp(center, INSIDE),
            text: degrees(if is_hollow { whole_turn - turn } else { turn }),
        }
    });
    whole.into_iter().chain(angles).collect()
}

/// Where a vertex is in the world.
///
/// # Arguments
///
/// * `edited` - The mesh.
/// * `vertex` - The vertex.
fn place_of(edited: &Edited, vertex: u32) -> Vec3 {
    edited.place.transform_point3(edited.mesh.position(vertex))
}

/// Where the corners of a face are in the world.
///
/// # Arguments
///
/// * `edited` - The mesh.
/// * `face` - The face.
fn corners(edited: &Edited, face: u32) -> Vec<Vec3> {
    let vertices = edited.mesh.face(face);
    vertices.vertices().map(|it| place_of(edited, it)).collect()
}

/// The direction of a face, as long as its area.
///
/// # Arguments
///
/// * `corners` - The places of its corners.
fn area(corners: &[Vec3]) -> Vec3 {
    let triangles = corners.windows(2).skip(1);
    let areas = triangles.map(|ends| (ends[0] - corners[0]).cross(ends[1] - corners[0]));
    areas.sum::<Vec3>() / 2.0
}

/// An angle, for the user.
///
/// # Arguments
///
/// * `radians` - The angle.
fn degrees(radians: f32) -> String {
    format!("{:.1}°", radians.to_degrees())
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_api::ecs::World;

    /// A square of a meter with a wall of half a meter on one side, in an object that is twice as large.
    fn corner() -> Edited {
        let points = [
            Vec3::ZERO,
            Vec3::Z,
            Vec3::new(1.0, 0.0, 1.0),
            Vec3::X,
            Vec3::new(1.0, 0.5, 1.0),
            Vec3::new(1.0, 0.5, 0.0),
        ];
        let faces = [vec![0, 1, 2, 3], vec![3, 2, 4, 5]];
        let mesh = EditMesh::new(points.to_vec(), &faces, &[]).unwrap();
        Edited {
            object: World::default().spawn(()).unwrap(),
            path: String::new(),
            mesh: Arc::new(mesh),
            place: Affine3A::from_scale(Vec3::splat(2.0)),
        }
    }

    /// What is written, in order.
    ///
    /// # Arguments
    ///
    /// * `selected` - The faces that are selected.
    /// * `measures` - The sizes that the user wants.
    fn texts(selected: &[u32], measures: Measures) -> Vec<String> {
        let edited = corner();
        let selection = Selection::of_faces(&edited.mesh, |face| selected.contains(&face));
        let sizes = sizes(&edited, &selection, measures).unwrap();
        let mut texts: Vec<_> = sizes.into_iter().map(|size| size.text).collect();
        texts.sort();
        texts
    }

    #[test]
    fn sizes_are_those_of_the_world() {
        let lengths = Measures {
            edge_lengths: true,
            ..Measures::default()
        };
        assert_eq!(
            texts(&[1], lengths),
            ["1.000 m", "1.000 m", "2.000 m", "2.000 m"]
        );
        let areas = Measures {
            face_areas: true,
            ..Measures::default()
        };
        assert_eq!(texts(&[0, 1], areas), ["2.000 m²", "4.000 m²"]);
        assert!(texts(&[], areas).is_empty());
        let corners = Measures {
            corner_angles: true,
            ..Measures::default()
        };
        assert_eq!(texts(&[0], corners), ["90.0°"; 4]);
    }

    /// Only the edge between both faces has an angle.
    #[test]
    fn an_edge_has_the_angle_of_its_faces() {
        let angles = Measures {
            edge_angles: true,
            ..Measures::default()
        };
        assert_eq!(texts(&[0], angles), ["90.0°"]);
    }

    /// An arrow whose tail goes inside.
    #[test]
    fn a_hollow_corner_turns_more_than_a_half() {
        let points = [
            Vec3::ZERO,
            Vec3::new(-1.0, 0.0, 1.0),
            Vec3::new(0.0, 0.0, 0.5),
            Vec3::new(1.0, 0.0, 1.0),
        ];
        let mesh = EditMesh::new(points.to_vec(), &[vec![0, 1, 2, 3]], &[]).unwrap();
        let arrow = Edited {
            mesh: Arc::new(mesh),
            ..corner()
        };
        let measures = Measures {
            corner_angles: true,
            ..Measures::default()
        };
        let angles = face_sizes(&arrow, 0, measures);
        assert_eq!(angles[0].text, "90.0°");
        assert_eq!(angles[2].text, "233.1°");
    }
}
