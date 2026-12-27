use edit_mesh_types::{EditMesh, EditableMesh};
use editor_api::ui_kit::tr;
use editor_api::{ActionError, WorldView};
use engine_api::Extensions;
use engine_api::ecs::Entity;
use glam::{Affine3A, Vec3};
use mesh_tools_types::Ray;
use modeling_types::{MeshInSculpt, ModifiedMeshes, Recipe, ReplaceSculpture, Sculpture};
use scene_types::{DrawnMeshes, GlobalTransform, MeshInstance};
use sculpt_editor_types::{GoalScene, SculptBrushKind};
use sculpt_types::{DabPlace, SculptGoal, SculptSymmetry};
use std::sync::Arc;

/// The mesh that the user sculpts.
pub struct Target {
    pub object: Entity,
    /// The one of the mesh.
    pub path: String,
    /// What the user sculpts, which can be finer than the mesh that is saved.
    pub mesh: Arc<EditMesh>,
    /// The same, with where it comes from.
    pub sculpture: Sculpture,
    pub space: Space,
}

/// Where an object is in the world, for what the user does there to be done in the space of its mesh.
#[derive(Clone, Copy, Debug)]
pub struct Space {
    pub to_world: Affine3A,
    pub to_mesh: Affine3A,
    /// The length in the world of a length of 1 in the mesh. The mean of its axes, if they are not the same.
    scale: f32,
}

/// Why nothing can be sculpted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missing {
    /// Nothing that is selected has a mesh.
    Object,
    /// The mesh of this object comes from a file, which the user cannot change.
    Editable(Entity),
    /// The mesh is not read yet.
    Mesh,
    /// The one of a modifier is not computed yet.
    Sculpture(Entity),
    /// The modifier that the user sculpts this object through cannot change the mesh.
    Modifier(Entity),
    /// The object has a side without a length.
    Flat,
}

impl Missing {
    /// What the user can do about it.
    pub fn help(self) -> &'static str {
        match self {
            Self::Object => tr("Select an object that has a mesh"),
            Self::Editable(_) => tr("This mesh comes from a file. Make it editable to sculpt it."),
            Self::Mesh => tr("The mesh is not read yet."),
            Self::Sculpture(_) => tr("The mesh is being prepared."),
            Self::Modifier(_) => tr("The modifier to sculpt through does not work."),
            Self::Flat => tr("The object is flat. Give a size to all its sides."),
        }
    }

    /// The object, if its mesh can be edited but not sculpted for now.
    pub fn object(self) -> Option<Entity> {
        match self {
            Self::Sculpture(object) | Self::Modifier(object) => Some(object),
            Self::Object | Self::Editable(_) | Self::Mesh | Self::Flat => None,
        }
    }
}

impl Target {
    /// What the user sculpts: the last object that they selected. The mesh of a modifier is computed in the background.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `selected` - The object.
    ///
    /// # Errors
    ///
    /// If nothing can be sculpted.
    pub fn find(world: WorldView, selected: Option<Entity>) -> Result<Self, Missing> {
        Self::with(world, selected, |object, recipe| {
            if let Some(sculpture) = Sculpture::find(world.world(), object, recipe) {
                return Ok(sculpture);
            }
            let modified = world.resource::<ModifiedMeshes>();
            let modified = modified.and_then(|all| all.0.get(&object).cloned());
            let is_sculpted = world.resource::<MeshInSculpt>();
            let is_sculpted = is_sculpted.is_some_and(|it| it.object == Some(object));
            Err(match modified.is_some_and(|it| !it.errors.is_empty()) {
                true if is_sculpted => Missing::Modifier(object),
                _ => Missing::Sculpture(object),
            })
        })
    }

    /// The same for an action, that computes what is not known yet.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `object` - The object.
    ///
    /// # Errors
    ///
    /// If nothing can be sculpted.
    pub fn now(world: WorldView, object: Entity) -> Result<Self, ActionError> {
        let found = Self::with(world, Some(object), |object, recipe| {
            let sculpture = Sculpture::now(world.world(), object, recipe);
            sculpture.map_err(|_| Missing::Modifier(object))
        });
        found.map_err(|missing| ActionError::new(missing.help()))
    }

    /// Finds an object and what the user sculpts of it.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `selected` - The object.
    /// * `sculpture` - Gives the mesh, from what it is made of.
    ///
    /// # Errors
    ///
    /// If nothing can be sculpted.
    fn with(
        world: WorldView,
        selected: Option<Entity>,
        sculpture: impl FnOnce(Entity, Recipe) -> Result<Sculpture, Missing>,
    ) -> Result<Self, Missing> {
        let object = selected.ok_or(Missing::Object)?;
        let Some(mesh) = world.get::<EditableMesh>(object) else {
            let is_drawn = world.get::<MeshInstance>(object).is_some()
                || world.get::<DrawnMeshes>(object).is_some();
            return Err(match is_drawn {
                true => Missing::Editable(object),
                false => Missing::Object,
            });
        };
        let path = mesh.path.clone();
        let recipe = Recipe::to_sculpt(world.world(), object).ok_or(Missing::Mesh)?;
        let sculpture = sculpture(object, recipe)?;
        let place = world.get::<GlobalTransform>(object);
        let place = place.map_or(Affine3A::IDENTITY, |place| place.affine);
        Ok(Self {
            object,
            path,
            mesh: sculpture.mesh.clone(),
            sculpture,
            space: Space::new(place).ok_or(Missing::Flat)?,
        })
    }

    /// Where a brush brings the vertices. `None` if it does not go toward something.
    ///
    /// # Arguments
    ///
    /// * `kind` - The brush.
    /// * `world` - The scene.
    /// * `extensions` - What the plugins provide.
    /// * `last` - See [`GoalScene::last`].
    ///
    /// # Errors
    ///
    /// If it needs something that is not there.
    pub fn goal(
        &self,
        kind: &SculptBrushKind,
        world: WorldView,
        extensions: &Extensions,
        last: Option<&Arc<dyn SculptGoal>>,
    ) -> Result<Option<Arc<dyn SculptGoal>>, ActionError> {
        let goal = kind.goal.map(|goal| {
            goal(&GoalScene {
                world,
                extensions,
                object: self.object,
                sculpture: &self.sculpture,
                to_mesh: self.space.to_mesh,
                last,
            })
        });
        goal.transpose()
            .map_err(|reason| ActionError::new(tr(reason)))
    }

    /// Checks that the faces can change.
    ///
    /// # Errors
    ///
    /// If a modifier that the user sculpts through keeps what they do on these faces.
    pub fn check_faces(&self) -> Result<(), ActionError> {
        match self.sculpture.has_modifier() {
            true => Err(ActionError::new(kept_faces())),
            false => Ok(()),
        }
    }

    /// What makes a new mesh the one of the scene.
    ///
    /// # Arguments
    ///
    /// * `mesh` - What the user made of the mesh.
    ///
    /// # Errors
    ///
    /// Fails if a modifier that they sculpt through cannot keep it.
    pub fn replace(self, mesh: EditMesh) -> Result<ReplaceSculpture, ActionError> {
        let sculpture = self.sculpture.with(Arc::new(mesh));
        let sculpture = sculpture.map_err(|error| ActionError::new(tr(&error.to_string())))?;
        Ok(ReplaceSculpture {
            path: self.path,
            sculpture,
        })
    }
}

/// Why the faces cannot change.
pub fn kept_faces() -> &'static str {
    tr("The faces cannot change while a modifier keeps what you sculpt. Apply it first.")
}

impl Space {
    /// The space of an object. `None` if it is flat.
    ///
    /// # Arguments
    ///
    /// * `to_world` - Where it is.
    fn new(to_world: Affine3A) -> Option<Self> {
        let volume = to_world.matrix3.determinant().abs();
        let to_mesh = to_world.inverse();
        (volume > 0.0 && to_mesh.is_finite()).then(|| Self {
            to_world,
            to_mesh,
            scale: volume.cbrt(),
        })
    }

    /// The same ray in the mesh. Distances along it stay the same.
    ///
    /// # Arguments
    ///
    /// * `origin` - Where it starts, in the world.
    /// * `direction` - Where it goes.
    pub fn ray(&self, origin: Vec3, direction: Vec3) -> Ray {
        Ray {
            origin: self.to_mesh.transform_point3(origin),
            direction: self.to_mesh.transform_vector3(direction),
        }
    }

    /// Where a surface of the mesh looks, with a length of 1.
    ///
    /// # Arguments
    ///
    /// * `normal` - Where it looks in the world.
    pub fn normal(&self, normal: Vec3) -> Vec3 {
        (self.to_world.matrix3.transpose() * normal).normalize_or_zero()
    }

    /// The same length in the mesh.
    ///
    /// # Arguments
    ///
    /// * `length` - In the world.
    pub fn length(&self, length: f32) -> f32 {
        length / self.scale
    }

    /// The same symmetry in the mesh. An object can be larger along an axis than along another one.
    ///
    /// # Arguments
    ///
    /// * `symmetry` - The one that the user chose, in meters.
    pub fn symmetry(&self, symmetry: SculptSymmetry) -> SculptSymmetry {
        SculptSymmetry {
            distance: symmetry.distance / self.meters(),
            ..symmetry
        }
    }

    /// How many meters a length of 1 along each axis of the mesh is.
    pub fn meters(&self) -> Vec3 {
        let axes = Vec3::AXES.map(|axis| self.to_world.transform_vector3(axis).length());
        Vec3::from(axes)
    }

    /// The same place of a brush in the mesh.
    ///
    /// # Arguments
    ///
    /// * `place` - Where it is in the world.
    pub fn dab(&self, place: DabPlace) -> DabPlace {
        let turned = |direction| self.to_mesh.transform_vector3(direction);
        DabPlace {
            center: self.to_mesh.transform_point3(place.center),
            radius: self.length(place.radius),
            motion: turned(place.motion),
            drag: turned(place.drag),
            turn: place.turn * self.to_mesh.matrix3.determinant().signum(),
            view: turned(place.view).normalize_or_zero(),
            pressure: place.pressure,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_repeated_is_as_far_along_each_axis_of_a_stretched_object() {
        let sizes = Vec3::new(2.0, 1.0, 0.5);
        let space = Space::new(Affine3A::from_scale(sizes)).unwrap();
        let chosen = SculptSymmetry {
            distance: Vec3::new(1.0, 2.0, 3.0),
            ..SculptSymmetry::NONE
        };
        assert_eq!(space.symmetry(chosen).distance * sizes, chosen.distance);
    }
}
