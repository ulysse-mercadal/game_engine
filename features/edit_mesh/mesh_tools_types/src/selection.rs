use edit_mesh_types::{Domain, EditMesh, Topology, names};
use glam::Vec3;

/// What is selected in a mesh. What is hidden never is.
///
/// The three lists always agree: a face that is selected has its edges and vertices selected
/// too, and an edge its two vertices.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub vertices: Vec<bool>,
    pub edges: Vec<bool>,
    pub faces: Vec<bool>,
}

impl Selection {
    /// What a mesh says that is selected.
    ///
    /// The lists of the mesh may not agree, for instance after a modifier that mixes elements
    /// that are selected with others. What goes with a face or an edge is then selected too. Hidden
    /// elements do not count.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The one that has the lists.
    pub fn of(mesh: &EditMesh) -> Self {
        let list = |domain| {
            let selected = mesh.values::<bool>(domain, names::SELECTED);
            let hidden = mesh.values::<bool>(domain, names::HIDDEN);
            let mut list = match selected {
                Some(selected) => selected.to_vec(),
                None => vec![false; mesh.count(domain)],
            };
            for (is_selected, is_hidden) in list.iter_mut().zip(hidden.unwrap_or_default()) {
                *is_selected &= !is_hidden;
            }
            list
        };
        let mut selection = Self {
            vertices: list(Domain::Vertex),
            edges: list(Domain::Edge),
            faces: list(Domain::Face),
        };
        selection.complete(mesh);
        selection
    }

    /// Adds the edges of the faces, and the vertices of the edges.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The one that this is the selection of.
    fn complete(&mut self, mesh: &EditMesh) {
        let faces = mesh.faces().zip(&self.faces);
        for (face, _) in faces.filter(|(_, is_on)| **is_on) {
            face.edges()
                .for_each(|edge| self.edges[edge as usize] = true);
        }
        let edges = mesh.edges().iter().zip(&self.edges);
        for (ends, _) in edges.filter(|(_, is_on)| **is_on) {
            ends.iter()
                .for_each(|end| self.vertices[*end as usize] = true);
        }
    }

    /// These vertices, with the edges and the faces that only have such ones. Hidden
    /// elements are left out.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `is_selected` - Tells whether to select each vertex.
    pub fn of_vertices(mesh: &EditMesh, is_selected: impl Fn(u32) -> bool) -> Self {
        let mut vertices = picked(mesh, Domain::Vertex, is_selected);
        remove_hidden(mesh, Domain::Vertex, &mut vertices);
        let edges = mesh.edges().iter();
        let mut edges: Vec<_> = edges
            .map(|ends| ends.iter().all(|end| vertices[*end as usize]))
            .collect();
        remove_hidden(mesh, Domain::Edge, &mut edges);
        let faces = mesh.faces();
        let faces = faces.map(|face| face.vertices().all(|vertex| vertices[vertex as usize]));
        let mut faces: Vec<_> = faces.collect();
        remove_hidden(mesh, Domain::Face, &mut faces);
        Self {
            vertices,
            edges,
            faces,
        }
    }

    /// These edges, with their vertices, and the faces that only have such edges.
    /// Hidden edges and faces are left out.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `is_selected` - Tells whether to select each edge.
    pub fn of_edges(mesh: &EditMesh, is_selected: impl Fn(u32) -> bool) -> Self {
        let mut edges = picked(mesh, Domain::Edge, is_selected);
        remove_hidden(mesh, Domain::Edge, &mut edges);
        let mut vertices = vec![false; mesh.count(Domain::Vertex)];
        for (ends, _) in mesh.edges().iter().zip(&edges).filter(|(_, is_on)| **is_on) {
            ends.iter().for_each(|end| vertices[*end as usize] = true);
        }
        let faces = mesh.faces();
        let faces = faces.map(|face| face.edges().all(|edge| edges[edge as usize]));
        let mut faces: Vec<_> = faces.collect();
        remove_hidden(mesh, Domain::Face, &mut faces);
        Self {
            vertices,
            edges,
            faces,
        }
    }

    /// These faces, with their edges and vertices. Hidden faces are left out.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `is_selected` - Tells whether to select each face.
    pub fn of_faces(mesh: &EditMesh, is_selected: impl Fn(u32) -> bool) -> Self {
        let mut faces = picked(mesh, Domain::Face, is_selected);
        remove_hidden(mesh, Domain::Face, &mut faces);
        let mut vertices = vec![false; mesh.count(Domain::Vertex)];
        let mut edges = vec![false; mesh.count(Domain::Edge)];
        for (face, _) in mesh.faces().zip(&faces).filter(|(_, is_on)| **is_on) {
            for (vertex, edge) in face.vertices().zip(face.edges()) {
                vertices[vertex as usize] = true;
                edges[edge as usize] = true;
            }
        }
        Self {
            vertices,
            edges,
            faces,
        }
    }

    /// These elements only, and what goes with them. Corners cannot be selected, and
    /// count as faces.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `domain` - The kind of element.
    /// * `is_selected` - Tells whether to select each element.
    pub fn of_elements(mesh: &EditMesh, domain: Domain, is_selected: impl Fn(u32) -> bool) -> Self {
        match domain {
            Domain::Vertex => Self::of_vertices(mesh, is_selected),
            Domain::Edge => Self::of_edges(mesh, is_selected),
            Domain::Face | Domain::Corner => Self::of_faces(mesh, is_selected),
        }
    }

    /// Whether each element is selected. Corners cannot be, and give the faces.
    ///
    /// # Arguments
    ///
    /// * `domain` - The kind of element.
    pub fn list(&self, domain: Domain) -> &[bool] {
        match domain {
            Domain::Vertex => &self.vertices,
            Domain::Edge => &self.edges,
            Domain::Face | Domain::Corner => &self.faces,
        }
    }

    /// The numbers of the elements that are selected.
    ///
    /// # Arguments
    ///
    /// * `domain` - The kind of element.
    pub fn elements(&self, domain: Domain) -> impl Iterator<Item = u32> + '_ {
        let list = (0..).zip(self.list(domain));
        list.filter_map(|(index, is_selected)| is_selected.then_some(index))
    }

    /// Whether no vertex is selected.
    pub fn is_empty(&self) -> bool {
        !self.vertices.contains(&true)
    }

    /// Makes it the selection of a mesh. What does not change is not written, because
    /// copies of the mesh share it.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh to change. It has the same elements.
    ///
    /// # Panics
    ///
    /// Panics if the mesh has another number of elements.
    pub fn write(&self, mesh: &mut EditMesh) {
        for domain in [Domain::Vertex, Domain::Edge, Domain::Face] {
            let new = self.list(domain);
            let old = mesh.values::<bool>(domain, names::SELECTED);
            if old != Some(new) {
                mesh.values_mut(domain, names::SELECTED)
                    .copy_from_slice(new);
            }
        }
    }

    /// The middle of the selected vertices, or the origin if there are none.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh that the selection is for.
    ///
    /// # Panics
    ///
    /// Panics if the mesh does not have one of the selected vertices.
    pub fn center(&self, mesh: &EditMesh) -> Vec3 {
        let vertices = self.elements(Domain::Vertex);
        let (sum, count) = vertices.fold((Vec3::ZERO, 0.0_f32), |(sum, count), vertex| {
            (sum + mesh.position(vertex), count + 1.0)
        });
        sum / count.max(1.0)
    }

    /// Where the selected faces look on average. If there are none, or if they cancel
    /// each other, where the faces around the selected vertices look. Up if there is no
    /// such direction.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh that the selection is for.
    ///
    /// # Panics
    ///
    /// Panics if the mesh does not have the selected faces, or has more vertices than
    /// the selection.
    pub fn normal(&self, mesh: &EditMesh) -> Vec3 {
        let faces = self.elements(Domain::Face);
        let sum: Vec3 = faces.map(|face| mesh.face_normal(face)).sum();
        if sum.length_squared() > 1e-8 {
            return sum.normalize();
        }
        let around = mesh.faces().zip(0..).filter(|(face, _)| {
            let mut vertices = face.vertices();
            vertices.any(|vertex| self.vertices[vertex as usize])
        });
        let sum: Vec3 = around.map(|(_, face)| mesh.face_normal(face)).sum();
        sum.normalize_or(Vec3::Y)
    }
}

/// Whether each element is picked.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `domain` - The kind of element.
/// * `is_picked` - Tells it for each element.
fn picked(mesh: &EditMesh, domain: Domain, is_picked: impl Fn(u32) -> bool) -> Vec<bool> {
    (0..mesh.count(domain) as u32).map(is_picked).collect()
}

/// Takes the hidden elements out of a list.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `domain` - The kind of element.
/// * `list` - Whether each element is selected.
fn remove_hidden(mesh: &EditMesh, domain: Domain, list: &mut [bool]) {
    let hidden = mesh
        .values::<bool>(domain, names::HIDDEN)
        .unwrap_or_default();
    for (is_selected, is_hidden) in list.iter_mut().zip(hidden) {
        *is_selected &= !is_hidden;
    }
}

/// The line of edges that goes on straight from this one. It crosses vertices that have four
/// edges, or follows the border of the mesh.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `edge` - The edge to start from. It comes first.
///
/// # Panics
///
/// Panics if the mesh does not have this edge.
pub fn edge_loop(mesh: &EditMesh, topology: &Topology, edge: u32) -> Vec<u32> {
    let is_border = |edge: u32| topology.edge_corners(edge).len() == 1;
    let next = |edge: u32, vertex: u32| {
        let around = topology.vertex_edges(vertex);
        if is_border(edge) {
            return only(
                around
                    .iter()
                    .copied()
                    .filter(|it| *it != edge && is_border(*it)),
            );
        }
        if around.len() != 4
            || around
                .iter()
                .any(|edge| topology.edge_corners(*edge).len() != 2)
        {
            return None;
        }
        let shares_face = |other: u32| {
            topology
                .edge_faces(edge)
                .any(|face| topology.edge_faces(other).any(|it| it == face))
        };
        only(
            around
                .iter()
                .copied()
                .filter(|it| *it != edge && !shares_face(*it)),
        )
    };
    let mut found = vec![edge];
    for mut vertex in mesh.edges()[edge as usize] {
        let mut last = edge;
        while let Some(edge) = next(last, vertex) {
            if found.contains(&edge) {
                break;
            }
            found.push(edge);
            let [a, b] = mesh.edges()[edge as usize];
            vertex = if a == vertex { b } else { a };
            last = edge;
        }
    }
    found
}

/// The edges on the other side of faces with four sides, from one face to the next.
/// After the first edge come its neighbors on each side, so the list does not follow
/// the order of the ring. Each one comes with whether it goes the other way than the
/// first.
///
///
/// The two opposite sides of a face both go around it, so edges that both start with
/// their side, or both end with it, go opposite ways.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `edge` - The edge to start from. It comes first.
///
/// # Panics
///
/// Panics if the mesh does not have this edge.
pub fn edge_ring(mesh: &EditMesh, topology: &Topology, edge: u32) -> Vec<(u32, bool)> {
    let mut is_known = vec![false; mesh.count(Domain::Edge)];
    is_known[edge as usize] = true;
    let mut found = vec![(edge, false)];
    let mut waiting = vec![(edge, false)];
    while let Some((edge, is_flipped)) = waiting.pop() {
        for corner in topology.edge_corners(edge) {
            if mesh.face(topology.corner_face(*corner)).len() != 4 {
                continue;
            }
            let across = topology.next(topology.next(*corner));
            let other = mesh.corner_edge(across);
            if std::mem::replace(&mut is_known[other as usize], true) {
                continue;
            }
            let starts = |corner| {
                mesh.edges()[mesh.corner_edge(corner) as usize][0] == mesh.corner_vertex(corner)
            };
            let is_flipped = is_flipped != (starts(*corner) == starts(across));
            found.push((other, is_flipped));
            waiting.push((other, is_flipped));
        }
    }
    found
}

/// The item, if there is exactly one.
///
/// # Arguments
///
/// * `items` - The items.
fn only(mut items: impl Iterator<Item = u32>) -> Option<u32> {
    let first = items.next()?;
    items.next().is_none().then_some(first)
}
