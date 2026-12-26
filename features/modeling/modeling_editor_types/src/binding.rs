//! The modifiers that remember how the object that they follow was.

use edit_mesh_types::EditMesh;
use editor_api::ui_kit::tr;
use editor_api::{ActionError, WorldView};
use engine_api::ecs::{ChildOf, Component, Entity, Value, component_from, value_of};
use glam::{Affine3A, Vec3};
use modeling_types::ModifiedMeshes;
use scene_types::GlobalTransform;
use std::sync::Arc;

engine_api::extension_point! {
    /// The modifiers that the user binds to something.
    pub ModifierBindings("modeling.modifier_bindings"): ModifierBinding
}

/// The settings of a modifier that keep how another object was when the user bound it to this one, such
/// as the shape of a cage before it moves. The component has the same id as the modifier and the same
/// names of fields, but only those that matter here. The user binds with a button, and an action is
/// `modifier.bind`.
pub trait BoundModifier: Component + Default {
    /// Whether it is bound as soon as the user chooses the other object. It does nothing until they ask
    /// for it otherwise.
    const BINDS_AT_ONCE: bool = false;

    /// The other object.
    fn target(&self) -> Option<Entity>;

    /// Whether it remembers something.
    fn is_bound(&self) -> bool;

    /// Remembers how the other object is.
    ///
    /// # Arguments
    ///
    /// * `target` - The other object, as the mesh sees it.
    ///
    /// # Errors
    ///
    /// Fails if the modifier cannot follow this object.
    fn bind(&mut self, target: &BindTarget) -> Result<(), ActionError>;

    /// Forgets it.
    fn release(&mut self);
}

/// The object that a modifier is bound to.
pub struct BindTarget<'a> {
    pub world: WorldView<'a>,
    pub entity: Entity,
    /// From the world to the mesh that has the modifier.
    to_mesh: Affine3A,
}

/// Any [`BoundModifier`], without knowing its type. Settings are those of the modifier.
#[derive(Clone, Copy)]
pub struct ModifierBinding {
    /// Id of the component of the modifier.
    pub component: &'static str,
    /// See [`BoundModifier::BINDS_AT_ONCE`].
    pub binds_at_once: bool,
    /// See [`BoundModifier::target`].
    pub target: fn(&Value) -> Option<Entity>,
    /// See [`BoundModifier::is_bound`].
    pub is_bound: fn(&Value) -> bool,
    /// Gives the settings to change to bind a modifier of the scene.
    pub bind: fn(WorldView, Entity, &Value) -> Result<Value, ActionError>,
    /// Gives those to change for a modifier to forget what it was bound to.
    pub release: fn(&Value) -> Result<Value, ActionError>,
}

impl ModifierBinding {
    /// The one of a type of modifier.
    pub fn of<T: BoundModifier>() -> Self {
        Self {
            component: T::ID,
            binds_at_once: T::BINDS_AT_ONCE,
            target: |settings| read::<T>(settings).ok()?.target(),
            is_bound: |settings| read::<T>(settings).is_ok_and(|settings| settings.is_bound()),
            bind: |world, modifier, settings| {
                let mut settings = read::<T>(settings)?;
                settings.bind(&BindTarget::of(world, modifier, settings.target())?)?;
                value_of(&settings).map_err(ActionError::new)
            },
            release: |settings| {
                let mut settings = read::<T>(settings)?;
                settings.release();
                value_of(&settings).map_err(ActionError::new)
            },
        }
    }
}

/// Reads the settings of a modifier.
///
/// # Arguments
///
/// * `settings` - All of them. Those that the type does not have are left out.
fn read<T: BoundModifier>(settings: &Value) -> Result<T, ActionError> {
    component_from(settings.clone()).map_err(ActionError::new)
}

impl<'a> BindTarget<'a> {
    /// Finds it.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `modifier` - The modifier.
    /// * `target` - What it follows, if the user chose it.
    fn of(
        world: WorldView<'a>,
        modifier: Entity,
        target: Option<Entity>,
    ) -> Result<Self, ActionError> {
        let no_target = || ActionError::new(tr("Choose the object to follow first"));
        let entity = target.ok_or_else(no_target)?;
        let object = world.get::<ChildOf>(modifier).map(|parent| parent.0);
        let place = object.and_then(|object| world.get::<GlobalTransform>(object));
        let to_mesh = place.map_or(Affine3A::IDENTITY, |place| place.affine.inverse());
        if !to_mesh.is_finite() {
            return Err(ActionError::new(tr("The object is flat")));
        }
        Ok(Self {
            world,
            entity,
            to_mesh,
        })
    }

    /// Where an object is, as the mesh sees it.
    ///
    /// # Arguments
    ///
    /// * `object` - The one to follow, or one that it is made of.
    ///
    /// # Errors
    ///
    /// Fails if it has no place.
    pub fn place(&self, object: Entity) -> Result<Affine3A, ActionError> {
        let place = self.world.get::<GlobalTransform>(object);
        let no_place = || ActionError::new(tr("The object to follow is not in the scene"));
        Ok(self.to_mesh * place.ok_or_else(no_place)?.affine)
    }

    /// The mesh of the object to follow, once its own modifiers are applied.
    ///
    /// # Errors
    ///
    /// Fails if it has no mesh that can be edited, or if it is not ready.
    pub fn mesh(&self) -> Result<Arc<EditMesh>, ActionError> {
        let meshes = self.world.resource::<ModifiedMeshes>();
        let mesh = meshes.and_then(|meshes| Some(meshes.0.get(&self.entity)?.mesh.clone()));
        let text = "The object to follow has no mesh of its own";
        mesh.ok_or_else(|| ActionError::new(tr(text)))
    }

    /// Where its vertices are, as the mesh sees them.
    ///
    /// # Errors
    ///
    /// Fails if it has no mesh that can be edited, or if this mesh is empty.
    pub fn vertices(&self) -> Result<Vec<Vec3>, ActionError> {
        let place = self.place(self.entity)?;
        let mesh = self.mesh()?;
        let vertices = mesh.positions().iter();
        let vertices: Vec<_> = vertices.map(|it| place.transform_point3(*it)).collect();
        match vertices.is_empty() {
            true => Err(ActionError::new(tr(
                "The object to follow has an empty mesh",
            ))),
            false => Ok(vertices),
        }
    }
}
