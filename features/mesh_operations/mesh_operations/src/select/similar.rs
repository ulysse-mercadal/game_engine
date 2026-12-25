//! Selects what is like the selection.

use super::traits::face_angle;
use crate::common::{Compare, Elements, membership, selected, selected_faces, with_found};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology, names};
use engine_api::ecs::Component;
use glam::Vec3;
use modeling_types::{Operation, OperationError};
use std::collections::{HashMap, HashSet};

/// What vertices can have in common.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VertexTrait {
    /// Where the surface looks.
    #[default]
    Direction,
    /// How many faces they have.
    Faces,
    /// How many edges they have.
    Edges,
    /// The groups that they are in.
    Groups,
}

/// What edges can have in common.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EdgeTrait {
    /// Their length, in meters.
    #[default]
    Length,
    /// Where they go.
    Direction,
    /// How many faces they have.
    Faces,
    /// How much the surface turns there.
    Angle,
    /// How much they stay sharp in a subdivision.
    Crease,
    /// How much a bevel takes them.
    Bevel,
    /// Whether the texture is cut there.
    Seam,
    /// Whether they are marked as sharp.
    Sharp,
}

/// What faces can have in common.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FaceTrait {
    /// Their material.
    #[default]
    Material,
    /// Their area, in square meters.
    Area,
    /// How many sides they have.
    Sides,
    /// The length all around them, in meters.
    Perimeter,
    /// Where they look.
    Direction,
    /// The plane that they are in.
    Plane,
    /// Whether they are smooth.
    Smooth,
}

/// Selects the vertices that are like a selected one.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.select_similar_vertices")]
pub struct SelectSimilarVertices {
    /// What to compare.
    pub by: VertexTrait,
    /// How the others must be. A direction, a group or a plane is only equal or different.
    pub compare: Compare,
    /// How large a difference can be.
    pub reach: f32,
    /// How large it can be between two angles or two directions, in radians.
    pub angle: f32,
}

/// Selects the edges that are like a selected one.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.select_similar_edges")]
pub struct SelectSimilarEdges {
    /// What to compare.
    pub by: EdgeTrait,
    /// How the others must be. A direction is only equal or different.
    pub compare: Compare,
    /// How large a difference can be.
    pub reach: f32,
    /// How large it can be between two angles or two directions, in radians.
    pub angle: f32,
}

/// Selects the faces that are like a selected one.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.select_similar_faces")]
pub struct SelectSimilarFaces {
    /// What to compare.
    pub by: FaceTrait,
    /// How the others must be. A direction, a material or a plane is only equal or different.
    pub compare: Compare,
    /// How large a difference can be.
    pub reach: f32,
    /// How large it can be between two angles or two directions, in radians.
    pub angle: f32,
}

macro_rules! usual_settings {
    ($($operation:ident),*) => {
        $(impl Default for $operation {
            fn default() -> Self {
                Self {
                    by: Default::default(),
                    compare: Compare::Equal,
                    reach: 0.01,
                    angle: 1.0_f32.to_radians(),
                }
            }
        })*
    };
}

usual_settings!(
    SelectSimilarVertices,
    SelectSimilarEdges,
    SelectSimilarFaces
);

/// What an element is, as numbers to compare.
type Traits = [f32; 4];

/// How two elements are compared.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// The first trait is the only one, and can be more or less.
    Number,
    /// They are only equal or different.
    Whole,
    /// The same, but it does not matter if every trait is the opposite.
    BothWays,
}

/// A trait that is only a number.
///
/// # Arguments
///
/// * `number` - The number.
fn number(number: f32) -> Traits {
    [number, 0.0, 0.0, 0.0]
}

/// The traits of some elements, sorted to find quickly the ones that are close to others.
struct Known {
    reach: f32,
    boxes: HashMap<[i64; 4], Vec<Traits>>,
}

impl Known {
    /// Sorts some traits.
    ///
    /// # Arguments
    ///
    /// * `traits` - The traits.
    /// * `reach` - How far two of them can be from each other.
    fn new(traits: impl Iterator<Item = Traits>, reach: f32) -> Self {
        let mut known = Self {
            reach: reach.max(1e-6),
            boxes: HashMap::new(),
        };
        let mut seen = HashSet::new();
        for traits in traits {
            let alike = traits.map(|it| (it / known.reach * 100.0).floor() as i64);
            if seen.insert(alike) {
                let place = known.place(&traits);
                known.boxes.entry(place).or_default().push(traits);
            }
        }
        known
    }

    /// The box that has some traits.
    ///
    /// # Arguments
    ///
    /// * `traits` - The traits.
    fn place(&self, traits: &Traits) -> [i64; 4] {
        traits.map(|it| (it / self.reach).floor() as i64)
    }

    /// Whether one of them is close to others.
    ///
    /// # Arguments
    ///
    /// * `traits` - The others.
    fn has(&self, traits: &Traits) -> bool {
        let low = self.place(&traits.map(|it| it - self.reach));
        let high = self.place(&traits.map(|it| it + self.reach));
        let counts: [i64; 4] = std::array::from_fn(|axis| high[axis] - low[axis] + 1);
        (0..counts.iter().product()).any(|index| {
            let mut left = index;
            let place = std::array::from_fn(|axis| {
                let step = left % counts[axis];
                left /= counts[axis];
                low[axis] + step
            });
            let near = self.boxes.get(&place).into_iter().flatten();
            near.into_iter()
                .any(|it| distance(it, traits) <= self.reach)
        })
    }
}

/// How far two elements are from being alike.
///
/// # Arguments
///
/// * `one` - The traits of an element.
/// * `other` - Those of the other one.
fn distance(one: &Traits, other: &Traits) -> f32 {
    let squares = one.iter().zip(other).map(|(a, b)| (a - b) * (a - b));
    squares.sum::<f32>().sqrt()
}

/// Refuses to look for more or less of what has no order.
///
/// # Arguments
///
/// * `compare` - How the elements must be.
///
/// # Errors
///
/// Fails for more and less.
fn check_order(compare: Compare) -> Result<(), OperationError> {
    match compare {
        Compare::Equal | Compare::Different => Ok(()),
        Compare::More | Compare::Less => {
            let message = "this can only be equal or different";
            Err(OperationError::new(message))
        }
    }
}

/// Selects what is like one of the selected elements.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `what` - The kind of the elements.
/// * `compare` - How the others must be.
/// * `reach` - How large a difference can be.
/// * `kind` - How two elements are compared.
/// * `traits` - The traits of an element.
fn similar(
    mesh: &EditMesh,
    what: Elements,
    compare: Compare,
    reach: f32,
    kind: Kind,
    traits: impl Fn(u32) -> Traits,
) -> Result<EditMesh, OperationError> {
    let old = selected(mesh)?;
    let mut chosen = old.elements(what.domain()).peekable();
    if chosen.peek().is_none() {
        return Err(OperationError::new("no such element is selected"));
    }
    if kind != Kind::Number {
        check_order(compare)?;
    }
    let is_found: Box<dyn Fn(u32) -> bool> = match compare {
        Compare::Equal | Compare::Different => {
            let known = chosen.flat_map(|it| {
                let one = traits(it);
                let other = one.map(|number| -number);
                [Some(one), (kind == Kind::BothWays).then_some(other)]
            });
            let known = Known::new(known.flatten(), reach);
            Box::new(move |it| known.has(&traits(it)) == (compare == Compare::Equal))
        }
        Compare::More | Compare::Less => {
            let numbers = chosen.map(|it| traits(it)[0]);
            let limit = match compare {
                Compare::More => numbers.fold(f32::INFINITY, f32::min) + reach,
                _ => numbers.fold(f32::NEG_INFINITY, f32::max) - reach,
            };
            Box::new(move |it| compare.accepts(traits(it)[0], limit))
        }
    };
    Ok(with_found(mesh, what, true, is_found))
}

/// The largest distance between two directions that are not farther from each other than an angle.
///
/// # Arguments
///
/// * `angle` - The angle, in radians.
fn angle_reach(angle: f32) -> f32 {
    2.0 * (angle.clamp(0.0, std::f32::consts::PI) / 2.0).sin()
}

impl Operation for SelectSimilarVertices {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let topology = Topology::new(mesh);
        if self.by == VertexTrait::Groups {
            check_order(self.compare)?;
            return same_groups(mesh, self.compare == Compare::Equal);
        }
        let direction = |vertex: u32| {
            let faces = topology.vertex_faces(vertex);
            let sum: Vec3 = faces.map(|face| mesh.face_normal(face)).sum();
            sum.normalize_or_zero().extend(0.0).to_array()
        };
        let traits = |vertex: u32| match self.by {
            VertexTrait::Faces => number(topology.vertex_corners(vertex).len() as f32),
            VertexTrait::Edges => number(topology.vertex_edges(vertex).len() as f32),
            VertexTrait::Direction | VertexTrait::Groups => direction(vertex),
        };
        let (kind, reach) = match self.by {
            VertexTrait::Direction => (Kind::Whole, angle_reach(self.angle)),
            _ => (Kind::Number, self.reach),
        };
        similar(mesh, Elements::Vertices, self.compare, reach, kind, traits)
    }
}

/// Selects the vertices that share a group with a selected one.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `is_shared` - Whether to look for those, or for the other ones.
fn same_groups(mesh: &EditMesh, is_shared: bool) -> Result<EditMesh, OperationError> {
    let old = selected(mesh)?;
    let weights = mesh.weights();
    let groups = |vertex: u32| {
        let weights = weights.of(vertex).iter();
        weights.filter(|it| it.value > 0.0).map(|it| it.group)
    };
    let chosen = old.elements(Domain::Vertex).flat_map(groups);
    let chosen = membership(weights.groups().len(), chosen);
    if !chosen.contains(&true) {
        return Err(OperationError::new("no selected vertex is in a group"));
    }
    let is_found = |vertex: u32| groups(vertex).any(|it| chosen[it as usize]) == is_shared;
    Ok(with_found(mesh, Elements::Vertices, true, is_found))
}

impl Operation for SelectSimilarEdges {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let topology = Topology::new(mesh);
        let along = |edge: u32| {
            let [a, b] = mesh.edges()[edge as usize].map(|end| mesh.position(end));
            b - a
        };
        let direction = |edge: u32| {
            let along = along(edge).normalize_or_zero();
            along.extend(0.0).to_array()
        };
        let mark = |name: &str, edge: u32| {
            let is_on: bool = mesh.value(Domain::Edge, name, edge);
            number(f32::from(u8::from(is_on)))
        };
        let traits = |edge: u32| match self.by {
            EdgeTrait::Length => number(along(edge).length()),
            EdgeTrait::Direction => direction(edge),
            EdgeTrait::Faces => number(topology.edge_corners(edge).len() as f32),
            EdgeTrait::Angle => number(match topology.edge_corners(edge) {
                [a, b] => face_angle(mesh, &topology, *a, *b),
                _ => 0.0,
            }),
            EdgeTrait::Crease => number(mesh.value(Domain::Edge, names::CREASE, edge)),
            EdgeTrait::Bevel => number(mesh.value(Domain::Edge, names::BEVEL_WEIGHT, edge)),
            EdgeTrait::Seam => mark(names::SEAM, edge),
            EdgeTrait::Sharp => mark(names::SHARP, edge),
        };
        let (kind, reach) = match self.by {
            EdgeTrait::Direction => (Kind::BothWays, angle_reach(self.angle)),
            EdgeTrait::Angle => (Kind::Number, self.angle),
            _ => (Kind::Number, self.reach),
        };
        similar(mesh, Elements::Edges, self.compare, reach, kind, traits)
    }
}

impl Operation for SelectSimilarFaces {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        selected_faces(mesh)?;
        let points = |face: u32| {
            let face = mesh.face(face);
            face.vertices()
                .map(|it| mesh.position(it))
                .collect::<Vec<_>>()
        };
        let sides = |points: &[Vec3]| {
            let next = points.iter().cycle().skip(1);
            let sides = points.iter().zip(next);
            sides.map(|(a, b)| [*a, *b]).collect::<Vec<_>>()
        };
        let area = |points: &[Vec3]| {
            let first = points[0];
            let sides = sides(points).into_iter();
            let sum: Vec3 = sides.map(|[a, b]| (a - first).cross(b - first)).sum();
            sum.length() / 2.0
        };
        let perimeter = |points: &[Vec3]| {
            let sides = sides(points).into_iter();
            sides.map(|[a, b]| a.distance(b)).sum()
        };
        let traits = |face: u32| match self.by {
            FaceTrait::Material => number(mesh.face_material(face) as f32),
            FaceTrait::Area => number(area(&points(face))),
            FaceTrait::Sides => number(mesh.face(face).len() as f32),
            FaceTrait::Perimeter => number(perimeter(&points(face))),
            FaceTrait::Direction => mesh.face_normal(face).extend(0.0).to_array(),
            FaceTrait::Plane => {
                let normal = mesh.face_normal(face);
                normal.extend(normal.dot(mesh.face_center(face))).to_array()
            }
            FaceTrait::Smooth => {
                let is_smooth: bool = mesh.value(Domain::Face, names::SMOOTH, face);
                number(f32::from(u8::from(is_smooth)))
            }
        };
        let (kind, reach) = match self.by {
            FaceTrait::Direction => (Kind::Whole, angle_reach(self.angle)),
            FaceTrait::Plane => (Kind::Whole, self.reach),
            FaceTrait::Material => (Kind::Whole, self.reach.min(0.5)),
            _ => (Kind::Number, self.reach),
        };
        similar(mesh, Elements::Faces, self.compare, reach, kind, traits)
    }
}
