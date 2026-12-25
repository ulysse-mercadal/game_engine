//! Puts the selection on something else.

use crate::common::{selected, with_selection};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh};
use engine_api::ecs::Component;
use glam::{Mat3, Vec3};
use mesh_tools_types::{Selection, active};
use modeling_types::{ObjectSpace, Operation, OperationError};

/// Puts the selected vertices at a point.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "mesh.snap_to")]
pub struct SnapTo {
    /// What gives the point.
    pub to: SnapPoint,
    /// The point, in the mesh, when it is given.
    pub point: Vec3,
    /// Moves everything by the same distance, for the middle of the selection to be at the point.
    /// Otherwise every vertex goes there.
    pub keeps_shape: bool,
}

/// Where [`SnapTo`] puts vertices.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SnapPoint {
    /// At the point of the settings.
    #[default]
    Point,
    /// In the middle of the active element, which is the last one that was picked.
    Active,
}

impl Operation for SnapTo {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let point = match self.to {
            SnapPoint::Point => self.point,
            SnapPoint::Active => {
                let place = active_place(mesh);
                place.ok_or_else(|| OperationError::new("click an element first"))?
            }
        };
        let offset = point - selection.center(mesh);
        Ok(placed(mesh, &selection, |place| match self.keeps_shape {
            true => place + offset,
            false => point,
        }))
    }
}

/// The middle of the last element that the user picked: a face, or else an edge or a vertex.
/// `None` if they picked none.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn active_place(mesh: &EditMesh) -> Option<Vec3> {
    let edge = |edge: u32| {
        let [a, b] = mesh.edges()[edge as usize].map(|end| mesh.position(end));
        a.midpoint(b)
    };
    let face = active(mesh, Domain::Face).map(|face| mesh.face_center(face));
    let edge = || active(mesh, Domain::Edge).map(edge);
    let vertex = || active(mesh, Domain::Vertex).map(|vertex| mesh.position(vertex));
    face.or_else(edge).or_else(vertex)
}

/// Puts each selected vertex on the closest point of a grid of the world.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.snap_to_grid")]
pub struct SnapToGrid {
    /// Between two lines of the grid, in meters.
    pub step: f32,
    /// Where the object puts the mesh, for the grid to be the one of the world.
    pub object: ObjectSpace,
}

impl Default for SnapToGrid {
    fn default() -> Self {
        Self {
            step: 1.0,
            object: ObjectSpace::default(),
        }
    }
}

impl Operation for SnapToGrid {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let place = self.object.affine();
        let to_mesh = place.inverse();
        if self.step <= 0.0 || !to_mesh.is_finite() {
            return Err(OperationError::new("the grid has no size"));
        }
        Ok(placed(mesh, &selection, |vertex| {
            let on_grid = place.transform_point3(vertex) / self.step;
            to_mesh.transform_point3(on_grid.round() * self.step)
        }))
    }
}

/// Bends the selection around a point, as on a wheel that is seen from its side. What is on the left
/// goes to one end of the turn, and what is on the right to the other.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.warp")]
pub struct Warp {
    /// How far the selection goes around, in radians.
    pub angle: f32,
    /// Turns everything, in radians.
    pub start: f32,
    /// The point to turn around, in the mesh.
    pub center: Vec3,
    /// The axes to look along: to the right, up and towards the user. The height becomes the
    /// distance to the center.
    pub view: Mat3,
}

impl Default for Warp {
    fn default() -> Self {
        Self {
            angle: std::f32::consts::TAU,
            start: 0.0,
            center: Vec3::ZERO,
            view: Mat3::IDENTITY,
        }
    }
}

impl Operation for Warp {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let to_view = self.view.inverse();
        let seen = |place: Vec3| to_view * (place - self.center);
        let sides = selection.elements(Domain::Vertex);
        let sides = sides.map(|vertex| seen(mesh.position(vertex)).x);
        let sides = sides.map(|side| (side, side));
        let ends = sides.reduce(|(low, high), (side, _)| (low.min(side), high.max(side)));
        let (low, high) = ends.unwrap_or_default();
        let width = high - low;
        if !to_view.is_finite() || width <= 0.0 {
            return Err(OperationError::new("the selection has no width to bend"));
        }
        Ok(placed(mesh, &selection, |place| {
            let seen = seen(place);
            let angle = self.start + ((seen.x - low) / width - 0.5) * self.angle;
            let (right, up) = angle.sin_cos();
            self.center + self.view * Vec3::new(right * seen.y, up * seen.y, seen.z)
        }))
    }
}

/// Gives the selected vertices another place.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `selection` - What is selected.
/// * `place` - Gives the new place of a vertex from the old one.
fn placed(mesh: &EditMesh, selection: &Selection, place: impl Fn(Vec3) -> Vec3) -> EditMesh {
    let mut new = mesh.clone();
    for (position, _) in (new.positions_mut().iter_mut().zip(&selection.vertices))
        .filter(|(_, is_selected)| **is_selected)
    {
        *position = place(*position);
    }
    with_selection(new, selection)
}
