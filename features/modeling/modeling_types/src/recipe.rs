use crate::{ModifierStep, modifiers_of};
use edit_mesh_types::{EditMesh, EditableMesh, StoredMesh};
use engine_api::ecs::{Entity, World};
use engine_api::{Assets, Extensions};
use std::fmt::{Debug, Formatter, Result as Written};
use std::sync::Arc;

/// A mesh and the modifiers to apply to it.
#[derive(Clone, Default)]
pub struct Recipe {
    pub source: Arc<EditMesh>,
    pub steps: Arc<Vec<ModifierStep>>,
}

/// What came out of each modifier: its mesh, or why it was skipped.
pub type StepResult = Result<Arc<EditMesh>, String>;

impl Recipe {
    /// Reads the one of an object, as it is now. `None` if its mesh is not in memory.
    ///
    /// # Arguments
    ///
    /// * `world` - Where the object is.
    /// * `object` - An entity with an [`EditableMesh`].
    pub fn read(world: &World, object: Entity) -> Option<Self> {
        let path = &world.get::<EditableMesh>(object)?.path;
        let assets = world.resource::<Assets>()?;
        let source = assets.get::<StoredMesh>(path)?;
        Some(Self {
            source: source.0.clone(),
            steps: Arc::new(steps_of(world, &*world.resource::<Extensions>()?, object)),
        })
    }

    /// Reads the one of the mesh that the user sculpts. It has the first modifier that keeps what they do, or none. `None` if
    /// the mesh of the object is not in memory.
    ///
    /// # Arguments
    ///
    /// * `world` - Where the object is.
    /// * `object` - An entity with an [`EditableMesh`].
    pub fn to_sculpt(world: &World, object: Entity) -> Option<Self> {
        let path = &world.get::<EditableMesh>(object)?.path;
        let source = world.resource::<Assets>()?;
        let source = source.get::<StoredMesh>(path)?.0.clone();
        let extensions = world.resource::<Extensions>()?;
        let steps = modifiers_of(world, object).into_iter();
        let mut steps =
            steps.filter_map(|modifier| ModifierStep::read(world, &extensions, object, modifier));
        let step = steps.find_map(|step| step.into_sculpted(&source));
        Some(Self {
            source,
            steps: Arc::new(step.into_iter().collect()),
        })
    }

    /// Whether it gives a mesh that looks the same. Choosing vertices does not change it.
    ///
    /// # Arguments
    ///
    /// * `other` - The one to compare with.
    pub fn looks_like(&self, other: &Self) -> bool {
        let is_same = Arc::ptr_eq(&self.source, &other.source);
        self.has_same_steps(other) && (is_same || self.source.looks_like(&other.source))
    }

    /// Whether some modifier needs a file that is still being read.
    pub fn waits_for_files(&self) -> bool {
        self.steps.iter().any(ModifierStep::waits_for_files)
    }

    /// Whether both apply the same modifiers with the same settings.
    ///
    /// # Arguments
    ///
    /// * `other` - The one to compare with.
    pub fn has_same_steps(&self, other: &Self) -> bool {
        self.steps.len() == other.steps.len() && self.same_steps(other) == self.steps.len()
    }

    /// Applies the modifiers. Those that were already applied to the same mesh are not applied
    /// again.
    ///
    /// # Arguments
    ///
    /// * `before` - A recipe with what came out of its modifiers. There can be fewer results
    ///   than modifiers.
    pub fn run(&self, before: Option<(&Self, &[StepResult])>) -> Vec<StepResult> {
        let last_steps = before.map_or(&[][..], |(before, _)| &before.steps);
        let known = before.filter(|(before, _)| Arc::ptr_eq(&before.source, &self.source));
        let known = known.map_or(&[][..], |(before, results)| {
            &results[..self.same_steps(before).min(results.len())]
        });
        let mut results = known.to_vec();
        let flat = Arc::new(self.source.without_relief());
        for step in &self.steps[results.len()..] {
            step.remember(last_steps);
            let mesh = last_of(&results).unwrap_or(&flat);
            let result = step.apply(mesh, &self.source);
            results.push(result.map(Arc::new).map_err(|error| error.to_string()));
        }
        results
    }

    /// The mesh after the last modifier that could be applied.
    ///
    /// # Arguments
    ///
    /// * `results` - What came out of the first modifiers.
    pub fn last<'a>(&'a self, results: &'a [StepResult]) -> &'a Arc<EditMesh> {
        last_of(results).unwrap_or(&self.source)
    }

    /// How many steps are the same from the first one.
    ///
    /// # Arguments
    ///
    /// * `other` - The one to compare with.
    fn same_steps(&self, other: &Self) -> usize {
        if Arc::ptr_eq(&self.steps, &other.steps) {
            return self.steps.len();
        }
        let steps = self.steps.iter().zip(&*other.steps);
        steps
            .take_while(|(step, other)| step.is_same(other))
            .count()
    }
}

impl Debug for Recipe {
    fn fmt(&self, text: &mut Formatter<'_>) -> Written {
        let modifiers = self.steps.iter().map(|step| step.modifier);
        text.debug_struct(stringify!(Recipe))
            .field("source", &self.source)
            .field("modifiers", &modifiers.collect::<Vec<_>>())
            .finish()
    }
}

/// The mesh after the last modifier that could be applied. `None` if there is none.
///
/// # Arguments
///
/// * `results` - What came out of the first modifiers.
fn last_of(results: &[StepResult]) -> Option<&Arc<EditMesh>> {
    let mut meshes = results.iter().filter_map(|result| result.as_ref().ok());
    meshes.next_back()
}

/// The modifiers of an object that are known and enabled, the first one to apply first.
///
/// # Arguments
///
/// * `world` - Where the object is.
/// * `extensions` - The plugins that bring the modifiers.
/// * `object` - The one that has the modifiers.
pub fn steps_of(world: &World, extensions: &Extensions, object: Entity) -> Vec<ModifierStep> {
    let modifiers = modifiers_of(world, object).into_iter();
    modifiers
        .filter_map(|modifier| ModifierStep::read(world, extensions, object, modifier))
        .collect()
}
