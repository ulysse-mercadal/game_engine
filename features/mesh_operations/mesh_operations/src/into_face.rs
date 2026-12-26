use edit_mesh_types::{EditMesh, Topology};
use glam::Vec3;
use mesh_tools_types::{FlatFace, inset_point};

/// A way that goes from a corner of a face to a point between two others.
#[derive(Clone, Copy, Debug)]
pub struct IntoFace {
    pub corner: u32,
    pub way: Vec3,
    /// Both corners, with how much each one counts there.
    pub end: [(u32, f32); 2],
}

/// The way that goes inside of a face from one of its corners: to the opposite corner if it has four
/// sides, or else away from both sides of the corner, until it meets another one. `None` if there is
/// no room.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `corner` - The corner.
pub fn into_face(mesh: &EditMesh, topology: &Topology, corner: u32) -> Option<IntoFace> {
    let place = |corner: u32| mesh.position(mesh.corner_vertex(corner));
    let own = place(corner);
    let face = mesh.face(topology.corner_face(corner));
    if face.len() == 4 {
        let end = topology.next(topology.next(corner));
        return Some(IntoFace {
            corner,
            way: place(end) - own,
            end: [(end, 1.0), (end, 0.0)],
        });
    }
    let points: Vec<_> = face.vertices().map(|it| mesh.position(it)).collect();
    let flat = FlatFace::new(&points);
    let start = flat.flatten(own);
    let way = flat.flatten(inset_point(mesh, topology, corner, 1.0)) - start;
    let sides = face.indices().map(|side| [side, topology.next(side)]);
    let sides = sides.filter(|side| !side.contains(&corner));
    let met = sides.filter_map(|[from, to]| {
        let [a, b] = [from, to].map(|it| flat.flatten(place(it)) - start);
        let slope = way.perp_dot(b - a);
        let far = a.perp_dot(b - a) / slope;
        let part = a.perp_dot(way) / slope;
        let is_met = far > 0.0 && (0.0..=1.0).contains(&part);
        is_met.then_some((far, [(from, 1.0 - part), (to, part)]))
    });
    let (_, end) = met.min_by(|a, b| a.0.total_cmp(&b.0))?;
    let [(from, _), (to, part)] = end;
    let way = place(from).lerp(place(to), part) - own;
    Some(IntoFace { corner, way, end })
}

/// The way along an edge, for each face that has it.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `edge` - The edge.
/// * `vertex` - The end to start from.
pub fn along_edge(mesh: &EditMesh, topology: &Topology, edge: u32, vertex: u32) -> Vec<IntoFace> {
    let sides = topology.edge_corners(edge).iter().map(|start| {
        let ends = [*start, topology.next(*start)];
        let [corner, other] = match mesh.corner_vertex(*start) == vertex {
            true => ends,
            false => [ends[1], ends[0]],
        };
        let [from, to] = [corner, other].map(|it| mesh.position(mesh.corner_vertex(it)));
        IntoFace {
            corner,
            way: to - from,
            end: [(other, 1.0), (other, 0.0)],
        }
    });
    sides.collect()
}
