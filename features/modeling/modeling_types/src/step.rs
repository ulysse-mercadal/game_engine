use crate::{
    Description, ModifiedMeshes, ModifierError, ModifierFiles, ModifierKind, ModifierSettings,
    Modifiers, Places, modifiers_of,
};
use edit_mesh_types::EditMesh;
use engine_api::ecs::{Entity, Prefab, World};
use engine_api::{Extensions, SharedExtension};
use std::sync::Arc;

/// One modifier of an object, ready to be applied on any thread.
pub struct ModifierStep {
    /// The entity that has the settings.
    pub modifier: Entity,
    kind: SharedExtension<dyn ModifierKind>,
    settings: Box<dyn ModifierSettings>,
    places: Places,
    follows_objects: bool,
    follows_meshes: bool,
    /// The paths of the files that it needs.
    files: Vec<String>,
    /// Whether it gives the mesh to sculpt instead of the one to look at.
    is_to_sculpt: bool,
}

type Settings = Box<dyn ModifierSettings>;

/// Reads the settings of a modifier. `None` if it is not one that is known and enabled.
///
/// # Arguments
///
/// * `world` - Where the modifier is.
/// * `extensions` - The plugins that bring the modifiers.
/// * `modifier` - The entity with the settings.
fn settings_of(
    world: &World,
    extensions: &Extensions,
    modifier: Entity,
) -> Option<(SharedExtension<dyn ModifierKind>, Settings)> {
    let mut kinds = extensions.get::<Modifiers>();
    kinds.find_map(|kind| {
        let settings = kind.call(|kind| kind.settings(world, modifier)).flatten()?;
        Some((kind.share(), settings))
    })
}

/// The mesh of an object once its modifiers are applied. `None` if it is not there, or if one of
/// these modifiers needs the mesh of another object: neither could be computed first.
///
/// # Arguments
///
/// * `world` - Where the objects are.
/// * `extensions` - The plugins that bring the modifiers.
/// * `object` - The one with the mesh.
/// * `user` - The one that needs it.
fn mesh_of(
    world: &World,
    extensions: &Extensions,
    object: Entity,
    user: Entity,
) -> Option<Arc<EditMesh>> {
    let mut seen = vec![object];
    let mut index = 0;
    while let Some(next) = seen.get(index).copied() {
        if next == user {
            return None;
        }
        for modifier in modifiers_of(world, next) {
            let settings = settings_of(world, extensions, modifier);
            let needed = settings.and_then(|(kind, settings)| kind.call(|_| settings.meshes()));
            let needed = needed.unwrap_or_default().into_iter();
            let needed: Vec<_> = needed.filter(|other| !seen.contains(other)).collect();
            seen.extend(needed);
        }
        index += 1;
    }
    let modified = world.resource::<ModifiedMeshes>()?;
    Some(modified.0.get(&object)?.mesh.clone())
}

impl ModifierStep {
    /// Reads a modifier. `None` if it is not one that is known and enabled.
    ///
    /// # Arguments
    ///
    /// * `world` - Where the modifier is.
    /// * `extensions` - The plugins that bring the modifiers.
    /// * `object` - The one that has the modifier.
    /// * `modifier` - The entity with the settings.
    pub fn read(
        world: &World,
        extensions: &Extensions,
        object: Entity,
        modifier: Entity,
    ) -> Option<Self> {
        let (kind, settings) = settings_of(world, extensions, modifier)?;
        let others = kind.call(|_| settings.objects()).unwrap_or_default();
        let with_mesh = kind.call(|_| settings.meshes()).unwrap_or_default();
        let mut places = Places::new(world, object, &others);
        for other in &with_mesh {
            if let Some(mesh) = mesh_of(world, extensions, *other, object) {
                places = places.with_mesh(*other, mesh);
            }
        }
        let mut files = kind.call(|_| settings.files()).unwrap_or_default();
        files.retain(|path| !path.is_empty());
        let contents = world.resource::<ModifierFiles>();
        for path in &files {
            let content = contents.as_ref().and_then(|contents| contents.0.get(path));
            if let Some(content) = content {
                places = places.with_file(path, content.clone());
            }
        }
        Some(Self {
            modifier,
            kind,
            settings,
            places,
            follows_objects: !others.is_empty(),
            follows_meshes: !with_mesh.is_empty(),
            files,
            is_to_sculpt: false,
        })
    }

    /// The same one, to give the mesh that the user sculpts. `None` if they sculpt the mesh below.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The one that is edited.
    pub(crate) fn into_sculpted(self, mesh: &EditMesh) -> Option<Self> {
        let is_sculpted = self.kind.call(|_| self.settings.is_sculpted(mesh));
        (is_sculpted == Some(true)).then_some(Self {
            is_to_sculpt: true,
            ..self
        })
    }

    /// What the user sculpts, without the details that they made. `None` if there cannot be any.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The one that is edited.
    ///
    /// # Errors
    ///
    /// Fails if the modifier cannot change this mesh, or if it panics.
    pub(crate) fn without_details(
        &self,
        mesh: &EditMesh,
    ) -> Result<Option<EditMesh>, ModifierError> {
        let result = self.kind.call(|_| self.settings.without_details(mesh));
        result.unwrap_or_else(|| Err(ModifierError::stopped()))
    }

    /// The mesh to edit once the user sculpted what this gave.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The one that was edited until now.
    /// * `sculpted` - What the user made.
    ///
    /// # Errors
    ///
    /// Fails if the modifier cannot keep it, or if it panics.
    pub(crate) fn sculpted(
        &self,
        mesh: &EditMesh,
        sculpted: &EditMesh,
    ) -> Result<EditMesh, ModifierError> {
        let result = self.kind.call(|_| self.settings.sculpted(mesh, sculpted));
        result.unwrap_or_else(|| Err(ModifierError::stopped()))
    }

    /// Whether it gives the same mesh as another one, from the same one. Never if the plugin of
    /// the modifier was reloaded in between.
    ///
    /// # Arguments
    ///
    /// * `other` - The one to compare with.
    pub fn is_same(&self, other: &Self) -> bool {
        self.modifier == other.modifier
            && self.is_to_sculpt == other.is_to_sculpt
            && self.kind.is_same(&other.kind)
            && self.settings.is_same(&*other.settings)
            && self.places == other.places
    }

    /// Adds everything that changes its result to a description, without the numbers that
    /// entities have at the moment. `None` if the settings cannot be written.
    ///
    /// # Arguments
    ///
    /// * `world` - Where the modifier is.
    /// * `description` - What the modifiers before it wrote.
    pub fn describe(&self, world: &World, description: &mut Description) -> Option<()> {
        let others = self.kind.call(|_| self.settings.objects())?;
        let number = |entity| {
            let position = others.iter().position(|other| *other == entity);
            position.map_or(Entity::default(), |it| Prefab::reference(it as u32))
        };
        let (id, revision) = self.kind.call(|kind| (kind.component(), kind.revision()))?;
        let saved = world.save_component_with(self.modifier, id, &number)?;
        let saved = saved.ok()?;
        let places = others.iter().map(|other| self.places.get(*other));
        let places = places.map(|place| Some(place?.to_cols_array().map(f32::to_bits)));
        let places: Vec<_> = places.collect();
        let meshes = self.kind.call(|_| self.settings.meshes())?;
        let meshes = meshes.iter().map(|other| self.places.mesh(*other).cloned());
        let (version, settings) = (saved.version, saved.value);
        let text = format!("{id} {revision} {version} {settings} {places:?}\n");
        description.text.push_str(&text);
        description.meshes.extend(meshes);
        let files = self.files.iter().map(|path| self.places.file_key(path));
        description.files.extend(files);
        Some(())
    }

    /// Takes what the last steps computed for the same modifier, see
    /// [`Modifier::remember`](crate::Modifier::remember). What an older version of its plugin
    /// computed is lost.
    ///
    /// # Arguments
    ///
    /// * `before` - The last steps of the object.
    pub fn remember(&self, before: &[Self]) {
        let last = before.iter().find(|step| step.modifier == self.modifier);
        if let Some(last) = last.filter(|last| last.kind.is_same(&self.kind)) {
            self.kind.call(|_| self.settings.remember(&*last.settings));
        }
    }

    /// Whether it changes when other objects move.
    pub fn follows_objects(&self) -> bool {
        self.follows_objects
    }

    /// Whether it changes when the meshes of other objects do.
    pub fn follows_meshes(&self) -> bool {
        self.follows_meshes
    }

    /// The files that it needs, from the folder of the project.
    pub fn files(&self) -> &[String] {
        &self.files
    }

    /// Whether it needs a file that is still being read.
    pub fn waits_for_files(&self) -> bool {
        self.files.iter().any(|path| !self.places.knows_file(path))
    }

    /// Applies the modifier, and returns the new mesh.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The one that comes out of the modifier before.
    /// * `edited` - The one that the user edits, before any modifier.
    ///
    /// # Errors
    ///
    /// Fails if the modifier refuses the mesh, if it panics, or if it puts a vertex too far to
    /// be counted: a file with it could not be opened again.
    pub fn apply(
        &self,
        mesh: &EditMesh,
        edited: &Arc<EditMesh>,
    ) -> Result<EditMesh, ModifierError> {
        let places = self.places.clone().with_edited(edited.clone());
        let result = self.kind.call(|_| match self.is_to_sculpt {
            true => self.settings.to_sculpt(edited),
            false => self.settings.apply(mesh, &places),
        });
        let mesh = result.unwrap_or_else(|| Err(ModifierError::stopped()))?;
        match mesh.positions().iter().all(|place| place.is_finite()) {
            true => Ok(mesh),
            false => Err(ModifierError::too_large()),
        }
    }
}
