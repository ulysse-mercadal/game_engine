use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology};
use glam::Vec3;
use mesh_tools_types::Selection;
use modeling_types::OperationError;

/// What the user selects, for operations that need to know it.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Elements {
    #[default]
    Vertices,
    Edges,
    Faces,
}

impl Elements {
    pub fn domain(self) -> Domain {
        match self {
            Self::Vertices => Domain::Vertex,
            Self::Edges => Domain::Edge,
            Self::Faces => Domain::Face,
        }
    }
}

/// What to work on, if there is something.
pub fn selected(mesh: &EditMesh) -> Result<Selection, OperationError> {
    let selection = Selection::of(mesh);
    match selection.is_empty() {
        true => Err(OperationError::new("nothing is selected")),
        false => Ok(selection),
    }
}

/// The same as [`selected`], for an operation on faces.
pub fn selected_faces(mesh: &EditMesh) -> Result<Selection, OperationError> {
    let selection = Selection::of(mesh);
    match selection.faces.contains(&true) {
        true => Ok(selection),
        false => Err(OperationError::new("no face is selected")),
    }
}

/// A mesh with these elements selected.
pub fn with_selection(mut mesh: EditMesh, selection: &Selection) -> EditMesh {
    selection.write(&mut mesh);
    mesh
}

/// A mesh whose vertices kept their selection, with edges and faces that follow them.
pub fn agreeing(mesh: EditMesh) -> EditMesh {
    let vertices = Selection::of(&mesh).vertices;
    let selection = Selection::of_vertices(&mesh, |vertex| vertices[vertex as usize]);
    with_selection(mesh, &selection)
}

/// A mesh with nothing selected.
pub fn without_selection(mesh: EditMesh) -> EditMesh {
    let nothing = Selection::of_vertices(&mesh, |_| false);
    with_selection(mesh, &nothing)
}

/// Tells for a list of new elements whether each one is in it.
pub fn membership(count: usize, elements: impl IntoIterator<Item = u32>) -> Vec<bool> {
    let mut list = vec![false; count];
    for element in elements {
        list[element as usize] = true;
    }
    list
}

/// Edges on the border of the selected faces: each one as the corner of its selected face.
pub fn region_border(topology: &Topology, faces: &[bool], edges: usize) -> Vec<u32> {
    let edges = 0..edges as u32;
    let corners = edges.filter_map(|edge| {
        let corners = topology.edge_corners(edge).iter().copied();
        let is_selected = |corner: &u32| faces[topology.corner_face(*corner) as usize];
        let mut selected = corners.filter(is_selected);
        let first = selected.next()?;
        selected.next().is_none().then_some(first)
    });
    corners.collect()
}

/// Groups things that are linked two by two. Gives a number to each one, the same for those of
/// a group.
pub fn groups(count: usize, links: impl IntoIterator<Item = [u32; 2]>) -> Vec<u32> {
    fn root(parents: &mut [u32], mut item: u32) -> u32 {
        while parents[item as usize] != item {
            parents[item as usize] = parents[parents[item as usize] as usize];
            item = parents[item as usize];
        }
        item
    }
    let mut parents: Vec<_> = (0..count as u32).collect();
    for [a, b] in links {
        let [a, b] = [a, b].map(|item| root(&mut parents, item));
        parents[a.max(b) as usize] = a.min(b);
    }
    (0..count as u32)
        .map(|item| root(&mut parents, item))
        .collect()
}

/// Two directions across this one, which must have a length of 1.
pub fn across(direction: Vec3) -> [Vec3; 2] {
    let side = direction.any_orthonormal_vector();
    [side, direction.cross(side)]
}
