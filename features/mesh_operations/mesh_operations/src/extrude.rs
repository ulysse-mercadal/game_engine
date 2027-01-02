use crate::common::{region_border, selected, selected_faces, with_selection};
use crate::faces::turned;
use crate::loops::chain::chains;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, Topology};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::{Selection, groups};
use modeling_types::{Gesture, Operation, OperationError};
use std::borrow::Cow;
use std::collections::HashSet;

/// Pulls what is selected out of the mesh, and fills the space behind it. Edges become faces,
/// and vertices alone become edges.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "mesh.extrude")]
pub struct Extrude {
    /// How far it goes, in meters.
    pub offset: Vec3,
    /// Leaves the faces where they were too, inside of the shape.
    pub keeps_faces: bool,
}

impl Operation for Extrude {
    /// Faces go straight out. Edges and vertices have no such direction.
    fn follow(&self, mesh: &EditMesh, gesture: &Gesture) -> Self {
        Self {
            offset: out_of_faces(mesh, gesture),
            ..*self
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        Ok(pull_out(mesh, &selection, self.offset, self.keeps_faces).mesh)
    }
}

/// Pulls each selected edge out of the mesh with a face behind it, but not the faces between them.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "mesh.extrude_edges")]
pub struct ExtrudeEdges {
    /// How far they go, in meters.
    pub offset: Vec3,
}

impl Operation for ExtrudeEdges {
    fn follow(&self, mesh: &EditMesh, gesture: &Gesture) -> Self {
        Self {
            offset: out_of_faces(mesh, gesture),
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let edges = Selection::of(mesh).edges;
        if !edges.contains(&true) {
            return Err(OperationError::new("no edge is selected"));
        }
        let selection = Selection {
            faces: vec![false; mesh.count(Domain::Face)],
            ..Selection::of_edges(mesh, |edge| edges[edge as usize])
        };
        Ok(pull_out(mesh, &selection, self.offset, false).mesh)
    }
}

/// Pulls each selected vertex out of the mesh with an edge behind it, but not what is between them.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "mesh.extrude_vertices")]
pub struct ExtrudeVertices {
    /// How far they go, in meters.
    pub offset: Vec3,
}

impl Operation for ExtrudeVertices {
    fn follow(&self, mesh: &EditMesh, gesture: &Gesture) -> Self {
        Self {
            offset: out_of_faces(mesh, gesture),
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = Selection {
            edges: vec![false; mesh.count(Domain::Edge)],
            faces: vec![false; mesh.count(Domain::Face)],
            ..selected(mesh)?
        };
        Ok(pull_out(mesh, &selection, self.offset, false).mesh)
    }
}

/// How far a gesture takes the selection: straight out if it has faces, and where the mouse goes if not.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `gesture` - The gesture.
fn out_of_faces(mesh: &EditMesh, gesture: &Gesture) -> Vec3 {
    let selection = Selection::of(mesh);
    let has_faces = selection.faces.contains(&true);
    gesture.offset(has_faces.then(|| selection.normal(mesh)))
}

/// How far a gesture goes where the selection looks, whatever it is held to.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `gesture` - The gesture.
pub(crate) fn along_normal(mesh: &EditMesh, gesture: &Gesture) -> f32 {
    let normal = Selection::of(mesh).normal(mesh);
    let free = Gesture {
        limit: None,
        ..*gesture
    };
    let along = || free.offset(Some(normal)).dot(normal);
    gesture.typed.unwrap_or_else(along)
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
    Ok(pull_out(mesh, &selected(mesh)?, offset, false))
}

/// Pulls elements out of a mesh, and fills the space behind them.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `selection` - The elements.
/// * `offset` - How far they go, in meters.
/// * `keeps_faces` - Whether the faces are also left where they were.
fn pull_out(mesh: &EditMesh, selection: &Selection, offset: Vec3, keeps_faces: bool) -> Pulled {
    let mesh = &*turned_along(mesh, selection, |_| offset);
    let topology = Topology::new(mesh);
    let region = Region::new(mesh, &topology, selection, keeps_faces);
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
            let corners = face.vertices().zip(face.indices());
            let corners = corners.map(|(vertex, corner)| (at(&old, vertex), Mix::copy(corner)));
            let mut corners: Vec<_> = corners.collect();
            if region.closes(index) {
                corners.reverse();
            }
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
    pull_edges(&mut builder, &topology, selection, &old, &new);
    let mut is_new = vec![false; builder.vertex_count()];
    new.iter()
        .flatten()
        .for_each(|vertex| is_new[*vertex as usize] = true);
    let mesh = builder.finish();
    let selection = Selection::of_vertices(&mesh, |vertex| is_new[vertex as usize]);
    Pulled {
        mesh: with_selection(mesh, &selection),
        ends: ends_of_shape,
    }
}

/// The mesh with the selected faces ready to be pulled: those that have nothing around them look where they go.
/// They close the shape that they leave behind, so its faces would all look inside otherwise. Faces that do not
/// go more to one of their sides than to the other stay as they are.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `selection` - What is pulled.
/// * `motion` - Where each face starts to go, of any length.
pub(crate) fn turned_along<'a>(
    mesh: &'a EditMesh,
    selection: &Selection,
    motion: impl Fn(u32) -> Vec3,
) -> Cow<'a, EditMesh> {
    /// The share of the whole below which a sum is only what is lost when numbers are rounded.
    const NOTHING: f32 = 1e-5;
    if !selection.faces.contains(&true) {
        return Cow::Borrowed(mesh);
    }
    let topology = Topology::new(mesh);
    let region = Region::new(mesh, &topology, selection, false);
    let mut sums = vec![[0.0; 2]; selection.faces.len()];
    for face in (0..selection.faces.len() as u32).filter(|face| region.is_kept(*face)) {
        let (normal, motion) = (mesh.face_area_normal(face), motion(face));
        let [forward, whole] = &mut sums[region.group[face as usize] as usize];
        *forward += normal.dot(motion);
        *whole += normal.length() * motion.length();
    }
    let turns = region.group.iter().map(|group| {
        let [forward, whole] = sums[*group as usize];
        forward < -whole * NOTHING
    });
    let turns: Vec<_> = turns.collect();
    match turns.contains(&true) {
        true => Cow::Owned(turned(mesh, &turns)),
        false => Cow::Borrowed(mesh),
    }
}

/// Pulls the edges and the vertices that are selected without a face. An edge leaves a
/// face behind it, turned like the first one that already uses the edge, or like those of the
/// edges before it in the same line. A vertex leaves an edge.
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
    let along_lines = along_lines(mesh, topology, selection);
    for edge in selection.elements(Domain::Edge) {
        if has_selected_face(topology, selection, edge) {
            continue;
        }
        let ends = match topology.edge_corners(edge) {
            corners @ [first, ..] => {
                let ends = |corner: u32| [topology.next(corner), corner];
                let goes_along = |corner: &&u32| {
                    let ends = ends(**corner).map(|corner| mesh.corner_vertex(corner));
                    along_lines.contains(&ends)
                };
                let corner = corners.iter().find(goes_along).unwrap_or(first);
                ends(*corner).map(|corner| (mesh.corner_vertex(corner), Some(corner)))
            }
            [] => {
                let [a, b] = mesh.edges()[edge as usize];
                let is_turned = along_lines.contains(&[b, a]);
                let ends = if is_turned { [b, a] } else { [a, b] };
                ends.map(|end| (end, None))
            }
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

/// Whether a face next to an edge is selected.
///
/// # Arguments
///
/// * `topology` - The topology of the mesh.
/// * `selection` - What is selected.
/// * `edge` - The edge.
fn has_selected_face(topology: &Topology, selection: &Selection, edge: u32) -> bool {
    let mut faces = topology.edge_faces(edge);
    faces.any(|face| selection.faces[face as usize])
}

/// The ends of the selected edges without any selected face, as the faces that they leave behind go along them. Those
/// of the same line all go the same way, that the faces at the border of the mesh ask for.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `selection` - What is selected.
fn along_lines(mesh: &EditMesh, topology: &Topology, selection: &Selection) -> HashSet<[u32; 2]> {
    let is_alone =
        |edge: u32| selection.edges[edge as usize] && !has_selected_face(topology, selection, edge);
    let asked = |[from, to]: [u32; 2]| {
        let corners = topology.vertex_corners(from).iter();
        let sides = corners.flat_map(|it| [(*it, 1), (topology.previous(*it), -1)]);
        let is_border = |corner: u32| topology.edge_corners(mesh.corner_edge(corner)).len() == 1;
        let votes = sides.map(|(corner, vote)| {
            let ends = [corner, topology.next(corner)].map(|it| mesh.corner_vertex(it));
            i32::from(is_border(corner) && ends.contains(&from) && ends.contains(&to)) * vote
        });
        votes.sum::<i32>()
    };
    let mut along = HashSet::new();
    for line in chains(mesh, topology, is_alone) {
        let mut vertices = line.vertices;
        if line.is_closed {
            vertices.push(vertices[0]);
        }
        let sides = vertices.windows(2).map(|ends| [ends[0], ends[1]]);
        let is_turned = sides.clone().map(asked).sum::<i32>() > 0;
        along.extend(sides.map(|[from, to]| if is_turned { [to, from] } else { [from, to] }));
    }
    along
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
    /// Every face is left behind, even when the shape is closed without it.
    keeps_faces: bool,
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
    /// * `keeps_faces` - Whether every face is left behind.
    fn new(
        mesh: &'a EditMesh,
        topology: &'a Topology,
        selection: &'a Selection,
        keeps_faces: bool,
    ) -> Self {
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
            keeps_faces,
        };
        region.keeps = region.kept_vertices();
        region
    }

    /// Whether a face leaves another one behind.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    fn is_kept(&self, face: u32) -> bool {
        self.selection.faces[face as usize] && (self.keeps_faces || self.closes(face))
    }

    /// Whether the shape needs what a face leaves behind to be closed.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    fn closes(&self, face: u32) -> bool {
        self.is_alone[self.group[face as usize] as usize]
    }

    /// Whether a face next to an edge is selected.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge.
    fn has_selected_face(&self, edge: u32) -> bool {
        has_selected_face(self.topology, self.selection, edge)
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
    fn follow(&self, mesh: &EditMesh, gesture: &Gesture) -> Self {
        Self {
            distance: along_normal(mesh, gesture),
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
