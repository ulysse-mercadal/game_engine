use crate::common::{region_border, selected, selected_faces, with_selection};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, Topology};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::{Selection, groups};
use modeling_types::{Gesture, Operation, OperationError};

/// Pulls what is selected out of the mesh, and fills the space behind it. Edges become faces,
/// and vertices alone become edges.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "mesh.extrude")]
pub struct Extrude {
    /// How far it goes, in meters.
    pub offset: Vec3,
}

impl Operation for Extrude {
    /// Faces go straight out. Edges and vertices have no such direction.
    fn follow(&self, mesh: &EditMesh, gesture: &Gesture) -> Self {
        let selection = Selection::of(mesh);
        let has_faces = selection.faces.contains(&true);
        let normal = has_faces.then(|| selection.normal(mesh));
        Self {
            offset: gesture.offset(normal),
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        Ok(pull(mesh, self.offset)?.mesh)
    }
}

/// A mesh once its selection was pulled out.
pub(crate) struct Pulled {
    /// The mesh, with what was pulled selected.
    pub mesh: EditMesh,
    /// The selected faces that left another one behind to close the shape, and these.
    pub ends: Vec<u32>,
}

/// Pulls what is selected out of a mesh, and fills the space behind it.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `offset` - How far it goes, in meters.
///
/// # Errors
///
/// Fails if nothing is selected.
pub(crate) fn pull(mesh: &EditMesh, offset: Vec3) -> Result<Pulled, OperationError> {
    let selection = selected(mesh)?;
    let topology = Topology::new(mesh);
    let region = Region::new(mesh, &topology, &selection);
    let mut builder = MeshBuilder::new(mesh);
    let old: Vec<_> = (0..mesh.count(Domain::Vertex) as u32)
        .map(|vertex| region.keeps[vertex as usize].then(|| builder.copy_vertex(vertex)))
        .collect();
    let new: Vec<_> = (0..mesh.count(Domain::Vertex) as u32)
        .map(|vertex| {
            let place = mesh.position(vertex) + offset;
            let is_selected = selection.vertices[vertex as usize];
            is_selected.then(|| builder.vertex(place, Mix::copy(vertex)))
        })
        .collect();
    let at = |list: &[Option<u32>], vertex: u32| list[vertex as usize].expect("it is there");
    for (edge, ends) in (0..).zip(mesh.edges()) {
        if ends.iter().all(|end| old[*end as usize].is_some()) && region.keeps_edge(edge) {
            builder.edge(ends.map(|end| at(&old, end)), Mix::copy(edge));
        }
        if selection.edges[edge as usize] {
            builder.edge(ends.map(|end| at(&new, end)), Mix::copy(edge));
        }
    }
    let mut ends_of_shape = Vec::new();
    for (index, face) in (0..).zip(mesh.faces()) {
        if !selection.faces[index as usize] {
            builder.copy_face(index, |vertex| at(&old, vertex));
            continue;
        }
        let pulled = builder.copy_face(index, |vertex| at(&new, vertex));
        if region.is_kept(index) {
            let corners = face.vertices().zip(face.indices()).rev();
            let corners = corners.map(|(vertex, corner)| (at(&old, vertex), Mix::copy(corner)));
            let left = builder.face(corners, Mix::copy(index));
            ends_of_shape.extend(pulled.into_iter().chain(left));
        }
    }
    for corner in &region.border {
        let next = topology.next(*corner);
        let ends = [*corner, next].map(|corner| (mesh.corner_vertex(corner), Some(corner)));
        let face = Mix::copy(topology.corner_face(*corner));
        wall(&mut builder, ends, &old, &new, face);
    }
    pull_edges(&mut builder, &topology, &selection, &old, &new);
    let mut is_new = vec![false; builder.vertex_count()];
    new.iter()
        .flatten()
        .for_each(|vertex| is_new[*vertex as usize] = true);
    let mesh = builder.finish();
    let selection = Selection::of_vertices(&mesh, |vertex| is_new[vertex as usize]);
    Ok(Pulled {
        mesh: with_selection(mesh, &selection),
        ends: ends_of_shape,
    })
}

/// Pulls the edges and the vertices that are selected without a face. An edge leaves a
/// face behind it, turned like the first one that already uses the edge, and a vertex
/// leaves an edge.
///
/// # Arguments
///
/// * `builder` - Where to add them. It already has the vertices.
/// * `topology` - The topology of the mesh.
/// * `selection` - What is selected.
/// * `old` - The new number of each vertex at its old place, if it is still there.
/// * `new` - The new number of each vertex once it is pulled, if it is.
fn pull_edges(
    builder: &mut MeshBuilder,
    topology: &Topology,
    selection: &Selection,
    old: &[Option<u32>],
    new: &[Option<u32>],
) {
    let mesh = builder.source();
    for edge in selection.elements(Domain::Edge) {
        let mut faces = topology.edge_faces(edge);
        if faces.any(|face| selection.faces[face as usize]) {
            continue;
        }
        let ends = match topology.edge_corners(edge) {
            [corner, ..] => [topology.next(*corner), *corner]
                .map(|corner| (mesh.corner_vertex(corner), Some(corner))),
            [] => mesh.edges()[edge as usize].map(|end| (end, None)),
        };
        let face = topology
            .edge_faces(edge)
            .next()
            .map_or(Mix::nothing(), Mix::copy);
        wall(builder, ends, old, new, face);
    }
    for vertex in selection.elements(Domain::Vertex) {
        let mut edges = topology.vertex_edges(vertex).iter();
        let is_alone = !edges.any(|edge| selection.edges[*edge as usize]);
        if let (true, Some(old), Some(new)) = (is_alone, old[vertex as usize], new[vertex as usize])
        {
            builder.edge([old, new], Mix::nothing());
        }
    }
}

/// Adds a face from the old place of an edge to the new one. Nothing is added if one of
/// the ends has no old or no new place.
///
/// # Arguments
///
/// * `builder` - Where to add it.
/// * `a` - The vertex at the first end.
/// * `a_corner` - The corner to copy at the first end, if there is one.
/// * `b` - The vertex at the other end.
/// * `b_corner` - The corner to copy at the other end, if there is one.
/// * `old` - The new number of each vertex at its old place, if it is still there.
/// * `new` - The new number of each vertex once it is pulled, if it is.
/// * `face` - What the new face is made from.
fn wall(
    builder: &mut MeshBuilder,
    [(a, a_corner), (b, b_corner)]: [(u32, Option<u32>); 2],
    old: &[Option<u32>],
    new: &[Option<u32>],
    face: Mix,
) {
    let mix = |corner: Option<u32>| corner.map_or(Mix::nothing(), Mix::copy);
    let [old_a, old_b] = [a, b].map(|end| old[end as usize]);
    let [new_a, new_b] = [a, b].map(|end| new[end as usize]);
    if let (Some(old_a), Some(old_b), Some(new_a), Some(new_b)) = (old_a, old_b, new_a, new_b) {
        let corners = [
            (old_a, mix(a_corner)),
            (old_b, mix(b_corner)),
            (new_b, mix(b_corner)),
            (new_a, mix(a_corner)),
        ];
        builder.face(corners, face);
    }
}

/// The selected faces, and what stays behind them.
struct Region<'a> {
    mesh: &'a EditMesh,
    topology: &'a Topology,
    selection: &'a Selection,
    border: Vec<u32>,
    /// Groups of faces that touch each other, and those that have nothing around them. Such a
    /// group leaves its faces behind, turned over, so that the shape is closed.
    group: Vec<u32>,
    is_alone: Vec<bool>,
    /// Vertices that stay where they were.
    keeps: Vec<bool>,
}

impl<'a> Region<'a> {
    /// Finds the groups of selected faces, and what stays behind them.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `topology` - The topology of `mesh`.
    /// * `selection` - What is selected.
    fn new(mesh: &'a EditMesh, topology: &'a Topology, selection: &'a Selection) -> Self {
        let faces = &selection.faces;
        let border = region_border(topology, faces, mesh.count(Domain::Edge));
        let links = selection.elements(Domain::Edge).filter_map(|edge| {
            let mut selected = topology
                .edge_faces(edge)
                .filter(|face| faces[*face as usize]);
            Some([selected.next()?, selected.next()?])
        });
        let group = groups(faces.len(), links);
        let mut is_alone = vec![false; faces.len()];
        let group_of = |corner: &u32| group[topology.corner_face(*corner) as usize] as usize;
        border
            .iter()
            .for_each(|corner| is_alone[group_of(corner)] = true);
        for corner in &border {
            if topology.edge_corners(mesh.corner_edge(*corner)).len() > 1 {
                is_alone[group_of(corner)] = false;
            }
        }
        let mut region = Self {
            keeps: Vec::new(),
            mesh,
            topology,
            selection,
            border,
            group,
            is_alone,
        };
        region.keeps = region.kept_vertices();
        region
    }

    /// Whether a face leaves another one behind, to close the shape.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    fn is_kept(&self, face: u32) -> bool {
        let group = self.group[face as usize] as usize;
        self.selection.faces[face as usize] && self.is_alone[group]
    }

    /// Whether a face next to an edge is selected.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge.
    fn has_selected_face(&self, edge: u32) -> bool {
        let mut faces = self.topology.edge_faces(edge);
        faces.any(|face| self.selection.faces[face as usize])
    }

    /// Whether an edge stays. Those between two faces that leave are gone.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge.
    fn keeps_edge(&self, edge: u32) -> bool {
        let mut faces = self.topology.edge_faces(edge).peekable();
        let is_border = self.topology.edge_corners(edge).len() == 1;
        faces.peek().is_none()
            || is_border
            || faces.any(|face| !self.selection.faces[face as usize] || self.is_kept(face))
    }

    fn kept_vertices(&self) -> Vec<bool> {
        let count = self.mesh.count(Domain::Vertex) as u32;
        let mut keeps: Vec<_> = (0..count)
            .map(|vertex| {
                let mut faces = self.topology.vertex_faces(vertex).peekable();
                faces.peek().is_none()
                    || faces.any(|face| !self.selection.faces[face as usize] || self.is_kept(face))
            })
            .collect();
        for (edge, ends) in (0..).zip(self.mesh.edges()) {
            if !self.has_selected_face(edge) {
                ends.iter().for_each(|end| keeps[*end as usize] = true);
            }
        }
        for corner in &self.border {
            for corner in [*corner, self.topology.next(*corner)] {
                keeps[self.mesh.corner_vertex(corner) as usize] = true;
            }
        }
        keeps
    }
}

/// Pulls each selected face alone, along the direction that it looks to.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "mesh.extrude_faces")]
pub struct ExtrudeFaces {
    /// How far each face goes, in meters. Below 0, it goes inside.
    pub distance: f32,
}

impl Operation for ExtrudeFaces {
    fn follow(&self, _: &EditMesh, gesture: &Gesture) -> Self {
        Self {
            distance: gesture.typed.unwrap_or(gesture.away),
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected_faces(mesh)?;
        let topology = Topology::new(mesh);
        let place = |corner| {
            let normal = mesh.face_normal(topology.corner_face(corner));
            mesh.position(mesh.corner_vertex(corner)) + normal * self.distance
        };
        Ok(ring_faces(mesh, &selection, place))
    }
}

/// Replaces each selected face by a smaller or a moved one, with faces around it.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `selection` - What is selected.
/// * `place` - Gives the new position of each corner.
///
/// # Panics
///
/// Panics if the selection is for a mesh with fewer faces.
pub fn ring_faces(mesh: &EditMesh, selection: &Selection, place: impl Fn(u32) -> Vec3) -> EditMesh {
    let mut builder = MeshBuilder::new(mesh);
    for vertex in 0..mesh.count(Domain::Vertex) as u32 {
        builder.copy_vertex(vertex);
    }
    for (edge, ends) in (0..).zip(mesh.edges()) {
        builder.edge(*ends, Mix::copy(edge));
    }
    let mut inside = Vec::new();
    for (index, face) in (0..).zip(mesh.faces()) {
        if !selection.faces[index as usize] {
            builder.copy_face(index, |vertex| vertex);
            continue;
        }
        let corners: Vec<_> = face.vertices().zip(face.indices()).collect();
        let new = corners
            .iter()
            .map(|(vertex, corner)| (builder.vertex(place(*corner), Mix::copy(*vertex)), *corner));
        let new: Vec<_> = new.collect();
        for side in 0..corners.len() {
            let next = (side + 1) % corners.len();
            let ring = [corners[side], corners[next], new[next], new[side]];
            let ring = ring.map(|(vertex, corner)| (vertex, Mix::copy(corner)));
            builder.face(ring, Mix::copy(index));
        }
        let new = new
            .into_iter()
            .map(|(vertex, corner)| (vertex, Mix::copy(corner)));
        inside.extend(builder.face(new, Mix::copy(index)));
    }
    let mesh = builder.finish();
    let selection = Selection::of_faces(&mesh, |face| inside.binary_search(&face).is_ok());
    with_selection(mesh, &selection)
}
