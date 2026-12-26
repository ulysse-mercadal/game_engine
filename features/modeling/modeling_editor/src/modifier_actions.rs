//! What the user and AIs can do to the modifiers of objects.

use crate::modifiers_panel::{Shown, known, label, looks, modifiers};
use crate::objects::is_shared;
use bevy_reflect::Reflect;
use edit_mesh_types::EditableMesh;
use editor_api::ui_kit::tr;
use editor_api::{
    Action, ActionContext, ActionError, ActionKind, ActionLook, ActionSettings, EditorRegistrar,
};
use engine_api::ecs::{ChildOf, Component, Entity, Value};
use engine_api::{Batch, Command, Despawn, EnableComponent, Extensions, SetComponent, Spawn};
use inspector_editor_types::completed;
use modeling_editor_types::{ModifierBinding, Quiet, with_settings};
use modeling_types::{ApplyModifier, StackedModifier};
use scene_types::Name;

/// Adds all of them.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    registrar.action(ActionLook::<AddModifier>::new("Add a modifier"));
    registrar.action(ActionLook::<SetModifier>::new("Change a modifier"));
    registrar.action(ActionLook::<BindModifier>::new("Bind a modifier"));
    registrar.action(ActionLook::<EnableModifier>::new(
        "Turn a modifier on or off",
    ));
    registrar.action(ActionLook::<MoveModifier>::new("Move a modifier"));
    registrar.action(ActionLook::<ApplyOneModifier>::new("Apply a modifier"));
    registrar.action(ActionLook::<RemoveModifier>::new("Remove a modifier"));
}

/// Adds a modifier to an object: it changes the mesh that is drawn, and its settings can be changed
/// later, since the mesh that is edited stays as it is. Modifiers are applied one after the other.
/// `mesh.read` gives the ones that are there.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "modifier.add")]
pub struct AddModifier {
    /// What to change, or the last selected object. It needs a mesh that can be edited.
    pub object: Option<Entity>,
    /// The modifier, such as `modifier.mirror`.
    pub kind: String,
    /// The settings of the modifier.
    pub settings: ActionSettings,
    /// How many modifiers are applied before it, or none for it to be the last one.
    pub position: Option<u32>,
}

impl Action for AddModifier {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        let object = ctx.object(self.object)?;
        match ctx.world.get::<EditableMesh>(object) {
            Some(_) => Ok(()),
            None => Err(ActionError::new(tr(
                "The object has no mesh of its own. `mesh.make_editable` gives it one.",
            ))),
        }
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        let object = ctx.object(self.object)?;
        let mut looks = looks(ctx.extensions).into_iter();
        let look = looks.find(|look| look.component == self.kind);
        let look = look.ok_or_else(|| ActionError::new(tr("There is no such modifier")))?;
        let shown = modifiers(ctx.world, ctx.extensions, object);
        let order = shown.last().map_or(0, |last| last.order + 1);
        let position = self.position.map(|position| position as usize);
        let is_last = position.is_none_or(|position| position >= shown.len());
        let position = position.unwrap_or(shown.len()).min(shown.len());
        let settings = match self.settings.0 {
            Value::Null => Value::Object(Default::default()),
            settings => bound_at_once(ctx, object, look.component, settings)?,
        };
        let order = match is_last {
            true => order,
            false => position as i32,
        };
        let mut modifier = Spawn::default()
            .with(&Name(tr(label(ctx.looks, look.component)).to_owned()))
            .with(&ChildOf(object))
            .with(&StackedModifier { order });
        modifier.0.push((look.component.to_owned(), settings));
        let mut changes: Vec<Box<dyn Command>> = vec![Box::new(modifier)];
        if !is_last {
            let numbers = shown.iter().enumerate();
            let numbers =
                numbers.map(|(index, it)| (it.entity, index + usize::from(index >= position)));
            changes.push(Box::new(ordered(numbers)));
        }
        let changes = Quiet(Box::new(Batch(changes)), vec![object]);
        ctx.commands.run(tr("Add a modifier"), changes);
        Ok(())
    }

    fn kinds(ctx: &ActionContext) -> Vec<ActionKind> {
        let known = known(ctx.world);
        let looks = looks(ctx.extensions).into_iter();
        let looks = looks.filter(|look| known.contains(&look.component));
        let kinds = looks.filter_map(|look| {
            let shown = ctx.looks.get(look.component);
            Some(ActionKind {
                label: label(ctx.looks, look.component),
                settings: *ctx.world.component(look.component)?,
                look: shown.cloned(),
            })
        });
        kinds.collect()
    }
}

/// Changes the settings of a modifier.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "modifier.set")]
pub struct SetModifier {
    /// The modifier, as `mesh.read` gives it.
    pub modifier: Entity,
    /// The settings to change. The others stay as they are. `modifier.add` describes them.
    pub settings: ActionSettings,
}

impl Action for SetModifier {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        Found::of(ctx, self.modifier).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let found = Found::of(ctx, self.modifier)?;
        let id = found.modifier().look.component;
        let gone = || ActionError::new(tr("There is no such modifier"));
        let component = ctx.world.component(id).ok_or_else(gone)?;
        let value = completed(ctx, self.modifier, component, &self.settings.0)?;
        let set = SetComponent {
            entity: self.modifier,
            component: id.to_owned(),
            value: following(ctx, &found, value)?,
        };
        found.run(ctx, "Change a modifier", Box::new(set));
        Ok(())
    }
}

/// The settings of a modifier that may be bound to an object. If the user chose another one, what it
/// remembers of the first one makes no sense anymore.
///
/// # Arguments
///
/// * `ctx` - What runs the action.
/// * `found` - The modifier, as it was before.
/// * `settings` - The new ones.
fn following(ctx: &ActionContext, found: &Found, settings: Value) -> Result<Value, ActionError> {
    let Shown { entity, look, .. } = found.modifier();
    let Some(binding) = binding(ctx.extensions, look.component) else {
        return Ok(settings);
    };
    let before = ctx
        .world
        .value(*entity, look.component)
        .and_then(Result::ok);
    let target = (binding.target)(&settings);
    if target == before.and_then(|before| (binding.target)(&before)) {
        return Ok(settings);
    }
    let change = match target.is_some() && binding.binds_at_once {
        true => (binding.bind)(ctx.world, found.object, &settings)?,
        false => (binding.release)(&settings)?,
    };
    Ok(with_settings(settings, change))
}

/// The settings of a new modifier, that is bound to an object from the start if it has to be.
///
/// # Arguments
///
/// * `ctx` - What runs the action.
/// * `object` - What gets the modifier.
/// * `component` - The component of its settings.
/// * `settings` - Those that the user gives.
fn bound_at_once(
    ctx: &ActionContext,
    object: Entity,
    component: &str,
    settings: Value,
) -> Result<Value, ActionError> {
    let binding = binding(ctx.extensions, component).filter(|binding| {
        let has_target = || (binding.target)(&settings).is_some();
        binding.binds_at_once && !binding.has_rest(&settings) && has_target()
    });
    let Some(binding) = binding else {
        return Ok(settings);
    };
    let change = (binding.bind)(ctx.world, object, &settings)?;
    Ok(with_settings(settings, change))
}

/// Makes a modifier remember how the object that it follows is now: the mesh then changes when this
/// object moves or bends from there. Only some modifiers need it, such as `modifier.hook`. It can be
/// done again after changing the object.
#[derive(Component, Reflect, Clone, Debug)]
#[component(id = "modifier.bind")]
pub struct BindModifier {
    /// The modifier, as `mesh.read` gives it.
    pub modifier: Entity,
    /// Whether it follows the object, or forgets how it was. It does nothing then.
    pub is_bound: bool,
}

impl Default for BindModifier {
    fn default() -> Self {
        Self {
            modifier: Entity::default(),
            is_bound: true,
        }
    }
}

impl Action for BindModifier {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        let found = Found::of(ctx, self.modifier)?;
        let binding = binding(ctx.extensions, found.modifier().look.component);
        let useless = || ActionError::new(tr("This modifier does not have to be bound"));
        binding.map(drop).ok_or_else(useless)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        let found = Found::of(ctx, self.modifier)?;
        let id = found.modifier().look.component;
        let settings = ctx.world.value(self.modifier, id).and_then(Result::ok);
        let Some((binding, settings)) = binding(ctx.extensions, id).zip(settings) else {
            return Ok(());
        };
        let settings = match self.is_bound {
            true => (binding.bind)(ctx.world, found.object, &settings)?,
            false => (binding.release)(&settings)?,
        };
        let set = SetModifier {
            modifier: self.modifier,
            settings: ActionSettings(settings),
        };
        set.run(ctx)
    }
}

/// How a modifier is bound to an object. `None` if it does not have to be.
///
/// # Arguments
///
/// * `extensions` - What the plugins bring to the editor.
/// * `component` - The one of the modifier.
pub fn binding(extensions: &Extensions, component: &str) -> Option<ModifierBinding> {
    let mut bindings = ModifierBinding::all(extensions).into_iter();
    bindings.find(|binding| binding.component == component)
}

/// Turns a modifier on or off. One that is off keeps its settings, and does nothing.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "modifier.enable")]
pub struct EnableModifier {
    /// The modifier, as `mesh.read` gives it.
    pub modifier: Entity,
    /// Whether it is on.
    pub is_enabled: bool,
}

impl Action for EnableModifier {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        Found::of(ctx, self.modifier).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let found = Found::of(ctx, self.modifier)?;
        let change = EnableComponent {
            entity: self.modifier,
            component: found.modifier().look.component.to_owned(),
            enabled: self.is_enabled,
        };
        let label = match self.is_enabled {
            true => "Enable",
            false => "Disable",
        };
        found.run(ctx, label, Box::new(change));
        Ok(())
    }
}

/// Changes when a modifier is applied, among those of its object.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "modifier.move")]
pub struct MoveModifier {
    /// The modifier, as `mesh.read` gives it.
    pub modifier: Entity,
    /// How many of the others are applied before it.
    pub position: u32,
}

impl Action for MoveModifier {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        Found::of(ctx, self.modifier).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let found = Found::of(ctx, self.modifier)?;
        let mut entities: Vec<_> = found.all.iter().map(|it| it.entity).collect();
        entities.remove(found.index);
        let position = (self.position as usize).min(entities.len());
        entities.insert(position, self.modifier);
        let label = match position > found.index {
            true => "Move down",
            false => "Move up",
        };
        let numbers = entities.into_iter().enumerate();
        let numbers = numbers.map(|(index, entity)| (entity, index));
        found.run(ctx, label, Box::new(ordered(numbers)));
        Ok(())
    }
}

/// Makes what a modifier gives the mesh that is edited, and removes the modifier. The object only looks
/// the same when it was the first one.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "modifier.apply")]
pub struct ApplyOneModifier {
    /// The modifier, as `mesh.read` gives it.
    pub modifier: Entity,
}

impl Action for ApplyOneModifier {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.check_stopped()?;
        let found = Found::of(ctx, self.modifier)?;
        if is_shared(ctx.world, found.object) {
            let text = tr("Other objects have the same mesh, and change with it.");
            return Err(ActionError::new(text));
        }
        let component = found.modifier().look.component;
        match ctx.world.is_enabled(self.modifier, component) {
            Some(true) => Ok(()),
            _ => Err(ActionError::new(tr("The modifier is off"))),
        }
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        let found = Found::of(ctx, self.modifier)?;
        found.run(ctx, "Apply", Box::new(ApplyModifier(self.modifier)));
        Ok(())
    }
}

/// Removes a modifier. The mesh that is edited stays as it is.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "modifier.remove")]
pub struct RemoveModifier {
    /// The modifier, as `mesh.read` gives it.
    pub modifier: Entity,
}

impl Action for RemoveModifier {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        Found::of(ctx, self.modifier).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let found = Found::of(ctx, self.modifier)?;
        found.run(ctx, "Remove", Box::new(Despawn(self.modifier)));
        Ok(())
    }
}

/// A modifier that an action changes.
struct Found {
    object: Entity,
    /// Those of the object, in order.
    all: Vec<Shown>,
    index: usize,
}

impl Found {
    /// Finds a modifier.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    /// * `modifier` - The one to find.
    fn of(ctx: &ActionContext, modifier: Entity) -> Result<Self, ActionError> {
        let object = ctx.world.get::<ChildOf>(modifier).map(|parent| parent.0);
        let found = object.and_then(|object| {
            let all = modifiers(ctx.world, ctx.extensions, object);
            let index = all.iter().position(|it| it.entity == modifier)?;
            Some(Self { object, all, index })
        });
        found.ok_or_else(|| ActionError::new(tr("There is no such modifier")))
    }

    /// The one that was looked for.
    fn modifier(&self) -> &Shown {
        &self.all[self.index]
    }

    /// Makes a change that keeps the object selected.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    /// * `label` - What the user reads.
    /// * `change` - What to do.
    fn run(&self, ctx: &mut ActionContext, label: &'static str, change: Box<dyn Command>) {
        ctx.commands
            .run(tr(label), Quiet(change, vec![self.object]));
    }
}

/// Gives modifiers their place among the others. Every one gets a new number, since two of them can
/// have the same after a copy.
///
/// # Arguments
///
/// * `numbers` - Each modifier, with its place.
fn ordered(numbers: impl Iterator<Item = (Entity, usize)>) -> Batch {
    Batch::of(numbers.map(|(entity, order)| {
        let order = StackedModifier {
            order: order as i32,
        };
        SetComponent::new(entity, &order)
    }))
}
