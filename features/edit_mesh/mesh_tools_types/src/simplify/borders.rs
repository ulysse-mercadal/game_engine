//! The edges that can be seen on a surface, which stay in place.

use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use edit_mesh_types::{Attribute, Domain, EditMesh, Mix, Topology, names};

/// The lines that can be seen on a surface, and that a change can still go across.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub struct CrossedLines {
    /// Where the surface is cut to lay an image on it.
    pub seams: bool,
    /// The edges that the user marked as sharp.
    pub sharp: bool,
    /// Where the material changes.
    pub materials: bool,
    /// Where the texture coordinates or the colors change.
    pub coordinates: bool,
}

/// Finds the corners of each vertex that have the same attributes. Returns what each group is
/// made from, and the group of each corner. What only tools use does not count, nor does the diagonal
/// that a face is drawn along: they do not show on the surface. The directions that were chosen for
/// the light do not either, because they are along axes of their own at each corner.
///
/// # Arguments
///
/// * `mesh` - The one with the corners.
/// * `topology` - The one of this mesh.
pub fn shared_corners(mesh: &EditMesh, topology: &Topology) -> (Vec<Mix>, Vec<u32>) {
    let attributes = mesh.attributes().iter();
    let attributes = attributes.filter(|attribute| {
        let is_seen = !attribute.name.starts_with(names::FOR_TOOLS);
        let counts = ![names::DIAGONAL, names::NORMAL].contains(&attribute.name.as_str());
        attribute.domain == Domain::Corner && is_seen && counts
    });
    let attributes: Vec<&Attribute> = attributes.collect();
    let is_same = |one: u32, other: u32| {
        let mut attributes = attributes.iter();
        attributes.all(|attribute| attribute.values.is_same(one, other))
    };
    let mut groups = Vec::new();
    let mut group_of = vec![0; mesh.count(Domain::Corner)];
    for vertex in 0..mesh.count(Domain::Vertex) as u32 {
        let first = groups.len();
        for corner in topology.vertex_corners(vertex) {
            let mut known = groups[first..].iter();
            let known = known.position(|other| is_same(*corner, *other));
            let group = first + known.unwrap_or(groups.len() - first);
            if group == groups.len() {
                groups.push(*corner);
            }
            group_of[*corner as usize] = group as u32;
        }
    }
    (groups.into_iter().map(Mix::copy).collect(), group_of)
}

/// Whether each edge can be seen on the surface: it is where the surface stops, where the user
/// marked it, or where the attributes or the material change.
///
/// # Arguments
///
/// * `mesh` - The one with the edges.
/// * `topology` - The one of this mesh.
/// * `corner_of` - Where the attributes of each corner are.
/// * `crossed` - The lines that do not count.
pub fn borders(
    mesh: &EditMesh,
    topology: &Topology,
    corner_of: &[u32],
    crossed: CrossedLines,
) -> Vec<bool> {
    let marks = [(names::SEAM, crossed.seams), (names::SHARP, crossed.sharp)];
    let marks = marks.into_iter().filter(|(_, is_crossed)| !is_crossed);
    let marks = marks.filter_map(|(name, _)| mesh.values::<bool>(Domain::Edge, name));
    let marks: Vec<_> = marks.collect();
    let is_border = |edge: u32| {
        let [one, other] = *topology.edge_corners(edge) else {
            return true;
        };
        let ends = |corner: u32, is_turned: bool| {
            let ends = [corner, topology.next(corner)].map(|it| corner_of[it as usize]);
            if is_turned { [ends[1], ends[0]] } else { ends }
        };
        let is_turned = mesh.corner_vertex(one) != mesh.corner_vertex(other);
        let materials = [one, other].map(|it| mesh.face_material(topology.corner_face(it)));
        let is_same = ends(one, false) == ends(other, is_turned);
        (!crossed.materials && materials[0] != materials[1])
            || (!crossed.coordinates && !is_same)
            || marks.iter().any(|marks| marks[edge as usize])
    };
    (0..mesh.count(Domain::Edge) as u32)
        .map(is_border)
        .collect()
}

/// Whether each edge can be seen on the surface: the surface stops there, the user marked it, or
/// the material or the texture coordinates change.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `crossed` - The lines that do not count.
pub fn seen_edges(mesh: &EditMesh, topology: &Topology, crossed: CrossedLines) -> Vec<bool> {
    let (_, corner_of) = shared_corners(mesh, topology);
    borders(mesh, topology, &corner_of, crossed)
}
