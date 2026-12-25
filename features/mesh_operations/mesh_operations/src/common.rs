use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology, names};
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
    /// Where the mesh has values for these elements.
    pub fn domain(self) -> Domain {
        match self {
            Self::Vertices => Domain::Vertex,
            Self::Edges => Domain::Edge,
            Self::Faces => Domain::Face,
        }
    }
}

/// How a number must be for an element to be found.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Compare {
    /// The same as the other number.
    #[default]
    Equal,
    /// Not the same.
    Different,
    /// Larger than the other number.
    More,
    /// Smaller than the other number.
    Less,
}

impl Compare {
    /// Whether a number is as it must be.
    ///
    /// # Arguments
    ///
    /// * `number` - The number.
    /// * `other` - The one to compare it with.
    pub fn accepts<T: PartialOrd>(self, number: T, other: T) -> bool {
        match self {
            Self::Equal => number == other,
            Self::Different => number != other,
            Self::More => number > other,
            Self::Less => number < other,
        }
    }
}

/// What to work on, if there is something.
///
/// # Arguments
///
/// * `mesh` - The mesh.
///
/// # Errors
///
/// Fails if nothing is selected.
pub fn selected(mesh: &EditMesh) -> Result<Selection, OperationError> {
    let selection = Selection::of(mesh);
    match selection.is_empty() {
        true => Err(OperationError::new("nothing is selected")),
        false => Ok(selection),
    }
}

/// The same as [`selected`], for an operation on faces.
///
/// # Arguments
///
/// * `mesh` - The mesh.
///
/// # Errors
///
/// Fails if no face is selected.
pub fn selected_faces(mesh: &EditMesh) -> Result<Selection, OperationError> {
    let selection = Selection::of(mesh);
    match selection.faces.contains(&true) {
        true => Ok(selection),
        false => Err(OperationError::new("no face is selected")),
    }
}

/// A mesh with these elements selected.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `selection` - The elements to select. It is for a mesh that has the same ones.
///
/// # Panics
///
/// Panics if the selection is for another number of elements than the mesh has.
pub fn with_selection(mut mesh: EditMesh, selection: &Selection) -> EditMesh {
    selection.write(&mut mesh);
    mesh
}

/// A mesh with these elements selected, and what goes with them.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `what` - The kind of the elements.
/// * `adds` - Whether what was selected stays so.
/// * `is_found` - Tells whether to select each element.
pub fn with_found(
    mesh: &EditMesh,
    what: Elements,
    adds: bool,
    is_found: impl Fn(u32) -> bool,
) -> EditMesh {
    let domain = what.domain();
    if !adds {
        let selection = Selection::of_elements(mesh, domain, is_found);
        return with_selection(mesh.clone(), &selection);
    }
    let old = Selection::of(mesh);
    let was_selected = |it: u32| old.list(domain)[it as usize];
    let mut new = Selection::of_elements(mesh, domain, |it| was_selected(it) || is_found(it));
    let lists = [
        (&mut new.vertices, &old.vertices),
        (&mut new.edges, &old.edges),
        (&mut new.faces, &old.faces),
    ];
    for (new, old) in lists {
        for (is_selected, was_selected) in new.iter_mut().zip(old) {
            *is_selected |= was_selected;
        }
    }
    with_selection(mesh.clone(), &new)
}

/// The middle of an element.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `what` - The kind of the element.
/// * `element` - The element.
///
/// # Panics
///
/// Panics if the mesh does not have this element.
pub fn middle(mesh: &EditMesh, what: Elements, element: u32) -> Vec3 {
    match what {
        Elements::Vertices => mesh.position(element),
        Elements::Edges => {
            let [a, b] = mesh.edges()[element as usize].map(|end| mesh.position(end));
            a.midpoint(b)
        }
        Elements::Faces => mesh.face_center(element),
    }
}

/// The elements that touch one: the other ends of the edges of a vertex, the edges that share an
/// end, or the faces on the other side of the edges. An element can come twice.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `what` - The kind of the elements.
/// * `element` - The element.
///
/// # Panics
///
/// Panics if the mesh does not have this element.
pub fn beside(mesh: &EditMesh, topology: &Topology, what: Elements, element: u32) -> Vec<u32> {
    let is_other = |it: &u32| *it != element;
    match what {
        Elements::Vertices => {
            let edges = topology.vertex_edges(element).iter();
            let ends = edges.flat_map(|edge| mesh.edges()[*edge as usize]);
            ends.filter(is_other).collect()
        }
        Elements::Edges => {
            let ends = mesh.edges()[element as usize].into_iter();
            let edges = ends.flat_map(|end| topology.vertex_edges(end)).copied();
            edges.filter(is_other).collect()
        }
        Elements::Faces => {
            let face = mesh.face(element);
            let faces = face.edges().flat_map(|edge| topology.edge_faces(edge));
            faces.filter(is_other).collect()
        }
    }
}

/// A mesh whose vertices kept their selection, with edges and faces that follow them.
///
/// # Arguments
///
/// * `mesh` - The mesh.
pub fn agreeing(mesh: EditMesh) -> EditMesh {
    let vertices = Selection::of(&mesh).vertices;
    let selection = Selection::of_vertices(&mesh, |vertex| vertices[vertex as usize]);
    with_selection(mesh, &selection)
}

/// A mesh whose faces kept their selection, with edges and vertices that follow them.
///
/// # Arguments
///
/// * `mesh` - The mesh.
pub fn agreeing_with_faces(mesh: EditMesh) -> EditMesh {
    let faces = Selection::of(&mesh).faces;
    let selection = Selection::of_faces(&mesh, |face| faces[face as usize]);
    with_selection(mesh, &selection)
}

/// Whether the user does not see a face.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `face` - The face.
pub fn is_hidden(mesh: &EditMesh, face: u32) -> bool {
    mesh.value(Domain::Face, names::HIDDEN, face)
}

/// A mesh with nothing selected.
///
/// # Arguments
///
/// * `mesh` - The mesh.
pub fn without_selection(mesh: EditMesh) -> EditMesh {
    let nothing = Selection::of_vertices(&mesh, |_| false);
    with_selection(mesh, &nothing)
}

/// Whether each element of a mesh is in a list, by number.
///
/// # Arguments
///
/// * `count` - How many elements the mesh has.
/// * `elements` - The numbers of the elements in the list, in any order.
///
/// # Panics
///
/// Panics if a number is not below `count`.
pub fn membership(count: usize, elements: impl IntoIterator<Item = u32>) -> Vec<bool> {
    let mut list = vec![false; count];
    for element in elements {
        list[element as usize] = true;
    }
    list
}

/// The edges on the border of the selected faces: each one as the corner of its
/// selected face.
///
/// # Arguments
///
/// * `topology` - The topology of the mesh.
/// * `faces` - Whether each face is selected.
/// * `edges` - How many edges the mesh has.
///
/// # Panics
///
/// Panics if the topology has fewer edges than `edges`, or more faces than `faces`.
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
///
/// # Arguments
///
/// * `count` - How many things there are.
/// * `links` - The things that are linked, by number.
///
/// # Panics
///
/// Panics if a link has a number that is not below `count`.
pub fn groups(count: usize, links: impl IntoIterator<Item = [u32; 2]>) -> Vec<u32> {
    /// The lowest number of the group of an item.
    ///
    /// # Arguments
    ///
    /// * `parents` - For each item, another one of its group. The path to the lowest one gets shorter.
    /// * `item` - The item.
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

/// Two directions across another one.
///
/// # Arguments
///
/// * `direction` - The direction, of length 1.
pub fn across(direction: Vec3) -> [Vec3; 2] {
    let side = direction.any_orthonormal_vector();
    [side, direction.cross(side)]
}
