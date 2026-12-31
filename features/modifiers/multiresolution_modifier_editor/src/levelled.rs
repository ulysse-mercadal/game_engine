use crate::{COMPONENT, NAME};
use edit_mesh_types::{EditMesh, EditableMesh, LARGEST, Relief, StoredMesh};
use editor_api::ui_kit::tr;
use editor_api::{ActionContext, ActionError, WorldView};
use engine_api::ecs::{Entity, Value};
use engine_api::{Assets, CommandError, EnableComponent, SetComponent};
use mesh_levels_types::face_count;
use modeling_editor_types::{InSteps, MeshToChange, NewModifier, Steps, with_settings};
use modeling_types::modifiers_of;
use serde_json::json;
use std::sync::Arc;

/// An object with the levels of its mesh, as they are now.
pub struct Levelled {
    pub object: Entity,
    pub mesh: Arc<EditMesh>,
    /// The levels that the user chose, up to how many there are. 0 while the modifier is off.
    pub chosen: Chosen,
    /// The same, even while the modifier is off.
    pub stored: Chosen,
    modifier: Option<Modifier>,
}

/// The modifier that shows the levels.
struct Modifier {
    entity: Entity,
    settings: Value,
    is_enabled: bool,
}

/// The levels that the user chose.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Chosen {
    pub shown: u32,
    pub sculpted: u32,
}

impl Levelled {
    /// Finds the levels of an object. `None` if it has no mesh in memory.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `object` - The object.
    pub fn read(world: WorldView, object: Entity) -> Option<Self> {
        let path = &world.get::<EditableMesh>(object)?.path;
        let assets = world.resource::<Assets>()?;
        let mesh = assets.get::<StoredMesh>(path)?.0.clone();
        let modifiers = modifiers_of(world.world(), object).into_iter();
        let modifiers = modifiers.filter_map(|entity| {
            Some(Modifier {
                entity,
                settings: world.value(entity, COMPONENT)?.ok()?,
                is_enabled: world.is_enabled(entity, COMPONENT)?,
            })
        });
        let modifier = modifiers.min_by_key(|modifier| !modifier.is_enabled);
        let most = level_count(&mesh);
        let level = |name: &str| {
            let settings = &modifier.as_ref()?.settings;
            let level = u32::try_from(settings.get(name)?.as_u64()?);
            Some(level.unwrap_or(most).min(most))
        };
        let stored = Chosen {
            shown: level("levels").unwrap_or_default(),
            sculpted: level("sculpt_levels").unwrap_or_default(),
        };
        let is_on = modifier.as_ref().is_some_and(|it| it.is_enabled);
        let chosen = if is_on { stored } else { Chosen::default() };
        Some(Self {
            object,
            mesh,
            chosen,
            stored,
            modifier,
        })
    }

    /// The same for an action.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    /// * `object` - The one of its settings, or none for the last selected object.
    ///
    /// # Errors
    ///
    /// Fails if there is no mesh to change, or while a game runs.
    pub fn of(ctx: &ActionContext, object: Option<Entity>) -> Result<Self, ActionError> {
        let object = MeshToChange::of(ctx, object)?.object;
        let gone = || ActionError::new(tr("The mesh is not read yet"));
        Self::read(ctx.world, object).ok_or_else(gone)
    }

    /// How many levels the mesh has.
    pub fn count(&self) -> u32 {
        level_count(&self.mesh)
    }

    /// Whether the mesh can have a number of levels. It needs faces, but not too many.
    ///
    /// # Arguments
    ///
    /// * `count` - How many levels.
    pub fn can_have(&self, count: u32) -> bool {
        let faces = face_count(&self.mesh, count);
        count <= Relief::MOST_LEVELS && (1..=LARGEST).contains(&faces)
    }

    /// Changes the scene.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    /// * `label` - What the user reads when they undo it.
    /// * `mesh` - The new mesh, if it changes. Other objects keep the one that they shared.
    /// * `chosen` - The levels to show and to sculpt.
    ///
    /// # Errors
    ///
    /// Fails if everything is so already.
    pub fn change(
        self,
        ctx: &mut ActionContext,
        label: &'static str,
        mesh: Option<EditMesh>,
        chosen: Chosen,
    ) -> Result<(), ActionError> {
        let is_same = mesh.as_ref().is_none_or(|mesh| *mesh == *self.mesh);
        if is_same && chosen == self.chosen {
            return Err(ActionError::new(tr("Nothing would change")));
        }
        let object = self.object;
        let change = move |steps: &mut Steps| {
            if let Some(mesh) = mesh {
                let own = steps.own_mesh(object)?;
                steps.replace(&own.path, mesh)?;
            }
            choose(steps, object, self.modifier, chosen)
        };
        let change = InSteps {
            objects: vec![object],
            change,
        };
        ctx.commands.run(tr(label), change);
        Ok(())
    }
}

/// Changes the modifier of an object and turns it on, or gives it one. It comes before the others, for them to get what the user sculpts.
///
/// # Arguments
///
/// * `steps` - What makes the changes.
/// * `object` - The object.
/// * `modifier` - The modifier that is there.
/// * `chosen` - The levels to show and to sculpt.
///
/// # Errors
///
/// Fails if the plugin of the modifier is gone.
fn choose(
    steps: &mut Steps,
    object: Entity,
    modifier: Option<Modifier>,
    chosen: Chosen,
) -> Result<(), CommandError> {
    let settings = json!({ "levels": chosen.shown, "sculpt_levels": chosen.sculpted });
    let Some(modifier) = modifier else {
        let modifier = NewModifier {
            name: tr(NAME).to_owned(),
            component: COMPONENT,
            settings,
        };
        return steps.add_modifier(object, modifier, true).map(drop);
    };
    let change = SetComponent {
        entity: modifier.entity,
        component: COMPONENT.to_owned(),
        value: with_settings(modifier.settings, settings),
    };
    steps.run(change)?;
    let enable = EnableComponent {
        entity: modifier.entity,
        component: COMPONENT.to_owned(),
        enabled: true,
    };
    steps.run(enable).map(drop)
}

/// How many levels a mesh has.
///
/// # Arguments
///
/// * `mesh` - The mesh.
pub fn level_count(mesh: &EditMesh) -> u32 {
    mesh.relief().map_or(0, Relief::level_count)
}
