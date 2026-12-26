//! The modifiers that remember how the object that they follow was.

use bevy_reflect::{PartialReflect, ReflectRef};
use edit_mesh_types::EditMesh;
use editor_api::ui_kit::tr;
use editor_api::{ActionError, WorldView};
use engine_api::Extensions;
use engine_api::ecs::{Component, Entity, Value, component_from, value_of};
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

    /// The name of the field with the other object, an `Option<Entity>`.
    const TARGET: &'static str;

    /// The name of the field that remembers how it was: an option or a list, empty while the modifier is
    /// not bound.
    const REST: &'static str;

    /// The other object.
    fn target(&self) -> Option<Entity>;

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

    /// Changes what it remembers when a tool moves the vertices of the mesh and puts the object
    /// elsewhere, so that nothing changes in the world.
    ///
    /// # Arguments
    ///
    /// * `by` - How the vertices move.
    fn move_rest(&mut self, by: Affine3A);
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
    /// See [`BoundModifier::TARGET`] and [`BoundModifier::REST`].
    fields: [&'static str; 2],
    /// Gives the settings to change to bind a modifier of an object of the scene.
    pub bind: fn(WorldView, Entity, &Value) -> Result<Value, ActionError>,
    /// Gives those to change for a modifier to forget what it was bound to.
    pub release: fn(&Value) -> Result<Value, ActionError>,
    /// Gives those to change as [`BoundModifier::move_rest`] tells.
    pub move_rest: fn(&Value, Affine3A) -> Result<Value, ActionError>,
}

impl ModifierBinding {
    /// The one of a type of modifier.
    pub fn of<T: BoundModifier>() -> Self {
        Self {
            component: T::ID,
            binds_at_once: T::BINDS_AT_ONCE,
            target: |settings| read::<T>(settings).ok()?.target(),
            fields: [T::TARGET, T::REST],
            bind: |world, object, settings| {
                let mut settings = read::<T>(settings)?;
                settings.bind(&BindTarget::of(world, object, settings.target())?)?;
                value_of(&settings).map_err(ActionError::new)
            },
            release: |settings| {
                let mut settings = read::<T>(settings)?;
                settings.release();
                value_of(&settings).map_err(ActionError::new)
            },
            move_rest: |settings, by| {
                let mut settings = read::<T>(settings)?;
                settings.move_rest(by);
                value_of(&settings).map_err(ActionError::new)
            },
        }
    }

    /// Those that the plugins bring.
    ///
    /// # Arguments
    ///
    /// * `extensions` - What the plugins bring to the editor.
    pub fn all(extensions: &Extensions) -> Vec<Self> {
        let bindings = extensions.get::<ModifierBindings>();
        bindings
            .filter_map(|binding| binding.call(|binding| *binding))
            .collect()
    }

    /// Whether settings that the user gives say what the modifier remembers.
    ///
    /// # Arguments
    ///
    /// * `settings` - The settings. Some can be missing.
    pub fn has_rest(&self, settings: &Value) -> bool {
        settings
            .get(self.fields[1])
            .is_some_and(|rest| !rest.is_null())
    }

    /// Whether a modifier follows an object, and is bound to it. It can remember a lot, so its settings
    /// are not copied.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `modifier` - The modifier.
    pub fn state(&self, world: WorldView, modifier: Entity) -> [bool; 2] {
        let mut state = [false; 2];
        world.inspect(modifier, self.component, |settings| {
            if let ReflectRef::Struct(settings) = settings.reflect_ref() {
                state = self
                    .fields
                    .map(|field| settings.field(field).is_some_and(is_filled));
            }
        });
        state
    }
}

/// Whether an option or a list has something inside.
///
/// # Arguments
///
/// * `value` - The option or the list.
fn is_filled(value: &dyn PartialReflect) -> bool {
    match value.reflect_ref() {
        ReflectRef::Enum(option) => option.variant_name() == "Some",
        ReflectRef::List(list) => !list.is_empty(),
        _ => false,
    }
}

/// Settings once some of them changed.
///
/// # Arguments
///
/// * `settings` - All of them.
/// * `change` - The new ones.
pub fn with_settings(mut settings: Value, change: Value) -> Value {
    if let (Some(settings), Value::Object(change)) = (settings.as_object_mut(), change) {
        settings.extend(change);
    }
    settings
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
    /// * `object` - What has the modifier.
    /// * `target` - What it follows, if the user chose it.
    fn of(
        world: WorldView<'a>,
        object: Entity,
        target: Option<Entity>,
    ) -> Result<Self, ActionError> {
        let no_target = || ActionError::new(tr("Choose the object to follow first"));
        let entity = target.ok_or_else(no_target)?;
        let place = world.get::<GlobalTransform>(object);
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
