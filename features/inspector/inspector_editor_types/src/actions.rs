//! What the user and AIs can do to the components of objects.

use bevy_reflect::enums::{EnumInfo, VariantInfo};
use bevy_reflect::{NamedField, Reflect, TypeInfo, UnnamedField};
use editor_api::ui_kit::{tr, tr_with};
use editor_api::{Action, ActionContext, ActionError, ActionSettings, check_changes};
use engine_api::ecs::{Component, ComponentDescriptor, Entity, Value};
use engine_api::{Batch, Command, EnableComponent, RemoveComponent, SetComponent};

/// Changes a component of objects, such as their place, their light or their material. It is added
/// to those that do not have it.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "component.set")]
pub struct SetComponents {
    /// Those to change, or the selected ones if there is none.
    pub objects: Vec<Entity>,
    /// The id of the component, such as `scene.transform`.
    pub component: String,
    /// The fields to change, with their new values. The others stay as they are, even inside of a
    /// structure. Either one for all the objects, or one for each of them in the same order.
    pub values: Vec<ActionSettings>,
}

impl Action for SetComponents {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        described(ctx, &self.component)?;
        ctx.objects(&self.objects).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let component = described(ctx, &self.component)?;
        let objects = ctx.objects(&self.objects)?;
        let count = self.values.len();
        if count != 1 && count != objects.len() {
            let text = tr("Give one value, or one for each object");
            return Err(ActionError::new(text));
        }
        let values = self.values.iter().cycle();
        let changes = objects.iter().zip(values).map(|(object, given)| {
            let value = completed(ctx, *object, component, &given.0)?;
            Ok(set(*object, component, value))
        });
        let changes = changes.collect::<Result<Vec<_>, ActionError>>()?;
        run_all(ctx, "Change", component, changes);
        Ok(())
    }
}

/// Adds a component to objects, such as a light, a camera or physics. Those that have it already
/// keep it as it is.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "component.add")]
pub struct AddComponent {
    /// Those to complete, or the selected ones if there is none.
    pub objects: Vec<Entity>,
    /// The id of the component, such as `scene.transform`.
    pub component: String,
    /// The fields that must not have their usual value.
    pub value: ActionSettings,
}

impl Action for AddComponent {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        described(ctx, &self.component)?;
        ctx.objects(&self.objects).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let component = described(ctx, &self.component)?;
        let mut objects = ctx.objects(&self.objects)?;
        objects.retain(|it| !ctx.world.components_of(*it).contains(&component.id));
        let changes = objects.iter().map(|object| {
            let value = completed(ctx, *object, component, &self.value.0)?;
            Ok(set(*object, component, value))
        });
        let changes = changes.collect::<Result<Vec<_>, ActionError>>()?;
        run_all(ctx, "Add", component, changes);
        Ok(())
    }
}

/// Removes a component from objects.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "component.remove")]
pub struct RemoveComponents {
    /// Those to change, or the selected ones if there is none.
    pub objects: Vec<Entity>,
    /// The id of the component, such as `scene.transform`.
    pub component: String,
}

impl Action for RemoveComponents {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        described(ctx, &self.component)?;
        ctx.objects(&self.objects).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let component = described(ctx, &self.component)?;
        let changes = ctx.objects(&self.objects)?.into_iter();
        let changes = changes.map(|entity| RemoveComponent {
            entity,
            component: component.id.to_owned(),
        });
        run_all(ctx, "Remove", component, changes.collect());
        Ok(())
    }
}

/// Turns a component of objects on or off. One that is off keeps its values, and does nothing.
#[derive(Component, Reflect, Clone, Debug)]
#[component(id = "component.enable")]
pub struct EnableComponents {
    /// Those to change, or the selected ones if there is none.
    pub objects: Vec<Entity>,
    /// The id of the component, such as `scene.transform`.
    pub component: String,
    /// Whether it is on.
    pub is_enabled: bool,
}

impl Default for EnableComponents {
    fn default() -> Self {
        Self {
            objects: Vec::new(),
            component: String::new(),
            is_enabled: true,
        }
    }
}

impl Action for EnableComponents {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        described(ctx, &self.component)?;
        ctx.objects(&self.objects).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let component = described(ctx, &self.component)?;
        let changes = ctx.objects(&self.objects)?.into_iter();
        let changes = changes.map(|entity| EnableComponent {
            entity,
            component: component.id.to_owned(),
            enabled: self.is_enabled,
        });
        let label = match self.is_enabled {
            true => "Enable",
            false => "Disable",
        };
        run_all(ctx, label, component, changes.collect());
        Ok(())
    }
}

/// What is known about a component.
///
/// # Arguments
///
/// * `ctx` - Where the components are known.
/// * `id` - The one of the settings.
fn described<'a>(
    ctx: &ActionContext<'a>,
    id: &str,
) -> Result<&'a ComponentDescriptor, ActionError> {
    let found = ctx.world.component(id);
    found.ok_or_else(|| {
        let text = tr_with("There is no component `{id}`", &[("id", &id)]);
        ActionError::new(text)
    })
}

/// A whole value from the fields that were given. The others are those that the object has, or the
/// usual ones.
///
/// If a component has no usual value, the command tells what is wrong.
///
/// # Arguments
///
/// * `ctx` - Where the object is.
/// * `object` - The one to change.
/// * `component` - What to change.
/// * `given` - The fields to change.
///
/// # Errors
///
/// Fails if one of them cannot have its new value.
pub fn completed(
    ctx: &ActionContext,
    object: Entity,
    component: &ComponentDescriptor,
    given: &Value,
) -> Result<Value, ActionError> {
    let before = match ctx.world.value(object, component.id) {
        Some(before) => before.map_err(ActionError::new)?,
        None => (component.default_value)().unwrap_or_default(),
    };
    let looks = ctx.looks.get(component.id);
    let looks = looks.map_or(&[][..], |look| &look.fields);
    let info = (component.type_info)();
    let new = match given {
        Value::Null => before.clone(),
        given => merged(Some(info), &before, given),
    };
    check_changes(ctx.world, info, &before, &new, looks).map_err(ActionError::new)?;
    Ok(new)
}

/// A value where only the fields that were given change, however deep they are. Lists, maps and
/// variants are replaced as a whole.
///
/// # Arguments
///
/// * `info` - The type of the value, if it is known.
/// * `before` - The value as it was.
/// * `given` - The new value, where fields can be missing.
fn merged(info: Option<&'static TypeInfo>, before: &Value, given: &Value) -> Value {
    let (Value::Object(old), Value::Object(new)) = (before, given) else {
        return given.clone();
    };
    match info {
        Some(TypeInfo::Struct(info)) => {
            let mut fields = old.clone();
            for (name, given) in new {
                let info = info.field(name).and_then(NamedField::type_info);
                let before = old.get(name).unwrap_or(&Value::Null);
                fields.insert(name.clone(), merged(info, before, given));
            }
            Value::Object(fields)
        }
        Some(TypeInfo::TupleStruct(info)) if info.field_len() == 1 => {
            let content = info.field_at(0).and_then(UnnamedField::type_info);
            merged(content, before, given)
        }
        Some(TypeInfo::Enum(info)) => match option_content(info) {
            Some(content) => merged(Some(content), before, given),
            None => given.clone(),
        },
        _ => given.clone(),
    }
}

/// What an option can have, which is saved without the name of its variant. `None` for any other
/// enum.
///
/// # Arguments
///
/// * `info` - The type of the enum.
fn option_content(info: &'static EnumInfo) -> Option<&'static TypeInfo> {
    let is_option = info.type_path_table().module_path() == Some("core::option");
    match info.variant("Some").filter(|_| is_option)? {
        VariantInfo::Tuple(some) => some.field_at(0)?.type_info(),
        _ => None,
    }
}

/// The command for one object.
///
/// # Arguments
///
/// * `object` - The one to change.
/// * `component` - What to change.
/// * `value` - The whole new value.
fn set(object: Entity, component: &ComponentDescriptor, value: Value) -> SetComponent {
    SetComponent {
        entity: object,
        component: component.id.to_owned(),
        value,
    }
}

/// Makes the same change to several objects. The user sees it as one. Without any object, there is
/// nothing to undo.
///
/// # Arguments
///
/// * `ctx` - What runs it.
/// * `label` - What it does to the component, for the list of changes.
/// * `component` - The one that changes.
/// * `changes` - One for each object.
fn run_all<C: Command + 'static>(
    ctx: &mut ActionContext,
    label: &'static str,
    component: &ComponentDescriptor,
    changes: Vec<C>,
) {
    if changes.is_empty() {
        return;
    }
    let label = format!("{} {}", tr(label), ctx.looks.title(component));
    ctx.commands.run(label, Batch::of(changes));
}
