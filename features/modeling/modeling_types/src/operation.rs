use edit_mesh_types::EditMesh;
use engine_api::LogicRegistrar;
use engine_api::ecs::{Component, ComponentDescriptor, Value, component_from, value_of};
use glam::{Mat3, Vec3};
use std::marker::PhantomData;

engine_api::extension_point! {
    /// What the user can do to a mesh that is edited. Add one with [`provide_operation`].
    pub Operations("modeling.operations"): dyn OperationKind
}

/// A change to a mesh. It works on what is selected, which the mesh knows, and says what is
/// selected after it.
///
/// Its fields are the settings, which the user can change once it is done. They are described
/// like those of a component, but it is never put on an entity.
pub trait Operation: Component + Clone + Default {
    /// Other settings while the user moves the mouse. An operation that does not need the mouse
    /// leaves them as they are.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh before the operation.
    /// * `gesture` - What the user did.
    fn follow(&self, mesh: &EditMesh, gesture: &Gesture) -> Self {
        _ = (mesh, gesture);
        self.clone()
    }

    /// What the operation makes of a mesh.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    ///
    /// # Errors
    ///
    /// Fails if there is nothing to work on, or if the result is not possible.
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError>;
}

/// Why nothing changed, for the user.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct OperationError(String);

impl OperationError {
    /// An error for the user.
    ///
    /// # Arguments
    ///
    /// * `message` - What went wrong, in English and without a capital. The editor translates it.
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }

    /// For a result with more than [`LARGEST`](edit_mesh_types::LARGEST) elements.
    pub fn too_large() -> Self {
        Self::new("the result would be too large")
    }
}

/// What the user did with the mouse since the start of an operation. Places and distances are
/// those of the mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gesture {
    /// The point that things turn and grow around: the one that the user chose, or the middle of the selection.
    pub center: Vec3,
    /// Where the mouse started, as far from the user as the center.
    pub start: Vec3,
    /// How far the mouse went, in the plane that faces the user.
    pub moved: Vec3,
    /// How far the mouse went away from the center. Below zero if it came closer.
    pub away: f32,
    /// The distance of the mouse to the center now, for a distance of 1 at the start.
    pub scale: f32,
    /// How much the mouse turned around the center, in radians.
    pub angle: f32,
    /// Towards the user.
    pub view: Vec3,
    pub limit: Option<Limit>,
    /// The number that the user wrote.
    pub typed: Option<f32>,
    /// How many times the wheel turned.
    pub scrolled: i32,
    /// How the object turns and stretches the mesh. What the user sees moves, turns and grows as
    /// it would without it.
    pub object: Mat3,
    /// The movement ends on something that the user points at, instead of following the mouse in the plane that
    /// faces them.
    pub is_exact: bool,
}

/// What the user holds a movement to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Limit {
    /// A direction of length 1.
    Axis(Vec3),
    /// The plane with this normal, of length 1.
    Plane(Vec3),
}

impl Default for Gesture {
    fn default() -> Self {
        Self {
            center: Vec3::ZERO,
            start: Vec3::ZERO,
            moved: Vec3::ZERO,
            away: 0.0,
            scale: 1.0,
            angle: 0.0,
            view: Vec3::Z,
            limit: None,
            typed: None,
            scrolled: 0,
            object: Mat3::IDENTITY,
            is_exact: false,
        }
    }
}

impl Gesture {
    /// How far to go in space. A written number is a distance along the axis. It is
    /// ignored when the movement is held to a plane.
    ///
    /// # Arguments
    ///
    /// * `usual` - The axis if the user did not choose any limit. X is used for a written number if there is none.
    pub fn offset(&self, usual: Option<Vec3>) -> Vec3 {
        let limit = self.limit.or(usual.map(Limit::Axis));
        match (limit, self.typed) {
            (Some(Limit::Axis(axis)), Some(typed)) => axis * typed,
            (None, Some(typed)) => Vec3::X * typed,
            (Some(Limit::Axis(axis)), None) => axis * self.along(axis),
            (Some(Limit::Plane(normal)), _) => {
                let away = self.away_from(normal);
                self.moved - away * (self.moved.dot(normal) / away.dot(normal))
            }
            (None, None) => self.moved,
        }
    }

    /// How far the mouse went along a way, as a part of it: 1 is its end. Nothing if it has no length.
    ///
    /// # Arguments
    ///
    /// * `way` - The way, from its start to its end.
    pub fn share_of(&self, way: Vec3) -> f32 {
        let length = way.length();
        match way.try_normalize() {
            Some(axis) => self.along(axis) / length,
            None => 0.0,
        }
    }

    /// How far a point is from the place where the mouse started, as the user sees them.
    ///
    /// # Arguments
    ///
    /// * `point` - The point.
    pub fn from_start(&self, point: Vec3) -> f32 {
        let lengths = self.lengths();
        let away = point - self.start;
        let view = self.view.normalize_or(Vec3::Z);
        let seen = away - view * (away.dot(lengths * view) / view.dot(lengths * view));
        seen.dot(lengths * seen).max(0.0).sqrt()
    }

    /// How far the mouse went along a direction. One that comes towards the user is as
    /// easy to follow as the others.
    ///
    /// # Arguments
    ///
    /// * `axis` - The direction, of length 1.
    fn along(&self, axis: Vec3) -> f32 {
        let lengths = self.lengths();
        let view = self.view.normalize_or(Vec3::Z);
        let seen = axis - view * (axis.dot(lengths * view) / view.dot(lengths * view));
        let length = axis.dot(lengths * axis);
        if self.is_exact {
            return self.moved.dot(lengths * axis) / length;
        }
        let shown = seen.dot(lengths * seen);
        match shown > length * 1e-3 {
            true => self.moved.dot(lengths * seen) / shown,
            false => self.away * lengths.determinant().powf(1.0 / 6.0) / length.sqrt(),
        }
    }

    /// Gives the lengths and the angles that the user sees: for two directions of the mesh, `a`
    /// times this times `b` is their product in the world. An object that is flat counts as if it
    /// was not stretched.
    fn lengths(&self) -> Mat3 {
        let lengths = self.object.transpose() * self.object;
        let is_known = lengths.inverse().is_finite() && lengths.determinant() > 0.0;
        if is_known { lengths } else { Mat3::IDENTITY }
    }

    /// The direction that the user sees at a right angle from a plane, of length 1.
    ///
    /// # Arguments
    ///
    /// * `normal` - The normal of the plane, in the mesh.
    fn away_from(&self, normal: Vec3) -> Vec3 {
        let away = self.lengths().inverse() * normal;
        away.normalize_or(normal)
    }

    /// How the object turns and stretches the mesh. `None` if it is the same in every direction,
    /// since the mesh then turns as it is seen.
    pub fn stretch(&self) -> Option<Mat3> {
        let lengths = self.lengths();
        let size = lengths.determinant().cbrt();
        let is_even = (lengths * size.recip()).abs_diff_eq(Mat3::IDENTITY, 1e-3);
        (!is_even).then_some(self.object)
    }

    /// For settings that are a size, such as the width of a bevel: moving away makes it larger.
    pub fn size(&self) -> f32 {
        self.typed.unwrap_or(self.away).max(0.0)
    }

    /// The axis to turn around, of length 1 if the view is, and the angle in radians. A
    /// number that the user wrote is in degrees, and is followed as it is.
    ///
    /// The mouse turns the way it is seen, even around an axis that goes away.
    pub fn turn(&self) -> (Vec3, f32) {
        let axis = match self.limit {
            Some(Limit::Axis(axis)) => axis,
            Some(Limit::Plane(normal)) => self.away_from(normal),
            None => self.view,
        };
        let towards_user = axis.dot(self.lengths() * self.view);
        let side = if towards_user < 0.0 { -1.0 } else { 1.0 };
        let typed = self.typed.map(f32::to_radians);
        (axis, typed.unwrap_or(self.angle * side))
    }

    /// How much to grow along each axis.
    pub fn factors(&self) -> Mat3 {
        let factor = self.typed.unwrap_or(self.scale);
        let along = |axis: Vec3| {
            let normal = self.lengths() * axis;
            let normal = normal / normal.dot(axis);
            Mat3::from_cols(axis * normal.x, axis * normal.y, axis * normal.z)
        };
        match self.limit {
            None => Mat3::from_diagonal(Vec3::splat(factor)),
            Some(Limit::Axis(axis)) => Mat3::IDENTITY + along(axis) * (factor - 1.0),
            Some(Limit::Plane(normal)) => {
                Mat3::from_diagonal(Vec3::splat(factor))
                    + along(self.away_from(normal)) * (1.0 - factor)
            }
        }
    }
}

/// Any [`Operation`], without knowing its type. Its settings are the values of its fields.
pub trait OperationKind: Send + Sync {
    /// With its id and the types of its settings.
    fn descriptor(&self) -> ComponentDescriptor;

    /// See [`Operation::follow`]. Returns the new settings.
    ///
    /// # Arguments
    ///
    /// * `settings` - The settings.
    /// * `mesh` - The mesh before the operation.
    /// * `gesture` - What the user did.
    ///
    /// # Errors
    ///
    /// Fails if they are not settings of this operation.
    fn follow(&self, settings: &Value, mesh: &EditMesh, gesture: &Gesture)
    -> Result<Value, String>;

    /// See [`Operation::apply`].
    ///
    /// # Arguments
    ///
    /// * `settings` - The settings.
    /// * `mesh` - The mesh.
    ///
    /// # Errors
    ///
    /// Fails if they are not settings of this operation, or if the operation fails.
    fn apply(&self, settings: &Value, mesh: &EditMesh) -> Result<EditMesh, OperationError>;
}

struct Kind<T>(PhantomData<fn() -> T>);

impl<T: Operation> OperationKind for Kind<T> {
    fn descriptor(&self) -> ComponentDescriptor {
        ComponentDescriptor::of::<T>()
    }

    fn follow(
        &self,
        settings: &Value,
        mesh: &EditMesh,
        gesture: &Gesture,
    ) -> Result<Value, String> {
        let settings: T = component_from(settings.clone())?;
        value_of(&settings.follow(mesh, gesture))
    }

    fn apply(&self, settings: &Value, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let settings = component_from::<T>(settings.clone());
        let settings = settings.map_err(OperationError::new)?;
        settings.apply(mesh)
    }
}

/// Declares everything that a plugin needs to bring an operation.
///
/// # Arguments
///
/// * `registrar` - The registrar of the plugin.
pub fn provide_operation<T: Operation>(registrar: &mut LogicRegistrar) {
    registrar.provide::<Operations>(Box::new(Kind::<T>(PhantomData)));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An axis that almost looks at the user hides how far the mouse goes, but not where the movement ends.
    #[test]
    fn a_movement_that_ends_on_something_goes_straight_to_it() {
        let gesture = Gesture {
            moved: Vec3::new(1.0, 2.0, 3.0),
            is_exact: true,
            ..Gesture::default()
        };
        let held = |limit| {
            let limit = Some(limit);
            Gesture { limit, ..gesture }.offset(None)
        };
        assert_eq!(gesture.offset(None), gesture.moved);
        assert_eq!(held(Limit::Axis(Vec3::Z)), Vec3::Z * 3.0);
        assert_eq!(held(Limit::Axis(Vec3::X)), Vec3::X);
        assert_eq!(held(Limit::Plane(Vec3::Y)), Vec3::new(1.0, 0.0, 3.0));
    }
}
