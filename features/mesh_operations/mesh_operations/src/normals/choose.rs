use super::{Chosen, between};
use crate::transform::turn;
use bevy_reflect::Reflect;
use edit_mesh_types::EditMesh;
use engine_api::ecs::Component;
use glam::{Mat3, Vec3};
use modeling_types::{Gesture, ObjectSpace, Operation, OperationError};

/// Turns the direction that light sees on what is selected.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.rotate_normals")]
pub struct RotateNormals {
    /// In radians.
    pub angle: f32,
    /// What to turn around.
    pub axis: Vec3,
    /// How the object stretches the mesh, to turn as much in the world. Each line is where an axis of
    /// the mesh goes.
    pub stretch: Option<Mat3>,
}

impl Default for RotateNormals {
    fn default() -> Self {
        Self {
            angle: 0.0,
            axis: Vec3::Y,
            stretch: None,
        }
    }
}

impl Operation for RotateNormals {
    fn follow(&self, _: &EditMesh, gesture: &Gesture) -> Self {
        let (axis, angle) = gesture.turn();
        Self {
            angle,
            axis,
            stretch: gesture.stretch(),
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let chosen = Chosen::of(mesh)?;
        let turn = turn(self.axis.normalize_or(Vec3::Y), self.angle, self.stretch);
        let turn = turn.inverse().transpose();
        if !turn.is_finite() {
            return Err(OperationError::new("the angle is not a number"));
        }
        let normals = mesh.corner_normals(&chosen.topology);
        Ok(chosen.with(mesh, |corner| turn * normals[corner as usize]))
    }
}

/// Where light sees the surface look, from a point.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointWay {
    #[default]
    Toward,
    Away,
}

/// Makes light see what is selected look at a point, or away from it, as the leaves of a tree that
/// are lit like a ball.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.point_normals")]
pub struct PointNormals {
    /// The point, in the mesh.
    pub point: Vec3,
    /// Whether the surface looks at the point, or away from it.
    pub way: PointWay,
    /// Gives the same direction everywhere: from the middle of the selection to the point.
    pub are_parallel: bool,
    /// How far to go from the direction before, from 0 to 1.
    pub strength: f32,
    /// Where the object is, to look at the point as it is seen in the world.
    pub object: ObjectSpace,
}

impl Default for PointNormals {
    fn default() -> Self {
        Self {
            point: Vec3::ZERO,
            way: PointWay::Toward,
            are_parallel: false,
            strength: 1.0,
            object: ObjectSpace::default(),
        }
    }
}

impl Operation for PointNormals {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        if !self.point.is_finite() || !self.strength.is_finite() {
            return Err(OperationError::new("a number is missing"));
        }
        let chosen = Chosen::of(mesh)?;
        let normals = mesh.corner_normals(&chosen.topology);
        let to_seen = self.object.axes.transpose() * self.object.axes;
        let center = chosen.selection.center(mesh);
        Ok(chosen.with(mesh, |corner| {
            let from = match self.are_parallel {
                true => center,
                false => mesh.position(mesh.corner_vertex(corner)),
            };
            let to = match self.way {
                PointWay::Toward => self.point - from,
                PointWay::Away => from - self.point,
            };
            between(normals[corner as usize], to_seen * to, self.strength)
        }))
    }
}

/// Makes light see all that is selected look the same way.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.set_normals")]
pub struct SetNormals {
    /// The way, in the mesh. Its length does not matter.
    pub direction: Vec3,
}

impl Default for SetNormals {
    fn default() -> Self {
        Self { direction: Vec3::Y }
    }
}

impl Operation for SetNormals {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let direction = self.direction.try_normalize();
        let direction = direction.ok_or_else(|| OperationError::new("there is no direction"))?;
        Ok(Chosen::of(mesh)?.with(mesh, |_| direction))
    }
}

/// Makes light follow the shape again where the user had chosen something else.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.reset_normals")]
pub struct ResetNormals;

impl Operation for ResetNormals {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        Ok(Chosen::of(mesh)?.with(mesh, |_| Vec3::ZERO))
    }
}
