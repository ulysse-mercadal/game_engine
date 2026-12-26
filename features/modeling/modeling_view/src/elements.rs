//! What is drawn for a mesh: a list for each kind of element, as the shader reads them.

use bytemuck::{Pod, Zeroable};
use edit_mesh_types::{Domain, EditMesh, Topology, names};
use glam::Vec3;
use mesh_tools_types::{Selection, active};
use modeling_types::{Findings, MeshDetails};

/// A vertex, or the middle of a face.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, PartialEq)]
pub struct Point {
    pub position: [f32; 3],
    pub flags: u32,
}

/// The same as in the shader.
pub const SELECTED: u32 = 1;
pub const SEAM: u32 = 2;
pub const SHARP: u32 = 4;
pub const ACTIVE: u32 = 8;
pub const CREASE: u32 = 16;
pub const BEVEL_WEIGHT: u32 = 32;
/// The end of the line is the normal of a vertex, of a face or of a corner.
pub const VERTEX_NORMAL: u32 = 64;
pub const FACE_NORMAL: u32 = 128;
pub const CORNER_NORMAL: u32 = 256;
/// Has the color of a number from 0 to 255, which comes after [`FOUND_VALUE`] bits.
pub const FOUND: u32 = 512;
const FOUND_VALUE: u32 = 16;

/// Tells which elements are hidden.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `domain` - The kind of the elements.
fn hidden(mesh: &EditMesh, domain: Domain) -> impl Fn(u32) -> bool {
    let hidden = mesh.values::<bool>(domain, names::HIDDEN);
    move |index| hidden.is_some_and(|hidden| hidden[index as usize])
}

/// The triangles of the selected faces.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `selection` - What is selected in it.
pub fn fills(mesh: &EditMesh, selection: &Selection) -> Vec<[[f32; 3]; 3]> {
    let faces = selection.elements(Domain::Face).flat_map(|face| {
        let points = mesh.face(face);
        let points: Vec<_> = points.vertices().map(|it| mesh.position(it)).collect();
        let triangles = mesh.face_triangles(face).into_iter();
        let triangles = triangles.map(|corners| corners.map(|corner| points[corner].to_array()));
        triangles.collect::<Vec<_>>()
    });
    faces.collect()
}

/// The two ends of each edge. The selection goes smoothly from one to the other when the user
/// selects vertices. The last edge that they picked has its own mark.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `selection` - What is selected in it.
/// * `selects` - The kind of the elements that the user selects.
/// * `details` - The marks that they see.
pub fn lines(
    mesh: &EditMesh,
    selection: &Selection,
    selects: Domain,
    details: &MeshDetails,
) -> Vec<[Point; 2]> {
    let is_hidden = hidden(mesh, Domain::Edge);
    let marks = marks(mesh, details);
    let active = active(mesh, Domain::Edge).filter(|_| selects == Domain::Edge);
    let edges = (0..).zip(mesh.edges());
    let lines = edges.filter(|(edge, _)| !is_hidden(*edge));
    let lines = lines.map(|(edge, ends)| {
        let is_active = active == Some(edge);
        let marks = marks(edge) | if is_active { ACTIVE } else { 0 };
        ends.map(|end| {
            let is_selected = match selects {
                Domain::Vertex => selection.vertices[end as usize],
                _ => selection.edges[edge as usize],
            };
            Point {
                position: mesh.position(end).to_array(),
                flags: marks | if is_selected { SELECTED } else { 0 },
            }
        })
    });
    lines.collect()
}

/// Gives the marks of an edge.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `details` - The marks that the user sees.
fn marks(mesh: &EditMesh, details: &MeshDetails) -> impl Fn(u32) -> u32 {
    let flags = [
        (names::SEAM, SEAM, details.seams),
        (names::SHARP, SHARP, details.sharp_edges),
    ];
    let flags = flags.map(|(name, flag, is_shown)| {
        let marked = mesh.values::<bool>(Domain::Edge, name);
        (marked.filter(|_| is_shown), flag)
    });
    let weights = [
        (names::CREASE, CREASE, details.creases),
        (names::BEVEL_WEIGHT, BEVEL_WEIGHT, details.bevel_weights),
    ];
    let weights = weights.map(|(name, flag, is_shown)| {
        let weights = mesh.values::<f32>(Domain::Edge, name);
        (weights.filter(|_| is_shown), flag)
    });
    move |edge| {
        let edge = edge as usize;
        let flags = flags.iter();
        let flags = flags.filter(|(marked, _)| marked.is_some_and(|marked| marked[edge]));
        let weights = weights.iter();
        let weights = weights.filter(|(all, _)| all.is_some_and(|all| all[edge] > 0.0));
        let flags = flags.map(|(_, flag)| flag);
        flags.chain(weights.map(|(_, flag)| flag)).sum()
    }
}

/// A vertex with the color of what was found there.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `vertex` - The vertex.
/// * `value` - What was found, from 0 to 1.
fn found_point(mesh: &EditMesh, vertex: u32, value: f32) -> Point {
    let value = (value.clamp(0.0, 1.0) * 255.0).round() as u32;
    Point {
        position: mesh.position(vertex).to_array(),
        flags: FOUND | value << FOUND_VALUE,
    }
}

/// The triangles of the faces where something was found, or of all of them for the numbers of the vertices.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `findings` - What was found in it.
pub fn found_faces(mesh: &EditMesh, findings: &Findings) -> Vec<[Point; 3]> {
    let is_smooth = findings.domain == Domain::Vertex;
    if !is_smooth && findings.domain != Domain::Face {
        return Vec::new();
    }
    let is_hidden = hidden(mesh, Domain::Face);
    let is_shown = |face: &u32| is_smooth || findings.values[*face as usize] > 0.0;
    let faces = 0..mesh.count(Domain::Face) as u32;
    let faces = faces.filter(|face| is_shown(face) && !is_hidden(*face));
    let triangles = faces.flat_map(|face| {
        let vertices: Vec<_> = mesh.face(face).vertices().collect();
        let triangles = mesh.face_triangles(face).into_iter();
        let triangles = triangles.map(|corners| {
            corners.map(|corner| {
                let vertex = vertices[corner];
                let element = if is_smooth { vertex } else { face };
                found_point(mesh, vertex, findings.values[element as usize])
            })
        });
        triangles.collect::<Vec<_>>()
    });
    triangles.collect()
}

/// The edges where something was found.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `findings` - What was found in it.
pub fn found_edges(mesh: &EditMesh, findings: &Findings) -> Vec<[Point; 2]> {
    if findings.domain != Domain::Edge {
        return Vec::new();
    }
    let is_hidden = hidden(mesh, Domain::Edge);
    let edges = findings.found().filter(|edge| !is_hidden(*edge));
    let lines = edges.map(|edge| {
        let value = findings.values[edge as usize];
        mesh.edges()[edge as usize].map(|end| found_point(mesh, end, value))
    });
    lines.collect()
}

/// Where a vertex looks: the mix of its faces, each as much as its angle there. Zero without any face.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - Its topology.
/// * `faces` - Where each face looks.
/// * `vertex` - The vertex.
fn vertex_normal(mesh: &EditMesh, topology: &Topology, faces: &[Vec3], vertex: u32) -> Vec3 {
    let corners = topology.vertex_corners(vertex).iter();
    let normals = corners.map(|corner| {
        let normal = faces[topology.corner_face(*corner) as usize];
        normal * mesh.corner_angle(topology, *corner)
    });
    normals.sum::<Vec3>().normalize_or_zero()
}

/// The normals that the user sees, each from its start to its direction.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `details` - Tells which ones.
pub fn normals(mesh: &EditMesh, details: &MeshDetails) -> Vec<[Point; 2]> {
    let mut lines = Vec::new();
    let mut add = |flags, start: Vec3, normal: Vec3| {
        let ends = [start, normal].map(|end| end.to_array());
        lines.push(ends.map(|position| Point { position, flags }));
    };
    if details.face_normals {
        let is_hidden = hidden(mesh, Domain::Face);
        let faces = (0..mesh.count(Domain::Face) as u32).filter(|face| !is_hidden(*face));
        faces.for_each(|face| add(FACE_NORMAL, mesh.face_center(face), mesh.face_normal(face)));
    }
    if !details.vertex_normals && !details.corner_normals {
        return lines;
    }
    let topology = Topology::new(mesh);
    if details.vertex_normals {
        let faces = 0..mesh.count(Domain::Face) as u32;
        let faces: Vec<_> = faces.map(|face| mesh.face_normal(face)).collect();
        let is_hidden = hidden(mesh, Domain::Vertex);
        let vertices = (0..mesh.count(Domain::Vertex) as u32).filter(|it| !is_hidden(*it));
        vertices.for_each(|vertex| {
            let normal = vertex_normal(mesh, &topology, &faces, vertex);
            add(VERTEX_NORMAL, mesh.position(vertex), normal);
        });
    }
    if details.corner_normals {
        let is_hidden = hidden(mesh, Domain::Face);
        let normals = (0..).zip(mesh.corner_normals(&topology));
        let normals = normals.filter(|(corner, _)| !is_hidden(topology.corner_face(*corner)));
        normals.for_each(|(corner, normal)| {
            add(
                CORNER_NORMAL,
                mesh.position(mesh.corner_vertex(corner)),
                normal,
            );
        });
    }
    lines
}

/// The vertices, or the middle of the faces, if the user selects them.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `selection` - What is selected in it.
/// * `selects` - The kind of the elements that the user selects.
pub fn points(mesh: &EditMesh, selection: &Selection, selects: Domain) -> Vec<Point> {
    let place = |index| match selects {
        Domain::Vertex => mesh.position(index),
        _ => mesh.face_center(index),
    };
    if selects == Domain::Edge {
        return Vec::new();
    }
    let is_hidden = hidden(mesh, selects);
    let points = (0..).zip(selection.list(selects));
    let points = points.filter(|(index, _)| !is_hidden(*index));
    let active = active(mesh, selects);
    let points = points.map(|(index, is_selected)| Point {
        position: place(index).to_array(),
        flags: match is_selected {
            true if active == Some(index) => SELECTED | ACTIVE,
            true => SELECTED,
            false => 0,
        },
    });
    points.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;
    use mesh_tools_types::pick;

    fn square() -> EditMesh {
        let corners = [Vec3::ZERO, Vec3::Z, Vec3::new(1.0, 0.0, 1.0), Vec3::X];
        EditMesh::new(corners.to_vec(), &[vec![0, 1, 2, 3]], &[]).unwrap()
    }

    #[test]
    fn the_selection_is_seen_on_what_the_user_selects() {
        let mut mesh = square();
        mesh.values_mut(Domain::Edge, names::SEAM)[2] = true;
        let selection = Selection::of_vertices(&mesh, |vertex| vertex < 2);
        let flags = |lines: Vec<[Point; 2]>| -> Vec<_> {
            lines.iter().map(|ends| ends.map(|end| end.flags)).collect()
        };
        let by_vertex = flags(lines(
            &mesh,
            &selection,
            Domain::Vertex,
            &MeshDetails::default(),
        ));
        assert_eq!(by_vertex, [[1, 1], [1, 0], [SEAM, SEAM], [1, 0]]);
        let by_edge = flags(lines(
            &mesh,
            &selection,
            Domain::Edge,
            &MeshDetails::default(),
        ));
        assert_eq!(by_edge, [[1, 1], [0, 0], [SEAM, SEAM], [0, 0]]);
        assert_eq!(points(&mesh, &selection, Domain::Vertex).len(), 4);
        assert_eq!(points(&mesh, &selection, Domain::Edge).len(), 0);
        let centers = points(&mesh, &selection, Domain::Face);
        assert_eq!(centers[0].position, [0.5, 0.0, 0.5]);
        assert!(fills(&mesh, &selection).is_empty());
        let all = Selection::of_vertices(&mesh, |_| true);
        assert_eq!(fills(&mesh, &all).len(), 2);
    }

    #[test]
    fn the_last_element_that_was_picked_is_marked() {
        let mut mesh = square();
        let selection = Selection::of_vertices(&mesh, |_| true);
        selection.write(&mut mesh);
        pick(&mut mesh, Domain::Vertex, &[2, 1]);
        pick(&mut mesh, Domain::Edge, &[3]);
        let points = points(&mesh, &selection, Domain::Vertex);
        let flags: Vec<_> = points.iter().map(|point| point.flags).collect();
        assert_eq!(flags, [SELECTED, SELECTED | ACTIVE, SELECTED, SELECTED]);
        let line = |selects| lines(&mesh, &selection, selects, &MeshDetails::default())[3][0].flags;
        assert_eq!(line(Domain::Edge), SELECTED | ACTIVE);
        assert_eq!(line(Domain::Vertex), SELECTED);
    }

    #[test]
    fn only_the_marks_that_the_user_asks_for_are_drawn() {
        let mut mesh = square();
        mesh.values_mut::<bool>(Domain::Edge, names::SHARP)[0] = true;
        mesh.values_mut::<f32>(Domain::Edge, names::CREASE)[1] = 0.5;
        mesh.values_mut::<f32>(Domain::Edge, names::BEVEL_WEIGHT)[2] = 1.0;
        let flags = |details: &MeshDetails| {
            let selection = Selection::of_vertices(&mesh, |_| false);
            let lines = lines(&mesh, &selection, Domain::Edge, details).into_iter();
            lines.map(|[start, _]| start.flags).collect::<Vec<_>>()
        };
        let all = MeshDetails::default();
        assert_eq!(flags(&all), [SHARP, CREASE, BEVEL_WEIGHT, 0]);
        let creases = MeshDetails {
            sharp_edges: false,
            bevel_weights: false,
            ..all
        };
        assert_eq!(flags(&creases), [0, CREASE, 0, 0]);
    }

    #[test]
    fn normals_are_drawn_from_what_they_belong_to() {
        let mut mesh = square();
        let details = MeshDetails {
            vertex_normals: true,
            corner_normals: true,
            face_normals: true,
            ..MeshDetails::default()
        };
        assert!(normals(&mesh, &MeshDetails::default()).is_empty());
        let all = normals(&mesh, &details);
        let count = |flag| all.iter().filter(|[start, _]| start.flags == flag).count();
        assert_eq!(
            [FACE_NORMAL, VERTEX_NORMAL, CORNER_NORMAL].map(count),
            [1, 4, 4]
        );
        assert_eq!(all[0][0].position, [0.5, 0.0, 0.5]);
        assert!(
            all.iter()
                .all(|[_, normal]| normal.position == [0.0, 1.0, 0.0])
        );
        mesh.values_mut::<bool>(Domain::Face, names::HIDDEN)[0] = true;
        assert_eq!(normals(&mesh, &details).len(), 4);
    }

    #[test]
    fn what_is_found_is_drawn_where_it_is() {
        let mesh = square();
        let findings = |domain, values: &[f32]| Findings {
            domain,
            values: values.to_vec(),
        };
        let value = |point: &Point| point.flags >> FOUND_VALUE;
        assert!(found_faces(&mesh, &findings(Domain::Face, &[0.0])).is_empty());
        let face = found_faces(&mesh, &findings(Domain::Face, &[1.0]));
        assert_eq!((face.len(), value(&face[0][0])), (2, 255));
        let vertices = found_faces(&mesh, &findings(Domain::Vertex, &[0.0, 1.0, 1.0, 1.0]));
        let zeros = vertices.iter().flatten().filter(|point| value(point) == 0);
        assert!(zeros.clone().count() > 0);
        assert!(zeros.into_iter().all(|point| point.position == [0.0; 3]));
        let edges = findings(Domain::Edge, &[0.0, 0.5, 0.0, 1.0]);
        assert_eq!(found_edges(&mesh, &edges).len(), 2);
        assert!(found_faces(&mesh, &edges).is_empty());
    }

    #[test]
    fn what_is_hidden_is_not_drawn() {
        let mut mesh = square();
        for domain in [Domain::Vertex, Domain::Edge, Domain::Face] {
            mesh.values_mut::<bool>(domain, names::HIDDEN)[0] = true;
        }
        let selection = Selection::of_vertices(&mesh, |_| true);
        assert_eq!(
            lines(&mesh, &selection, Domain::Face, &MeshDetails::default()).len(),
            3
        );
        assert_eq!(points(&mesh, &selection, Domain::Vertex).len(), 3);
        assert_eq!(points(&mesh, &selection, Domain::Face).len(), 0);
        assert!(fills(&mesh, &selection).is_empty());
    }
}
