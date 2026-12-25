//! Opens a mesh along its edges.

use crate::common::{groups, is_hidden, membership, selected, with_selection};
use crate::drawing::Drawing;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, Topology};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::Selection;
use modeling_types::{Gesture, Operation, OperationError};
use std::collections::{BTreeSet, HashMap};

/// Opens the mesh along the selected edges, or at the selected vertices, and moves one side: the one
/// that is where it goes.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "mesh.rip")]
pub struct Rip {
    /// How far this side goes, in meters.
    pub offset: Vec3,
    /// Fills the hole.
    pub fills: bool,
}

impl Operation for Rip {
    fn follow(&self, _: &EditMesh, gesture: &Gesture) -> Self {
        Self {
            offset: gesture.offset(None),
            ..self.clone()
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let topology = Topology::new(mesh);
        let wound = Wound {
            mesh,
            topology: &topology,
            selection: &selection,
        };
        let moved = wound.along_edges(self.offset);
        let moved = moved.or_else(|| wound.around_face(self.offset));
        let moved = moved.ok_or_else(|| OperationError::new("nothing can be opened there"))?;
        Ok(self.opened(mesh, &topology, &moved))
    }
}

impl Rip {
    /// Gives new vertices to some corners, and moves them.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `topology` - The topology of `mesh`.
    /// * `moved` - The corners.
    fn opened(&self, mesh: &EditMesh, topology: &Topology, moved: &BTreeSet<u32>) -> EditMesh {
        let mut builder = MeshBuilder::new(mesh);
        for vertex in 0..mesh.count(Domain::Vertex) as u32 {
            builder.copy_vertex(vertex);
        }
        let first = builder.vertex_count() as u32;
        let mut new: HashMap<u32, u32> = HashMap::new();
        for corner in moved {
            let vertex = mesh.corner_vertex(*corner);
            let place = mesh.position(vertex) + self.offset;
            let add = || builder.vertex(place, Mix::copy(vertex));
            new.entry(vertex).or_insert_with(add);
        }
        let vertex = |corner: u32| {
            let vertex = mesh.corner_vertex(corner);
            match moved.contains(&corner) {
                true => new[&vertex],
                false => vertex,
            }
        };
        for (edge, ends) in (0..).zip(mesh.edges()) {
            let corners = topology.edge_corners(edge);
            for corner in corners {
                let ends = [*corner, topology.next(*corner)].map(vertex);
                builder.edge(ends, Mix::copy(edge));
            }
            if corners.is_empty() {
                builder.edge(*ends, Mix::copy(edge));
            }
        }
        for (index, face) in (0..).zip(mesh.faces()) {
            let corners = face
                .indices()
                .map(|corner| (vertex(corner), Mix::copy(corner)));
            builder.face(corners, Mix::copy(index));
        }
        let sides = moved
            .iter()
            .flat_map(|corner| [*corner, topology.previous(*corner)]);
        let sides: BTreeSet<_> = sides.filter(|_| self.fills).collect();
        for side in sides {
            let ends = [side, topology.next(side)];
            let is_moved = |vertex: u32| {
                let mut corners = ends.iter().filter(|it| mesh.corner_vertex(**it) == vertex);
                corners.any(|corner| moved.contains(corner))
            };
            let others = topology.edge_corners(mesh.corner_edge(side)).iter();
            let is_open = others.filter(|other| **other != side).any(|other| {
                let mut ends = [*other, topology.next(*other)].into_iter();
                ends.any(|it| moved.contains(&it) != is_moved(mesh.corner_vertex(it)))
            });
            if is_open {
                let [a, b] = ends.map(|corner| (mesh.corner_vertex(corner), Mix::copy(corner)));
                let [c, d] = ends.map(|corner| (vertex(corner), Mix::copy(corner)));
                builder.face([a, b, d, c], Mix::copy(topology.corner_face(side)));
            }
        }
        let mesh = builder.finish();
        let is_new = |vertex: u32| (first..first + new.len() as u32).contains(&vertex);
        let selection = Selection::of_vertices(&mesh, is_new);
        with_selection(mesh, &selection)
    }
}

/// Where a mesh can be opened.
struct Wound<'a> {
    mesh: &'a EditMesh,
    topology: &'a Topology,
    selection: &'a Selection,
}

impl Wound<'_> {
    /// The corners on one side of the selected edges. `None` if these do not cut the surface.
    ///
    /// # Arguments
    ///
    /// * `offset` - Where they go.
    fn along_edges(&self, offset: Vec3) -> Option<BTreeSet<u32>> {
        let vertices: Vec<_> = self.selection.elements(Domain::Vertex).collect();
        let corners = vertices
            .iter()
            .flat_map(|it| self.topology.vertex_corners(*it));
        let corners: Vec<_> = corners.copied().collect();
        let position: HashMap<_, _> = corners.iter().copied().zip(0..).collect();
        let is_cut = |corner: u32| self.selection.edges[self.mesh.corner_edge(corner) as usize];
        let around = corners.iter().flat_map(|corner| self.across(*corner));
        let around = around.filter(|(side, _)| !is_cut(*side));
        let around: Vec<_> = around
            .map(|(_, pair)| pair.map(|it| position[&it]))
            .collect();
        let fans = groups(corners.len(), around.iter().copied());
        let mut parts: HashMap<u32, BTreeSet<u32>> = HashMap::new();
        for (corner, fan) in corners.iter().zip(&fans) {
            let vertex = self.mesh.corner_vertex(*corner);
            parts.entry(vertex).or_default().insert(*fan);
        }
        let is_split = |corner: &u32| parts[&self.mesh.corner_vertex(*corner)].len() > 1;
        let along = corners.iter().copied().filter(|corner| {
            let next = self.topology.next(*corner);
            is_cut(*corner) && is_split(corner) && is_split(&next)
        });
        let along =
            along.map(|corner| [corner, self.topology.next(corner)].map(|it| position[&it]));
        let sides = groups(corners.len(), around.iter().copied().chain(along));
        let mut choices: HashMap<u32, BTreeSet<u32>> = HashMap::new();
        for (corner, side) in corners.iter().zip(sides) {
            if is_split(corner) {
                choices.entry(side).or_default().insert(*corner);
            }
        }
        let choices = choices.into_values().collect();
        self.towards(offset, choices)
    }

    /// The corners of the face around the selected vertices that is the most where they go.
    ///
    /// # Arguments
    ///
    /// * `offset` - Where they go.
    fn around_face(&self, offset: Vec3) -> Option<BTreeSet<u32>> {
        let vertices = self.selection.elements(Domain::Vertex);
        let faces = vertices.flat_map(|vertex| self.topology.vertex_faces(vertex));
        let faces: BTreeSet<_> = faces.collect();
        let choices = faces.into_iter().map(|face| {
            let corners = self.mesh.face(face).indices();
            let is_taken = |corner: &u32| {
                let vertex = self.mesh.corner_vertex(*corner);
                let is_shared = self.topology.vertex_corners(vertex).len() > 1;
                is_shared && self.selection.vertices[vertex as usize]
            };
            corners.filter(is_taken).collect::<BTreeSet<_>>()
        });
        self.towards(
            offset,
            choices.filter(|corners| !corners.is_empty()).collect(),
        )
    }

    /// The corners of the next face around a vertex, with the corner that starts the side between
    /// both.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner of a face.
    fn across(&self, corner: u32) -> Vec<(u32, [u32; 2])> {
        let vertex = self.mesh.corner_vertex(corner);
        let sides = self
            .topology
            .edge_corners(self.mesh.corner_edge(corner))
            .iter();
        let others = sides.filter(|side| **side != corner).map(|side| {
            let is_same = self.mesh.corner_vertex(*side) == vertex;
            let other = if is_same {
                *side
            } else {
                self.topology.next(*side)
            };
            (corner, [corner, other])
        });
        others.collect()
    }

    /// The corners whose faces are the most in a direction. Hidden faces do not count. `None` without
    /// a choice.
    ///
    /// # Arguments
    ///
    /// * `offset` - The direction.
    /// * `choices` - The corners to choose from.
    fn towards(&self, offset: Vec3, mut choices: Vec<BTreeSet<u32>>) -> Option<BTreeSet<u32>> {
        let face = |corner: &u32| self.topology.corner_face(*corner);
        choices.retain(|corners| corners.iter().any(|it| !is_hidden(self.mesh, face(it))));
        choices.sort_unstable();
        let along = |corners: &BTreeSet<u32>| {
            let ways = corners.iter().map(|corner| {
                let place = self.mesh.position(self.mesh.corner_vertex(*corner));
                (self.mesh.face_center(face(corner)) - place).normalize_or_zero()
            });
            ways.sum::<Vec3>().normalize_or_zero().dot(offset)
        };
        let choices = choices.into_iter().rev();
        choices.max_by(|a, b| along(a).total_cmp(&along(b)))
    }
}

/// Puts a new vertex on an edge of each selected one, and moves it: the edge that goes the most where
/// it does. The faces around get a side more.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "mesh.rip_extend")]
pub struct RipExtend {
    /// How far the new vertices go, in meters.
    pub offset: Vec3,
}

impl Operation for RipExtend {
    fn follow(&self, _: &EditMesh, gesture: &Gesture) -> Self {
        Self {
            offset: gesture.offset(None),
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let topology = Topology::new(mesh);
        let mut drawing = Drawing::new(mesh, &topology);
        let mut moved = Vec::new();
        for vertex in selection.elements(Domain::Vertex) {
            let start = mesh.position(vertex);
            let edges = topology.vertex_edges(vertex).iter().map(|edge| {
                let [a, b] = mesh.edges()[*edge as usize];
                let end = mesh.position(if a == vertex { b } else { a });
                let along = (end - start).normalize_or_zero().dot(self.offset);
                (along, *edge, a == vertex, start.distance(end))
            });
            let best = edges.max_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((along, edge, is_first, length)) = best {
                let part = (along / length.max(f32::MIN_POSITIVE)).clamp(1e-3, 0.499);
                let part = if is_first { part } else { 1.0 - part };
                moved.push((drawing.on_edge(edge, part), start + self.offset));
            }
        }
        if moved.is_empty() {
            return Err(OperationError::new("no edge starts from there"));
        }
        let mut mesh = drawing.finish().mesh;
        let positions = mesh.positions_mut();
        moved
            .iter()
            .for_each(|(vertex, place)| positions[*vertex as usize] = *place);
        let is_new = moved.into_iter().map(|(vertex, _)| vertex);
        let is_new = membership(mesh.count(Domain::Vertex), is_new);
        let selection = Selection::of_vertices(&mesh, |vertex| is_new[vertex as usize]);
        Ok(with_selection(mesh, &selection))
    }
}
