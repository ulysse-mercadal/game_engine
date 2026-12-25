//! What is drawn for a mesh: a list for each kind of element, as the shader reads them.

use bytemuck::{Pod, Zeroable};
use edit_mesh_types::{Domain, EditMesh, names, triangulate};
use mesh_tools_types::{Selection, active};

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
        let face = mesh.face(face);
        let points: Vec<_> = face.vertices().map(|it| mesh.position(it)).collect();
        let triangles = triangulate(&points).into_iter();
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
pub fn lines(mesh: &EditMesh, selection: &Selection, selects: Domain) -> Vec<[Point; 2]> {
    let is_hidden = hidden(mesh, Domain::Edge);
    let marks = [(names::SEAM, SEAM), (names::SHARP, SHARP)];
    let marks = marks.map(|(name, flag)| (mesh.values::<bool>(Domain::Edge, name), flag));
    let active = active(mesh, Domain::Edge).filter(|_| selects == Domain::Edge);
    let edges = (0..).zip(mesh.edges());
    let lines = edges.filter(|(edge, _)| !is_hidden(*edge));
    let lines = lines.map(|(edge, ends)| {
        let marks = marks.iter().filter_map(|(marked, flag)| {
            let is_marked = marked.is_some_and(|marked| marked[edge as usize]);
            is_marked.then_some(*flag)
        });
        let is_active = active == Some(edge);
        let marks = marks.sum::<u32>() | if is_active { ACTIVE } else { 0 };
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
        let by_vertex = flags(lines(&mesh, &selection, Domain::Vertex));
        assert_eq!(by_vertex, [[1, 1], [1, 0], [SEAM, SEAM], [1, 0]]);
        let by_edge = flags(lines(&mesh, &selection, Domain::Edge));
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
        let line = |selects| lines(&mesh, &selection, selects)[3][0].flags;
        assert_eq!(line(Domain::Edge), SELECTED | ACTIVE);
        assert_eq!(line(Domain::Vertex), SELECTED);
    }

    #[test]
    fn what_is_hidden_is_not_drawn() {
        let mut mesh = square();
        for domain in [Domain::Vertex, Domain::Edge, Domain::Face] {
            mesh.values_mut::<bool>(domain, names::HIDDEN)[0] = true;
        }
        let selection = Selection::of_vertices(&mesh, |_| true);
        assert_eq!(lines(&mesh, &selection, Domain::Face).len(), 3);
        assert_eq!(points(&mesh, &selection, Domain::Vertex).len(), 3);
        assert_eq!(points(&mesh, &selection, Domain::Face).len(), 0);
        assert!(fills(&mesh, &selection).is_empty());
    }
}
