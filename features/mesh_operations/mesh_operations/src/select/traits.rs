//! Finds elements by what they are.

use crate::common::{Compare, Elements, beside, groups, middle, with_found};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology, names};
use engine_api::ecs::Component;
use mesh_tools_types::active;
use modeling_types::{Operation, OperationError};

/// Selects the edges where the surface turns a lot.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.select_sharp")]
pub struct SelectSharp {
    /// From how much the surface turns, in radians.
    pub angle: f32,
    /// Adds to what is selected.
    pub adds: bool,
}

impl Default for SelectSharp {
    fn default() -> Self {
        Self {
            angle: 30.0_f32.to_radians(),
            adds: true,
        }
    }
}

impl Operation for SelectSharp {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let topology = Topology::new(mesh);
        let is_sharp = |edge: u32| match topology.edge_corners(edge) {
            [a, b] => face_angle(mesh, &topology, *a, *b) >= self.angle,
            _ => false,
        };
        Ok(with_found(mesh, Elements::Edges, self.adds, is_sharp))
    }
}

/// How much the surface turns from one side of an edge to the other, in radians.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `one` - The edge as one of its faces has it.
/// * `other` - The edge as the other face has it.
pub fn face_angle(mesh: &EditMesh, topology: &Topology, one: u32, other: u32) -> f32 {
    let [a, b] = [one, other].map(|corner| mesh.face_normal(topology.corner_face(corner)));
    let is_turned_over = mesh.corner_vertex(one) == mesh.corner_vertex(other);
    a.angle_between(if is_turned_over { -b } else { b })
}

/// An axis of the mesh.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Axis {
    /// The first one.
    #[default]
    X,
    /// The one that goes up.
    Y,
    /// The last one.
    Z,
}

/// Where elements are, from another one.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    /// Where the numbers are larger.
    #[default]
    Above,
    /// Where the numbers are smaller.
    Below,
    /// At the same place along the axis.
    Level,
}

/// Selects everything that is on one side of the last element that was picked.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.select_side")]
pub struct SelectSide {
    /// The kind of the elements.
    pub what: Elements,
    /// The axis to look along.
    pub axis: Axis,
    /// The side to select.
    pub side: Side,
    /// How far on the other side an element still counts, in meters.
    pub reach: f32,
}

impl Default for SelectSide {
    fn default() -> Self {
        Self {
            what: Elements::default(),
            axis: Axis::default(),
            side: Side::default(),
            reach: 1e-4,
        }
    }
}

impl Operation for SelectSide {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let last = active(mesh, self.what.domain());
        let last = last.ok_or_else(|| OperationError::new("no element was picked"))?;
        let along = |element: u32| middle(mesh, self.what, element)[self.axis as usize];
        let start = along(last);
        let is_found = |element: u32| {
            let away = along(element) - start;
            match self.side {
                Side::Above => away >= -self.reach,
                Side::Below => away <= self.reach,
                Side::Level => away.abs() <= self.reach,
            }
        };
        Ok(with_found(mesh, self.what, true, is_found))
    }
}

/// Selects what has a value: a mark that is on, or a number that is large enough.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.select_by_attribute")]
pub struct SelectByAttribute {
    /// The name of the values, such as `seam`, `sharp`, `smooth`, `crease` or `material`. The first
    /// marks of the mesh if it is empty.
    pub name: String,
    /// The number that is large enough.
    pub from: f32,
    /// Adds to what is selected.
    pub adds: bool,
}

impl Default for SelectByAttribute {
    fn default() -> Self {
        Self {
            name: String::new(),
            from: 0.5,
            adds: true,
        }
    }
}

impl Operation for SelectByAttribute {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let whats = [Elements::Vertices, Elements::Edges, Elements::Faces];
        let seen = mesh.attributes().iter();
        let mut seen = seen.filter(|it| !it.name.starts_with(names::FOR_TOOLS));
        let found = seen.find_map(|attribute| {
            let domain = attribute.domain;
            let what = whats.into_iter().find(|it| it.domain() == domain)?;
            let list = is_large_enough(mesh, domain, &attribute.name, self.from);
            let is_mark = mesh.values::<bool>(domain, &attribute.name).is_some();
            let is_wanted = match self.name.is_empty() {
                true => is_mark,
                false => attribute.name == self.name,
            };
            is_wanted.then_some((what, list?))
        });
        let missing = || match self.name.is_empty() {
            true => OperationError::new("nothing has a mark in the mesh"),
            false => OperationError::new("the mesh has no such values"),
        };
        let (what, list) = found.ok_or_else(missing)?;
        Ok(with_found(mesh, what, self.adds, |it| list[it as usize]))
    }
}

/// Tells for each element whether a mark is on, or a number large enough. `None` if the values are
/// something else.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `domain` - The kind of the elements.
/// * `name` - The name of the values.
/// * `from` - The number that is large enough.
fn is_large_enough(mesh: &EditMesh, domain: Domain, name: &str, from: f32) -> Option<Vec<bool>> {
    if let Some(marks) = mesh.values::<bool>(domain, name) {
        return Some(marks.to_vec());
    }
    if let Some(numbers) = mesh.values::<i32>(domain, name) {
        return Some(numbers.iter().map(|it| *it as f32 >= from).collect());
    }
    let numbers = mesh.values::<f32>(domain, name)?;
    Some(numbers.iter().map(|it| *it >= from).collect())
}

/// Selects what stops the mesh from being the surface of something solid.
#[derive(Component, Reflect, Clone, Debug, PartialEq, Eq)]
#[component(id = "mesh.select_non_manifold")]
pub struct SelectNonManifold {
    /// Whether to select vertices, or only edges.
    pub what: Elements,
    /// Edges that have no face.
    pub wires: bool,
    /// Edges that have only one face, around holes.
    pub borders: bool,
    /// Edges that have more than two faces.
    pub shared: bool,
    /// Edges whose two faces do not look at the same side.
    pub turned: bool,
    /// Vertices that have no edge, or where parts of the surface only touch.
    pub vertices: bool,
    /// Adds to what is selected.
    pub adds: bool,
}

impl Default for SelectNonManifold {
    fn default() -> Self {
        Self {
            what: Elements::Vertices,
            wires: true,
            borders: true,
            shared: true,
            turned: true,
            vertices: true,
            adds: true,
        }
    }
}

/// Whether the faces and the edges around a vertex are only a single piece of surface.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `vertex` - The vertex.
fn is_whole(mesh: &EditMesh, topology: &Topology, vertex: u32) -> bool {
    let edges = topology.vertex_edges(vertex);
    let place = |edge: u32| edges.iter().position(|it| *it == edge).unwrap_or(0) as u32;
    let links = topology.vertex_corners(vertex).iter().map(|corner| {
        let sides = [*corner, topology.previous(*corner)];
        sides.map(|side| place(mesh.corner_edge(side)))
    });
    let pieces = groups(edges.len(), links);
    !pieces.is_empty() && pieces.iter().all(|piece| *piece == 0)
}

impl Operation for SelectNonManifold {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let topology = Topology::new(mesh);
        let is_bad_edge = |edge: u32| match topology.edge_corners(edge) {
            [] => self.wires,
            [_] => self.borders,
            [a, b] => self.turned && mesh.corner_vertex(*a) == mesh.corner_vertex(*b),
            _ => self.shared,
        };
        if self.what != Elements::Vertices {
            return Ok(with_found(mesh, Elements::Edges, self.adds, is_bad_edge));
        }
        let mut found = vec![false; mesh.count(Domain::Vertex)];
        for (edge, ends) in (0..).zip(mesh.edges()) {
            if is_bad_edge(edge) {
                ends.iter().for_each(|end| found[*end as usize] = true);
            }
        }
        let is_found = |vertex: u32| {
            let is_bad = || self.vertices && !is_whole(mesh, &topology, vertex);
            found[vertex as usize] || is_bad()
        };
        Ok(with_found(mesh, Elements::Vertices, self.adds, is_found))
    }
}

/// Selects what is alone: vertices without edges, edges without faces, or faces without neighbors.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.select_loose")]
pub struct SelectLoose {
    /// The kind of the elements.
    pub what: Elements,
    /// Adds to what is selected.
    pub adds: bool,
}

impl Operation for SelectLoose {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let topology = Topology::new(mesh);
        let is_alone = |element: u32| match self.what {
            Elements::Vertices => topology.vertex_edges(element).is_empty(),
            Elements::Edges => topology.edge_corners(element).is_empty(),
            Elements::Faces => beside(mesh, &topology, Elements::Faces, element).is_empty(),
        };
        Ok(with_found(mesh, self.what, self.adds, is_alone))
    }
}

/// Selects the faces that are inside of a shape: each of their edges has two other faces or more.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.select_interior")]
pub struct SelectInterior {
    /// Adds to what is selected.
    pub adds: bool,
}

impl Operation for SelectInterior {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let topology = Topology::new(mesh);
        let is_inside = |face: u32| {
            let face = mesh.face(face);
            face.edges()
                .all(|edge| topology.edge_corners(edge).len() > 2)
        };
        Ok(with_found(mesh, Elements::Faces, self.adds, is_inside))
    }
}

/// Selects the faces by how many sides they have.
#[derive(Component, Reflect, Clone, Debug, PartialEq, Eq)]
#[component(id = "mesh.select_by_sides")]
pub struct SelectBySides {
    /// The number of sides.
    pub sides: u32,
    /// How the faces must be from this number.
    pub compare: Compare,
    /// Adds to what is selected.
    pub adds: bool,
}

impl Default for SelectBySides {
    fn default() -> Self {
        Self {
            sides: 4,
            compare: Compare::Equal,
            adds: true,
        }
    }
}

impl Operation for SelectBySides {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let is_found = |face: u32| {
            let sides = mesh.face(face).len() as u32;
            self.compare.accepts(sides, self.sides)
        };
        Ok(with_found(mesh, Elements::Faces, self.adds, is_found))
    }
}

/// Selects the vertices by how many edges they have. The surface is regular where they have four.
#[derive(Component, Reflect, Clone, Debug, PartialEq, Eq)]
#[component(id = "mesh.select_by_edges")]
pub struct SelectByEdges {
    /// The number of edges.
    pub edges: u32,
    /// How the vertices must be from this number.
    pub compare: Compare,
    /// Leaves out the vertices on the border of the mesh, and those that are not on a clean surface.
    pub only_inside: bool,
    /// Adds to what is selected.
    pub adds: bool,
}

impl Default for SelectByEdges {
    fn default() -> Self {
        Self {
            edges: 4,
            compare: Compare::Different,
            only_inside: true,
            adds: false,
        }
    }
}

impl Operation for SelectByEdges {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let topology = Topology::new(mesh);
        let is_found = |vertex: u32| {
            let edges = topology.vertex_edges(vertex);
            let is_closed = || edges.iter().all(|it| topology.edge_corners(*it).len() == 2);
            let is_inside = || is_closed() && is_whole(mesh, &topology, vertex);
            self.compare.accepts(edges.len() as u32, self.edges)
                && (!self.only_inside || is_inside())
        };
        Ok(with_found(mesh, Elements::Vertices, self.adds, is_found))
    }
}

/// Selects the vertices that no group has: nothing moves them when the mesh follows bones.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.select_ungrouped")]
pub struct SelectUngrouped {
    /// Adds to what is selected.
    pub adds: bool,
}

impl Operation for SelectUngrouped {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let weights = mesh.weights();
        if weights.groups().is_empty() {
            return Err(OperationError::new("the mesh has no groups of vertices"));
        }
        let is_alone = |vertex: u32| weights.of(vertex).is_empty();
        Ok(with_found(mesh, Elements::Vertices, self.adds, is_alone))
    }
}
