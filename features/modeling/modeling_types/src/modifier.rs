use crate::FileContent;
use bevy_reflect::Reflect;
use edit_mesh_types::EditMesh;
use engine_api::LogicRegistrar;
use engine_api::ecs::{Changed, Component, Entity, Moment, Value, World, component_from};
use glam::{Affine3A, Vec3};
use scene_types::GlobalTransform;
use std::any::Any;
use std::collections::{BTreeMap, HashMap};
use std::marker::PhantomData;
use std::sync::Arc;

engine_api::extension_point! {
    /// The modifiers that an object can have. Add one with [`provide_modifier`].
    pub Modifiers("modeling.modifiers"): dyn ModifierKind
}

/// Changes the mesh that is drawn for an object, without touching the one that is edited.
///
/// It is a component with its settings, on a child of the object that also has a
/// [`StackedModifier`]. The editor shows its fields like those of any component.
pub trait Modifier: Component + Clone + PartialEq + Default {
    /// Raise it when the same settings start to give another mesh. Games then stop using what was
    /// computed before, see [`ReadyKey`](crate::ReadyKey).
    const REVISION: u32 = 1;

    /// Other objects whose place matters. It can only use those in [`Modifier::apply`].
    fn objects(&self) -> Vec<Entity> {
        Vec::new()
    }

    /// Those of [`Modifier::objects`] whose mesh matters too, once their own modifiers are
    /// applied.
    fn meshes(&self) -> Vec<Entity> {
        Vec::new()
    }

    /// The files that it needs, from the folder of the project. They are read again when they
    /// change.
    fn files(&self) -> Vec<String> {
        Vec::new()
    }

    /// Takes what the same modifier computed with the settings before, such as a
    /// [`Memory`](crate::Memory), if it can still be useful.
    ///
    /// # Arguments
    ///
    /// * `before` - The modifier as it was the last time.
    fn remember(&self, before: &Self) {
        let _ = before;
    }

    /// Gives the new mesh. It is called on another thread. The mesh has no [details](edit_mesh_types::Relief), see
    /// [`Places::with_details`].
    ///
    /// # Arguments
    ///
    /// * `mesh` - The one that comes out of the modifier before.
    /// * `places` - What it asked for with [`Modifier::objects`], [`Modifier::meshes`] and
    ///   [`Modifier::files`].
    ///
    /// # Errors
    ///
    /// Fails if it cannot change this mesh. The modifier is then skipped.
    fn apply(&self, mesh: &EditMesh, places: &Places) -> Result<EditMesh, ModifierError>;

    /// Whether the user sculpts what [`Modifier::to_sculpt`] gives instead of the mesh below, which gets what they do with
    /// [`Modifier::sculpted`].
    ///
    /// # Arguments
    ///
    /// * `mesh` - The one that is edited.
    fn is_sculpted(&self, mesh: &EditMesh) -> bool {
        _ = mesh;
        false
    }

    /// The mesh that the user sculpts. It is the only modifier that counts for it.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The one that is edited.
    ///
    /// # Errors
    ///
    /// Fails if it cannot change this mesh.
    fn to_sculpt(&self, mesh: &EditMesh) -> Result<EditMesh, ModifierError> {
        Ok(mesh.clone())
    }

    /// The same as [`Modifier::to_sculpt`], without the details that the user sculpted over the mesh. `None` if there cannot be
    /// any.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The one that is edited.
    ///
    /// # Errors
    ///
    /// Fails if it cannot change this mesh.
    fn without_details(&self, mesh: &EditMesh) -> Result<Option<EditMesh>, ModifierError> {
        _ = mesh;
        Ok(None)
    }

    /// The mesh to edit once what [`Modifier::to_sculpt`] gave was sculpted. It gives the same thing when it is asked again.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The one that was edited until now.
    /// * `sculpted` - What the user made.
    ///
    /// # Errors
    ///
    /// Fails if it cannot keep what they did, such as when they changed the faces.
    fn sculpted(&self, mesh: &EditMesh, sculpted: &EditMesh) -> Result<EditMesh, ModifierError> {
        _ = mesh;
        Ok(sculpted.clone())
    }
}

/// Why a modifier leaves the mesh as it is, for the user.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ModifierError(String);

impl ModifierError {
    /// An error with a message.
    ///
    /// # Arguments
    ///
    /// * `message` - What the user reads, in English and without a capital. The editor translates it.
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }

    /// For a modifier that panics.
    pub(crate) fn stopped() -> Self {
        Self::new("the modifier stopped working")
    }

    /// For a result with more than [`LARGEST`](edit_mesh_types::LARGEST) elements.
    pub fn too_large() -> Self {
        Self::new("the result would be too large")
    }
}

/// The part of a number that is lost after a few operations.
const ROUNDING: f32 = 32.0 * f32::EPSILON;

/// Where other objects are, from the one that has the modifier, with their meshes, and what is in
/// some files.
#[derive(Clone, Debug, Default)]
pub struct Places {
    places: HashMap<Entity, Affine3A>,
    meshes: HashMap<Entity, Arc<EditMesh>>,
    edited: Option<Arc<EditMesh>>,
    files: BTreeMap<String, FileContent>,
    /// How far a place can be from the right one, because numbers are rounded.
    margin: f32,
}

impl PartialEq for Places {
    /// Meshes and files that are not the same ones in memory count as different, without looking
    /// at them.
    /// Places are the same up to rounding: two objects that move together would seem to move from
    /// each other. The mesh that the user edits is not looked at.
    fn eq(&self, other: &Self) -> bool {
        let is_same = |(object, mesh): (&Entity, &Arc<EditMesh>)| {
            let other = other.meshes.get(object);
            other.is_some_and(|other| Arc::ptr_eq(mesh, other))
        };
        let is_same_file = |(path, content): (&String, &FileContent)| {
            let other = other.files.get(path);
            other.is_some_and(|other| content.is_same(other))
        };
        let margin = self.margin.max(other.margin);
        let is_close = |(object, place): (&Entity, &Affine3A)| {
            let other = other.places.get(object);
            other.is_some_and(|other| is_close(*place, *other, margin))
        };
        self.places.len() == other.places.len()
            && self.places.iter().all(is_close)
            && self.meshes.len() == other.meshes.len()
            && self.meshes.iter().all(is_same)
            && self.files.len() == other.files.len()
            && self.files.iter().all(is_same_file)
    }
}

/// Whether two places are the same, up to rounding.
///
/// # Arguments
///
/// * `one` - A place.
/// * `other` - The other place.
/// * `margin` - How far they can be from each other.
fn is_close(one: Affine3A, other: Affine3A, margin: f32) -> bool {
    let largest = one.matrix3.to_cols_array().map(f32::abs);
    let largest = largest.into_iter().fold(0.0, f32::max);
    let distance = one.translation.abs().max_element();
    let gap = (one.translation - other.translation).abs().max_element();
    one.matrix3.abs_diff_eq(other.matrix3, ROUNDING * largest)
        && gap <= margin + ROUNDING * distance
}

impl Places {
    /// Those of some objects. The ones that are gone have no place.
    ///
    /// # Arguments
    ///
    /// * `world` - Where the objects are.
    /// * `object` - The one that has the modifier.
    /// * `others` - The objects to look at.
    pub fn new(world: &World, object: Entity, others: &[Entity]) -> Self {
        let place = |entity| Some(world.get::<GlobalTransform>(entity)?.affine);
        let from_world = place(object).unwrap_or_default().inverse();
        let found = others
            .iter()
            .filter_map(|other| Some((*other, from_world * place(*other)?)));
        Self {
            places: found.filter(|(_, place)| place.is_finite()).collect(),
            meshes: HashMap::new(),
            edited: None,
            files: BTreeMap::new(),
            margin: ROUNDING * from_world.translation.length(),
        }
    }

    /// Where an object is. `None` if it is gone.
    ///
    /// # Arguments
    ///
    /// * `object` - One of [`Modifier::objects`].
    pub fn get(&self, object: Entity) -> Option<Affine3A> {
        self.places.get(&object).copied()
    }

    /// The mesh of an object. `None` if it has none that can be edited, or if it needs the one
    /// that has the modifier.
    ///
    /// # Arguments
    ///
    /// * `object` - One of [`Modifier::meshes`].
    pub fn mesh(&self, object: Entity) -> Option<&Arc<EditMesh>> {
        self.meshes.get(&object)
    }

    /// The mesh of an object, with where it is.
    ///
    /// # Arguments
    ///
    /// * `object` - One of [`Modifier::meshes`].
    ///
    /// # Errors
    ///
    /// Fails if it is gone, if it has no mesh that can be edited, or if this mesh needs the one that
    /// has the modifier.
    pub fn followed(&self, object: Entity) -> Result<(&Arc<EditMesh>, Affine3A), ModifierError> {
        let followed = self.mesh(object).zip(self.get(object));
        followed.ok_or_else(|| ModifierError::new("the other object has no mesh that can be used"))
    }

    /// The same for a mesh whose vertices are remembered.
    ///
    /// # Arguments
    ///
    /// * `object` - One of [`Modifier::meshes`].
    /// * `rest` - Where its vertices were.
    ///
    /// # Errors
    ///
    /// Fails as [`followed`](Self::followed) does, or if it does not have as many vertices anymore.
    pub fn bound(
        &self,
        object: Entity,
        rest: &[Vec3],
    ) -> Result<(&Arc<EditMesh>, Affine3A), ModifierError> {
        let followed = self.followed(object)?;
        match followed.0.positions().len() == rest.len() {
            true => Ok(followed),
            false => Err(ModifierError::new(
                "the other object has other vertices since it was bound: bind it again",
            )),
        }
    }

    /// Where the vertices of a mesh are in the one that the user edits, before any modifier.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The one that comes out of the modifier before.
    ///
    /// # Errors
    ///
    /// Fails if the modifiers before added or removed vertices.
    pub fn rest(&self, mesh: &EditMesh) -> Result<&[Vec3], ModifierError> {
        let edited = self.edited.as_ref().map(|edited| edited.positions());
        let edited = edited.filter(|edited| edited.len() == mesh.positions().len());
        edited.ok_or_else(|| {
            ModifierError::new("it needs the vertices that you edit: put it before what adds some")
        })
    }

    /// A mesh with the [details](edit_mesh_types::Relief) of the one that the user edits, which the modifiers do not give to
    /// each other.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The one that comes out of the modifier before.
    ///
    /// # Errors
    ///
    /// Fails if the modifiers before changed the faces.
    pub fn with_details(&self, mesh: &EditMesh) -> Result<EditMesh, ModifierError> {
        let Some(edited) = &self.edited else {
            return Ok(mesh.clone());
        };
        let mut detailed = mesh.clone();
        let changed = "it needs the faces that you edit: put it before what changes them";
        if edited.relief().is_some() && !mesh.has_same_faces(edited) {
            return Err(ModifierError::new(changed));
        }
        let fits = detailed.set_relief(edited.relief().cloned());
        fits.map_err(|_| ModifierError::new(changed))?;
        Ok(detailed)
    }

    /// What is in a file.
    ///
    /// # Arguments
    ///
    /// * `path` - One of [`Modifier::files`].
    ///
    /// # Errors
    ///
    /// Fails if it cannot be read, or if it is not read yet: the modifier is then applied again
    /// once it is.
    pub fn file(&self, path: &str) -> Result<&[u8], ModifierError> {
        let content = self.files.get(path);
        let content = content.ok_or_else(|| ModifierError::new("the file is being read"))?;
        content.bytes().map_err(ModifierError::new)
    }

    /// A number that changes with what is in a file. `None` if it is not there.
    ///
    /// # Arguments
    ///
    /// * `path` - One of [`Modifier::files`].
    pub fn file_key(&self, path: &str) -> Option<u64> {
        let content = self.files.get(path)?;
        content.bytes().is_ok().then(|| content.key())
    }

    /// Whether a file was read, even if it could not be.
    ///
    /// # Arguments
    ///
    /// * `path` - One of [`Modifier::files`].
    pub(crate) fn knows_file(&self, path: &str) -> bool {
        self.files.contains_key(path)
    }

    /// The same with a file.
    ///
    /// # Arguments
    ///
    /// * `path` - Its path, from the folder of the project.
    /// * `content` - What is in it.
    #[must_use]
    pub fn with_file(mut self, path: impl Into<String>, content: FileContent) -> Self {
        self.files.insert(path.into(), content);
        self
    }

    /// The same with the mesh that the user edits.
    ///
    /// # Arguments
    ///
    /// * `edited` - The mesh.
    #[must_use]
    pub fn with_edited(mut self, edited: Arc<EditMesh>) -> Self {
        self.edited = Some(edited);
        self
    }

    /// The same with another object.
    ///
    /// # Arguments
    ///
    /// * `object` - The object.
    /// * `place` - Where it is, from the one that has the modifier.
    #[must_use]
    pub fn with(mut self, object: Entity, place: Affine3A) -> Self {
        self.places.insert(object, place);
        self
    }

    /// The same with the mesh of an object.
    ///
    /// # Arguments
    ///
    /// * `object` - The object.
    /// * `mesh` - Its mesh, once its modifiers are applied.
    #[must_use]
    pub fn with_mesh(mut self, object: Entity, mesh: Arc<EditMesh>) -> Self {
        self.meshes.insert(object, mesh);
        self
    }
}

/// Makes the entity a modifier of its parent, along with the component that has the settings.
/// Disabling that component skips the modifier.
#[derive(Component, Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[component(id = "modeling.stacked", always_active)]
pub struct StackedModifier {
    /// The lowest one is applied first.
    pub order: i32,
}

/// Any [`Modifier`], without knowing its type.
pub trait ModifierKind: Send + Sync {
    /// Id of the component that has its settings.
    fn component(&self) -> &'static str;

    /// See [`Modifier::REVISION`].
    fn revision(&self) -> u32;

    /// `None` if the entity does not have this modifier, or if it is disabled.
    ///
    /// # Arguments
    ///
    /// * `world` - Where the modifier is.
    /// * `entity` - The one that may have it.
    fn settings(&self, world: &World, entity: Entity) -> Option<Box<dyn ModifierSettings>>;

    /// The modifier with these settings, without any entity that has it.
    ///
    /// # Arguments
    ///
    /// * `settings` - The settings. Those that are missing are the usual ones.
    ///
    /// # Errors
    ///
    /// Fails if they are not settings of this modifier.
    fn read(&self, settings: Value) -> Result<Box<dyn ModifierSettings>, String>;

    /// Whether the settings of some entity changed since then.
    ///
    /// # Arguments
    ///
    /// * `world` - Where the modifiers are.
    /// * `since` - When it was looked at before.
    fn changed(&self, world: &World, since: Moment) -> bool;
}

/// What a [`Modifier`] has to do, as it was at some point.
pub trait ModifierSettings: Any + Send + Sync {
    /// Whether both are the same modifier with the same settings.
    ///
    /// # Arguments
    ///
    /// * `other` - The one to compare with.
    fn is_same(&self, other: &dyn ModifierSettings) -> bool;

    /// See [`Modifier::remember`].
    ///
    /// # Arguments
    ///
    /// * `before` - The last settings. Nothing happens if they are those of another type.
    fn remember(&self, before: &dyn ModifierSettings);

    /// See [`Modifier::objects`].
    fn objects(&self) -> Vec<Entity>;

    /// See [`Modifier::meshes`].
    fn meshes(&self) -> Vec<Entity>;

    /// See [`Modifier::files`].
    fn files(&self) -> Vec<String>;

    /// See [`Modifier::apply`].
    ///
    /// # Arguments
    ///
    /// * `mesh` - The one that comes out of the modifier before.
    /// * `places` - What it asked for.
    ///
    /// # Errors
    ///
    /// Fails if it cannot change this mesh.
    fn apply(&self, mesh: &EditMesh, places: &Places) -> Result<EditMesh, ModifierError>;

    /// See [`Modifier::is_sculpted`].
    ///
    /// # Arguments
    ///
    /// * `mesh` - The one that is edited.
    fn is_sculpted(&self, mesh: &EditMesh) -> bool;

    /// See [`Modifier::to_sculpt`].
    ///
    /// # Arguments
    ///
    /// * `mesh` - The one that is edited.
    ///
    /// # Errors
    ///
    /// Fails if it cannot change this mesh.
    fn to_sculpt(&self, mesh: &EditMesh) -> Result<EditMesh, ModifierError>;

    /// See [`Modifier::without_details`].
    ///
    /// # Arguments
    ///
    /// * `mesh` - The one that is edited.
    ///
    /// # Errors
    ///
    /// Fails if it cannot change this mesh.
    fn without_details(&self, mesh: &EditMesh) -> Result<Option<EditMesh>, ModifierError>;

    /// See [`Modifier::sculpted`].
    ///
    /// # Arguments
    ///
    /// * `mesh` - The one that was edited until now.
    /// * `sculpted` - What the user made.
    ///
    /// # Errors
    ///
    /// Fails if it cannot keep what they did.
    fn sculpted(&self, mesh: &EditMesh, sculpted: &EditMesh) -> Result<EditMesh, ModifierError>;
}

impl<T: Modifier> ModifierSettings for T {
    fn is_same(&self, other: &dyn ModifierSettings) -> bool {
        let other: &dyn Any = other;
        other.downcast_ref::<T>() == Some(self)
    }

    fn remember(&self, before: &dyn ModifierSettings) {
        let before: &dyn Any = before;
        if let Some(before) = before.downcast_ref::<T>() {
            Modifier::remember(self, before);
        }
    }

    fn objects(&self) -> Vec<Entity> {
        Modifier::objects(self)
    }

    fn meshes(&self) -> Vec<Entity> {
        Modifier::meshes(self)
    }

    fn files(&self) -> Vec<String> {
        Modifier::files(self)
    }

    fn apply(&self, mesh: &EditMesh, places: &Places) -> Result<EditMesh, ModifierError> {
        Modifier::apply(self, mesh, places)
    }

    fn is_sculpted(&self, mesh: &EditMesh) -> bool {
        Modifier::is_sculpted(self, mesh)
    }

    fn to_sculpt(&self, mesh: &EditMesh) -> Result<EditMesh, ModifierError> {
        Modifier::to_sculpt(self, mesh)
    }

    fn without_details(&self, mesh: &EditMesh) -> Result<Option<EditMesh>, ModifierError> {
        Modifier::without_details(self, mesh)
    }

    fn sculpted(&self, mesh: &EditMesh, sculpted: &EditMesh) -> Result<EditMesh, ModifierError> {
        Modifier::sculpted(self, mesh, sculpted)
    }
}

struct Kind<T>(PhantomData<fn() -> T>);

impl<T: Modifier> ModifierKind for Kind<T> {
    fn component(&self) -> &'static str {
        T::ID
    }

    fn revision(&self) -> u32 {
        T::REVISION
    }

    fn settings(&self, world: &World, entity: Entity) -> Option<Box<dyn ModifierSettings>> {
        if world.is_enabled::<T>(entity) != Some(true) {
            return None;
        }
        Some(Box::new(world.get::<T>(entity)?.clone()))
    }

    fn read(&self, settings: Value) -> Result<Box<dyn ModifierSettings>, String> {
        Ok(Box::new(component_from::<T>(settings)?))
    }

    fn changed(&self, world: &World, since: Moment) -> bool {
        let changed = world.query_since::<(Entity, Changed<T>)>(since);
        changed.iter().next().is_some() || world.lost_since::<T>(since)
    }
}

/// Everything that a plugin has to declare to bring a modifier.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn provide_modifier<T: Modifier>(registrar: &mut LogicRegistrar) {
    registrar.component::<T>();
    registrar.provide::<Modifiers>(Box::new(Kind::<T>(PhantomData)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Quat;

    /// Where an object is from another one, when something moves both of them.
    ///
    /// # Arguments
    ///
    /// * `parent` - Where both are carried to.
    /// * `offset` - How far the second one is from where it was put.
    fn places(parent: Affine3A, offset: f32) -> Places {
        let mut world = World::new();
        let one = Affine3A::from_translation(Vec3::new(1.0, 2.0, 3.0));
        let place = Vec3::new(-2.0 + offset, 0.5, 1.0);
        let other = Affine3A::from_rotation_translation(Quat::from_rotation_y(0.4), place);
        let [one, other] = [one, other].map(|place| {
            let affine = parent * place;
            world.spawn(GlobalTransform { affine }).unwrap()
        });
        Places::new(&world, one, &[other])
    }

    #[test]
    fn objects_that_move_together_stay_at_the_same_place() {
        let start = places(Affine3A::IDENTITY, 0.0);
        for step in 1..200 {
            let step = step as f32;
            let turn = Quat::from_rotation_x(step * 0.1);
            let parent = Affine3A::from_rotation_translation(turn, Vec3::splat(step * 5.0));
            assert!(places(parent, 0.0) == start, "step {step}");
        }
        assert!(places(Affine3A::IDENTITY, 0.001) != start);
    }
}
