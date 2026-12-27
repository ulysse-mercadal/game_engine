use crate::{ModifiedMeshes, ModifierError, Recipe};
use edit_mesh_types::{EditMesh, ReplaceMesh};
use engine_api::ecs::{Entity, Resource, World};
use engine_api::{Assets, Command, CommandError};
use glam::Vec3;
use scene_types::{Mesh, MeshChange};
use std::ops::DerefMut;
use std::sync::Arc;

/// The object that the user sculpts. It is drawn without its modifiers, and what is drawn is
/// [ready to move](EditMesh::parts_to_move).
#[derive(Resource, Clone, Debug, Default)]
#[resource(id = "modeling.mesh_in_sculpt")]
pub struct MeshInSculpt {
    /// It has an [`EditableMesh`](edit_mesh_types::EditableMesh).
    pub object: Option<Entity>,
    pub look: SculptLook,
    /// The last object, that the look is about.
    last: Option<Entity>,
    /// Those that were computed through a modifier, the last one at the end.
    known: Vec<Sculpture>,
}

/// The mesh that the user sculpts, with what it comes from.
#[derive(Clone, Debug, Default)]
pub struct Sculpture {
    /// The mesh that is edited, with the modifier that the user sculpts through. Without any, they sculpt this mesh.
    pub recipe: Recipe,
    pub mesh: Arc<EditMesh>,
}

impl Sculpture {
    /// Finds the one of an object. `None` while it is computed in the background, which is only done for the object that is
    /// sculpted now.
    ///
    /// # Arguments
    ///
    /// * `world` - Where the object is.
    /// * `object` - The object.
    /// * `recipe` - See [`Recipe::to_sculpt`].
    pub fn find(world: &World, object: Entity, recipe: Recipe) -> Option<Self> {
        if recipe.steps.is_empty() {
            let mesh = recipe.source.clone();
            return Some(Self { recipe, mesh });
        }
        let is_it = |other: &Recipe| {
            Arc::ptr_eq(&other.source, &recipe.source) && other.has_same_steps(&recipe)
        };
        let known = world.resource::<MeshInSculpt>()?;
        if let Some(known) = known.known.iter().rev().find(|known| is_it(&known.recipe)) {
            return Some(known.clone());
        }
        let modified = world.resource::<ModifiedMeshes>()?;
        let modified = modified.0.get(&object)?;
        let is_there = is_it(&modified.recipe) && modified.errors.is_empty();
        let mesh = modified.mesh.clone();
        is_there.then_some(Self { recipe, mesh })
    }

    /// Computes the one of a recipe, which takes a while.
    ///
    /// # Arguments
    ///
    /// * `recipe` - See [`Recipe::to_sculpt`].
    ///
    /// # Errors
    ///
    /// Fails if the modifier does.
    pub fn new(recipe: Recipe) -> Result<Self, ModifierError> {
        let mut mesh = recipe.source.clone();
        for step in recipe.steps.iter() {
            mesh = Arc::new(step.apply(&mesh, &recipe.source)?);
        }
        Ok(Self { recipe, mesh })
    }

    /// The one that the user made of this one.
    ///
    /// # Arguments
    ///
    /// * `mesh` - What they made.
    ///
    /// # Errors
    ///
    /// Fails if the modifier cannot keep it.
    pub fn with(&self, mesh: Arc<EditMesh>) -> Result<Self, ModifierError> {
        let source = match self.recipe.steps.first() {
            Some(step) => Arc::new(step.sculpted(&self.recipe.source, &mesh)?),
            None => mesh.clone(),
        };
        let steps = self.recipe.steps.clone();
        let recipe = Recipe { source, steps };
        Ok(Self { recipe, mesh })
    }

    /// Finds the one of an object, or computes it now, for the ones after not to do it again.
    ///
    /// # Arguments
    ///
    /// * `world` - Where the object is.
    /// * `object` - The object.
    /// * `recipe` - See [`Recipe::to_sculpt`].
    ///
    /// # Errors
    ///
    /// Fails if the modifier does.
    pub fn now(world: &World, object: Entity, recipe: Recipe) -> Result<Self, ModifierError> {
        if let Some(known) = Self::find(world, object, recipe.clone()) {
            return Ok(known);
        }
        let sculpture = Self::new(recipe)?;
        if let Some(mut known) = world.resource_mut::<MeshInSculpt>() {
            known.remember(&sculpture);
        }
        Ok(sculpture)
    }

    /// Where each vertex would be without the details that the user sculpted over the mesh. This takes a while. `None` if there
    /// cannot be any, or if the modifier fails.
    pub fn without_details(&self) -> Option<Vec<Vec3>> {
        let step = self.recipe.steps.first()?;
        let mesh = step.without_details(&self.recipe.source).ok()??;
        Some(mesh.positions().to_vec())
    }

    /// Whether the user sculpts through a modifier, that only keeps the same faces.
    pub fn has_modifier(&self) -> bool {
        !self.recipe.steps.is_empty()
    }
}

impl MeshInSculpt {
    /// Remembers what the user sculpts, for it not to be computed again when they undo what comes after.
    ///
    /// # Arguments
    ///
    /// * `sculpture` - What they sculpt.
    pub fn remember(&mut self, sculpture: &Sculpture) {
        /// More would take a lot of memory.
        const MOST: usize = 12;
        let is_it = |other: &Sculpture| Arc::ptr_eq(&other.mesh, &sculpture.mesh);
        if !sculpture.has_modifier() || self.known.last().is_some_and(is_it) {
            return;
        }
        self.known.retain(|known| !is_it(known));
        self.known.push(sculpture.clone());
        let more = self.known.len().saturating_sub(MOST);
        self.known.drain(..more);
    }
}

/// Makes what the user sculpted the mesh of every object that has a path.
pub struct ReplaceSculpture {
    pub path: String,
    pub sculpture: Sculpture,
}

impl Command for ReplaceSculpture {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        current(world)?.remember(&self.sculpture);
        let replace = ReplaceMesh {
            path: self.path,
            mesh: Some(self.sculpture.recipe.source),
        };
        Box::new(replace).apply(world)
    }
}

/// What the renderer has for the object that the user sculpts.
#[derive(Clone, Debug, Default)]
pub enum SculptLook {
    /// Nobody knows, so it has to be computed.
    #[default]
    Unknown,
    /// A stroke moves it. Nothing else changes it meanwhile.
    Moving,
    /// It looks like this, that does not have to be computed again.
    Mesh(Sculpture),
}

/// Shows an object as the one that the user sculpts, or none. It is still shown for a moment once this is taken back,
/// as an editor does before each change.
#[derive(Clone, Copy, Debug)]
pub struct SculptObject(pub Option<Entity>);

impl Command for SculptObject {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let mut current = current(world)?;
        if self.0.is_some() && self.0 != current.last {
            current.look = SculptLook::Unknown;
            current.last = self.0;
            current.known.clear();
        }
        let before = std::mem::replace(&mut current.object, self.0);
        Ok(Box::new(Self(before)))
    }
}

/// Moves what is drawn for the object that the user sculpts, much faster than when its mesh is replaced.
#[derive(Clone, Debug, Default)]
pub struct MoveDrawn {
    /// What to change in meshes of the renderer, by name.
    pub meshes: Vec<(String, MeshChange)>,
    /// What is drawn is this from now on. It is unknown if something to change is not there.
    pub look: SculptLook,
}

impl Command for MoveDrawn {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let mut current = current(world)?;
        let assets = world.resource_mut::<Assets>();
        let mut assets = assets.ok_or_else(|| CommandError::new("the plugin is gone"))?;
        let mut look = std::mem::replace(&mut current.look, self.look);
        let mut meshes = Vec::with_capacity(self.meshes.len());
        for (name, change) in self.meshes {
            match change_drawn(&mut assets, &name, change) {
                Some(before) => meshes.push((name, before)),
                None => {
                    current.look = SculptLook::Unknown;
                    look = SculptLook::Unknown;
                }
            }
        }
        Ok(Box::new(Self { meshes, look }))
    }
}

/// What is sculpted now.
///
/// # Arguments
///
/// * `world` - The one with the object.
fn current(world: &World) -> Result<impl DerefMut<Target = MeshInSculpt>, CommandError> {
    let current = world.resource_mut::<MeshInSculpt>();
    current.ok_or_else(|| CommandError::new("the plugin is gone"))
}

/// Changes a mesh of the renderer. Returns what changes it back, or `None` if something is not there. One that is replaced
/// is sent to the card again, as it can have another size.
///
/// # Arguments
///
/// * `assets` - Where the renderer finds the meshes.
/// * `name` - The one of the mesh.
/// * `change` - The change.
fn change_drawn(assets: &mut Assets, name: &str, change: MeshChange) -> Option<MeshChange> {
    let MeshChange::Whole(mesh) = change else {
        return assets.edit(name, |old: &mut Mesh| old.change(change))?;
    };
    let nothing = Mesh::new(Vec::new(), Vec::new()).ok()?;
    let before = assets.edit(name, |old: &mut Mesh| std::mem::replace(old, nothing))?;
    assets.insert(name, mesh);
    Some(MeshChange::Whole(before))
}
