use engine_api::ecs::Resource;
use glam::{Affine3A, Vec3};
use modeling_types::Limit;

/// Asks the workspace to start an operation that follows the mouse, as its key does. A
/// [`MeshTool`](crate::MeshTool) puts it in the session when the user presses one of its handles, and
/// is [done](crate::ToolStep::Done). The operation ends when they release the mouse.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
#[resource(id = "modeling.start_motion")]
pub struct StartMotion {
    /// The id of the operation, such as `mesh.move`. Objects can only be moved, turned and resized.
    pub operation: &'static str,
    /// What turns and grows around this point of the world. `None` for the [pivot](crate::Pivot).
    pub center: Option<Vec3>,
    /// `None` to go anywhere.
    pub limit: Option<HeldAxis>,
    /// How far the mouse goes away from the center is along the line where it started. It can then go past the
    /// center, for a size that also goes below zero.
    pub is_straight: bool,
}

/// The axis that a movement is held to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeldAxis {
    /// The number of the axis: X, Y or Z.
    pub axis: usize,
    /// Everything except this axis.
    pub is_plane: bool,
    /// Of the object, instead of the world.
    pub is_local: bool,
}

impl HeldAxis {
    /// The direction of an axis, in the world.
    ///
    /// # Arguments
    ///
    /// * `axis` - The axis: X, Y or Z.
    /// * `object` - Where the object is, which gives the local axes.
    pub fn direction(self, axis: usize, object: &Affine3A) -> Vec3 {
        let global = Vec3::AXES[axis];
        match self.is_local {
            true => object.transform_vector3(global).normalize_or(global),
            false => global,
        }
    }

    /// What the movement is held to, in the world.
    ///
    /// # Arguments
    ///
    /// * `object` - Where the object is, which gives the local axes.
    pub fn of(self, object: &Affine3A) -> Limit {
        if !self.is_plane {
            return Limit::Axis(self.direction(self.axis, object));
        }
        let [a, b] = [(self.axis + 1) % 3, (self.axis + 2) % 3];
        let normal = self.direction(a, object).cross(self.direction(b, object));
        Limit::Plane(normal.normalize_or(Vec3::AXES[self.axis]))
    }
}
