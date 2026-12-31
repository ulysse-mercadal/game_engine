//! The order of the elements, that some modifiers and programs follow.

use crate::common::{Elements, middle, selected};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix};
use engine_api::ecs::Component;
use glam::{Mat3, Vec3};
use mesh_tools_types::{Selection, random};
use modeling_types::{Operation, OperationError};

/// What tells which element comes first.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Order {
    /// The closest to the user in the view.
    #[default]
    Depth,
    /// The one on the left of the view.
    Sideways,
    /// The closest to a point.
    Distance,
    /// The one with the first material. Vertices and edges have none.
    Material,
    /// The selected ones, before the others.
    Selected,
    /// Any one, always the same for the same seed.
    Random,
    /// The last one.
    Reversed,
}

/// Gives other numbers to the selected elements. The mesh looks the same.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.sort")]
pub struct Sort {
    /// The kind of the elements.
    pub what: Elements,
    /// What tells which one comes first.
    pub by: Order,
    /// The axes of the view, in the mesh: to the right, up and towards the user.
    pub view: Mat3,
    /// What the distance is from, in the mesh.
    pub point: Vec3,
    /// Another one gives another random order.
    pub seed: u32,
}

impl Default for Sort {
    fn default() -> Self {
        Self {
            what: Elements::default(),
            by: Order::default(),
            view: Mat3::IDENTITY,
            point: Vec3::ZERO,
            seed: 0,
        }
    }
}

impl Operation for Sort {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        if self.by == Order::Material && self.what != Elements::Faces {
            return Err(OperationError::new("only faces have a material"));
        }
        let is_seen = matches!(self.by, Order::Depth | Order::Sideways);
        if is_seen && !self.directions().is_finite() {
            return Err(OperationError::new("the axes of the view are flat"));
        }
        let selection = selected(mesh)?;
        Ok(reordered(mesh, self.what, &self.order(mesh, &selection)))
    }
}

impl Sort {
    /// The directions that measure how far a point of the mesh is along each axis of the view, even in
    /// an object that is stretched. They are not finite if the axes are flat.
    fn directions(&self) -> Mat3 {
        self.view.inverse().transpose()
    }

    /// The number that each element had before, in the new order.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `selection` - What is selected.
    fn order(&self, mesh: &EditMesh, selection: &Selection) -> Vec<u32> {
        let domain = self.what.domain();
        let mut order: Vec<_> = (0..mesh.count(domain) as u32).collect();
        let list = selection.list(domain);
        if self.by == Order::Selected {
            order.sort_by_key(|element| !list[*element as usize]);
            return order;
        }
        let places: Vec<_> = selection.elements(domain).collect();
        let mut sorted = places.clone();
        let place = |element: u32| middle(mesh, self.what, element);
        let by_number = |sorted: &mut Vec<u32>, number: &dyn Fn(u32) -> f32| {
            let mut keys: Vec<_> = sorted.iter().map(|it| (number(*it), *it)).collect();
            keys.sort_by(|a, b| a.0.total_cmp(&b.0));
            *sorted = keys.into_iter().map(|(_, element)| element).collect();
        };
        let directions = self.directions();
        match self.by {
            Order::Depth => by_number(&mut sorted, &|it| -place(it).dot(directions.z_axis)),
            Order::Sideways => by_number(&mut sorted, &|it| place(it).dot(directions.x_axis)),
            Order::Distance => by_number(&mut sorted, &|it| place(it).distance(self.point)),
            Order::Material => sorted.sort_by_key(|face| mesh.face_material(*face)),
            Order::Random => sorted.sort_by_cached_key(|it| random(*it, self.seed)),
            Order::Reversed => sorted.reverse(),
            Order::Selected => {}
        }
        for (place, element) in places.into_iter().zip(sorted) {
            order[place as usize] = element;
        }
        order
    }
}

/// The mesh with one kind of elements in another order.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `what` - The kind of the elements.
/// * `order` - The number that each one had before, in the new order.
fn reordered(mesh: &EditMesh, what: Elements, order: &[u32]) -> EditMesh {
    let elements = |of: Elements| match of == what {
        true => order.to_vec(),
        false => (0..mesh.count(of.domain()) as u32).collect(),
    };
    let mut builder = MeshBuilder::new(mesh);
    let mut vertices = vec![0; mesh.count(Domain::Vertex)];
    for vertex in elements(Elements::Vertices) {
        vertices[vertex as usize] = builder.copy_vertex(vertex);
    }
    let place = |vertex: u32| vertices[vertex as usize];
    for edge in elements(Elements::Edges) {
        builder.edge(mesh.edges()[edge as usize].map(place), Mix::copy(edge));
    }
    for face in elements(Elements::Faces) {
        builder.copy_face(face, place);
    }
    builder.finish()
}
