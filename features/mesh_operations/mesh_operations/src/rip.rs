//! Opens a mesh along its edges.

use crate::common::{is_hidden, membership, selected, with_selection};
use crate::drawing::Drawing;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, Topology};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::{Selection, groups};
use modeling_types::{Gesture, Operation, OperationError};
use std::collections::{BTreeMap, BTreeSet, HashMap};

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
        let moved = wound.moved(self.offset);
        if moved.is_empty() {
            return Err(OperationError::new("nothing can be opened there"));
        }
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
    /// * `moved` - The corners, each with the number of its new vertex among those of its old one.
    fn opened(&self, mesh: &EditMesh, topology: &Topology, moved: &BTreeMap<u32, u32>) -> EditMesh {
        let mut builder = MeshBuilder::new(mesh);
        for vertex in 0..mesh.count(Domain::Vertex) as u32 {
            builder.copy_vertex(vertex);
        }
        let first = builder.vertex_count() as u32;
        let mut new: HashMap<[u32; 2], u32> = HashMap::new();
        for (corner, fan) in moved {
            let vertex = mesh.corner_vertex(*corner);
            let place = mesh.position(vertex) + self.offset;
            let add = || builder.vertex(place, Mix::copy(vertex));
            new.entry([vertex, *fan]).or_insert_with(add);
        }
        let vertex = |corner: u32| {
            let vertex = mesh.corner_vertex(corner);
            match moved.get(&corner) {
                Some(fan) => new[&[vertex, *fan]],
                None => vertex,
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
            .keys()
            .flat_map(|corner| [*corner, topology.previous(*corner)]);
        let sides: BTreeSet<_> = sides.filter(|_| self.fills).collect();
        for side in sides {
            let ends = [side, topology.next(side)];
            let others = topology.edge_corners(mesh.corner_edge(side)).iter();
            let others = others.filter(|other| **other != side);
            let others = others.flat_map(|other| [*other, topology.next(*other)]);
            let others: Vec<_> = others.map(vertex).collect();
            if others.is_empty() {
                continue;
            }
            let start = |corner: u32| match others.contains(&vertex(corner)) {
                true => vertex(corner),
                false => mesh.corner_vertex(corner),
            };
            let [a, b] = ends.map(|corner| (start(corner), Mix::copy(corner)));
            let [c, d] = ends.map(|corner| (vertex(corner), Mix::copy(corner)));
            builder.face([a, b, d, c], Mix::copy(topology.corner_face(side)));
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
    /// The corners that move, each with the number of its new vertex among those of its old one.
    ///
    /// # Arguments
    ///
    /// * `offset` - Where they go.
    fn moved(&self, offset: Vec3) -> BTreeMap<u32, u32> {
        let count = self.mesh.count(Domain::Vertex);
        let edges = self.selection.elements(Domain::Edge);
        let part = groups(count, edges.map(|edge| self.mesh.edges()[edge as usize]));
        let mut choices: BTreeMap<u32, [Vec<BTreeMap<u32, u32>>; 2]> = BTreeMap::new();
        let sides = [self.along_edges(), self.around_faces(&part)];
        for (kind, sides) in sides.into_iter().enumerate() {
            for side in sides {
                let Some((corner, _)) = side.first_key_value() else {
                    continue;
                };
                let part = part[self.mesh.corner_vertex(*corner) as usize];
                choices.entry(part).or_default()[kind].push(side);
            }
        }
        let best = choices.into_values().filter_map(|[along, around]| {
            let best = self.towards(offset, along);
            best.or_else(|| self.towards(offset, around))
        });
        best.flatten().collect()
    }

    /// The corners on each side of the selected edges, where these cut the surface. Each corner has
    /// the number of its fan: the faces that stay together around its vertex.
    fn along_edges(&self) -> Vec<BTreeMap<u32, u32>> {
        let vertices: Vec<_> = self.selection.elements(Domain::Vertex).collect();
        let corners = vertices.iter();
        let corners = corners.flat_map(|it| self.topology.vertex_corners(*it));
        let corners: Vec<_> = corners.copied().collect();
        let position: HashMap<_, _> = corners.iter().copied().zip(0..).collect();
        let is_cut = |corner: u32| self.selection.edges[self.mesh.corner_edge(corner) as usize];
        let around = corners.iter().filter(|corner| !is_cut(**corner));
        let around = around.flat_map(|corner| self.across(*corner));
        let around: Vec<_> = around.map(|pair| pair.map(|it| position[&it])).collect();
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
        let mut choices: BTreeMap<u32, BTreeMap<u32, u32>> = BTreeMap::new();
        for ((corner, side), fan) in corners.iter().zip(sides).zip(fans) {
            if is_split(corner) {
                choices.entry(side).or_default().insert(*corner, fan);
            }
        }
        choices.into_values().collect()
    }

    /// The selected corners of each face in each part of the selection, where other faces share their
    /// vertex.
    ///
    /// # Arguments
    ///
    /// * `part` - The part of the selection of each vertex.
    fn around_faces(&self, part: &[u32]) -> Vec<BTreeMap<u32, u32>> {
        let vertices = self.selection.elements(Domain::Vertex);
        let corners = vertices.flat_map(|vertex| {
            let corners = self.topology.vertex_corners(vertex);
            corners.iter().filter(|_| corners.len() > 1)
        });
        let mut choices: BTreeMap<[u32; 2], BTreeMap<u32, u32>> = BTreeMap::new();
        for corner in corners {
            let part = part[self.mesh.corner_vertex(*corner) as usize];
            let place = [self.topology.corner_face(*corner), part];
            choices.entry(place).or_default().insert(*corner, *corner);
        }
        choices.into_values().collect()
    }

    /// The corners of the other faces along the side that starts at a corner, at the same vertex,
    /// each with this one.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner of a face.
    fn across(&self, corner: u32) -> Vec<[u32; 2]> {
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
            [corner, other]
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
    fn towards(
        &self,
        offset: Vec3,
        mut choices: Vec<BTreeMap<u32, u32>>,
    ) -> Option<BTreeMap<u32, u32>> {
        let face = |corner: &u32| self.topology.corner_face(*corner);
        choices.retain(|corners| corners.keys().any(|it| !is_hidden(self.mesh, face(it))));
        choices.sort_unstable();
        let along = |corners: &BTreeMap<u32, u32>| {
            let ways = corners.keys().map(|corner| {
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
                moved.push((drawing.new_on_edge(edge, part), start + self.offset));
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
