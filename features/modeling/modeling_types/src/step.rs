use crate::{ModifierError, ModifierKind, ModifierSettings, Modifiers, Places};
use edit_mesh_types::EditMesh;
use engine_api::ecs::{Entity, Prefab, World};
use engine_api::{Extensions, SharedExtension};

/// One modifier of an object, ready to be applied on any thread.
pub struct ModifierStep {
    /// The entity that has the settings.
    pub modifier: Entity,
    kind: SharedExtension<dyn ModifierKind>,
    settings: Box<dyn ModifierSettings>,
    places: Places,
    follows_objects: bool,
}

impl ModifierStep {
    /// `None` if the entity has no modifier that is known and enabled.
    pub fn read(
        world: &World,
        extensions: &Extensions,
        object: Entity,
        modifier: Entity,
    ) -> Option<Self> {
        let mut kinds = extensions.get::<Modifiers>();
        let (kind, settings) = kinds.find_map(|kind| {
            let settings = kind.call(|kind| kind.settings(world, modifier)).flatten()?;
            Some((kind.share(), settings))
        })?;
        let others = kind.call(|_| settings.objects()).unwrap_or_default();
        Some(Self {
            modifier,
            kind,
            settings,
            places: Places::new(world, object, &others),
            follows_objects: !others.is_empty(),
        })
    }

    /// Whether it gives the same mesh as another one, from the same one.
    pub fn is_same(&self, other: &Self) -> bool {
        self.modifier == other.modifier
            && self.settings.is_same(&*other.settings)
            && self.places == other.places
    }

    /// Everything that changes its result, as a text that does not depend on the numbers that
    /// entities have at the moment. `None` if the settings cannot be written.
    ///
    /// # Arguments
    ///
    /// * `world` - Where the modifier is.
    pub fn describe(&self, world: &World) -> Option<String> {
        let others = self.kind.call(|_| self.settings.objects())?;
        let number = |entity| {
            let position = others.iter().position(|other| *other == entity);
            position.map_or(Entity::default(), |it| Prefab::reference(it as u32))
        };
        let id = self.kind.call(|kind| kind.component())?;
        let saved = world.save_component_with(self.modifier, id, &number)?;
        let saved = saved.ok()?;
        let places = others.iter().map(|other| self.places.get(*other));
        let places = places.map(|place| Some(place?.to_cols_array().map(f32::to_bits)));
        let places: Vec<_> = places.collect();
        let (version, settings) = (saved.version, saved.value);
        Some(format!("{id} {version} {settings} {places:?}\n"))
    }

    /// Whether it changes when other objects move.
    pub fn follows_objects(&self) -> bool {
        self.follows_objects
    }

    pub fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, ModifierError> {
        let result = self.kind.call(|_| self.settings.apply(mesh, &self.places));
        result.unwrap_or_else(|| Err(ModifierError::new("the modifier stopped working")))
    }
}
