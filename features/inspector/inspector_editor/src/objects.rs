use editor_api::WorldView;
use editor_api::egui::Ui;
use editor_api::ui_kit::{choice, tr};
use engine_api::ecs::{Entity, Value};
use scene_types::{GlobalTransform, Name};
use std::cell::OnceCell;
use std::collections::HashMap;

/// More would be slow to list at each frame, and nobody would find theirs.
const MAX_OBJECTS: usize = 1000;

/// The objects that a field can refer to, only looked for when there is such a field.
pub struct ObjectChoices<'a> {
    world: WorldView<'a>,
    objects: OnceCell<Vec<Object>>,
}

struct Object {
    name: String,
    /// The entity, as a component is saved.
    value: Value,
}

impl<'a> ObjectChoices<'a> {
    /// The objects of a scene, which are only read once they are needed.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    pub fn new(world: WorldView<'a>) -> Self {
        Self {
            world,
            objects: OnceCell::new(),
        }
    }

    /// The first object that can be chosen, as it is saved. `None` if there is none.
    pub fn first(&self) -> Option<Value> {
        let objects = self.objects.get_or_init(|| read(self.world));
        objects.first().map(|object| object.value.clone())
    }

    /// A list to choose an object. Returns the new one, as it is saved.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `label` - The name of the field, for the user.
    /// * `value` - The current object, as it is saved. `None` for several ones.
    /// * `optional` - Whether the user can choose none.
    pub fn field(
        &self,
        ui: &mut Ui,
        label: &str,
        value: Option<&Value>,
        optional: bool,
    ) -> Option<Value> {
        let nothing = optional.then_some((tr("None"), &Value::Null));
        let objects = self.objects.get_or_init(|| read(self.world)).iter();
        let objects = objects.map(|object| (&*object.name, &object.value));
        let all: Vec<_> = nothing.into_iter().chain(objects).collect();
        let names: Vec<_> = all.iter().map(|(name, _)| *name).collect();
        let current = value.map(|value| {
            let known = all.iter().find(|(_, known)| *known == value);
            let known = known.map(|(name, _)| (*name).to_owned());
            let known = known.or_else(|| name_beyond(self.world, value));
            known.unwrap_or_else(|| tr("An object that is gone").to_owned())
        });
        let chosen = choice(ui, label, current.as_deref(), &names)?;
        Some(all[chosen].1.clone())
    }
}

/// The name of an object that is not in the list. `None` if it is gone.
///
/// # Arguments
///
/// * `world` - Where to look for it.
/// * `value` - The entity, as a component is saved.
fn name_beyond(world: WorldView, value: &Value) -> Option<String> {
    let entity: Entity = serde_json::from_value(value.clone()).ok()?;
    Some(world.get::<Name>(entity)?.0.clone())
}

/// The objects that have a name and a place, in alphabetical order. Those with the same name get a
/// number. If there are too many, some are left out.
///
/// # Arguments
///
/// * `world` - The scene.
fn read(world: WorldView) -> Vec<Object> {
    let objects = world.query::<(Entity, &Name, &GlobalTransform)>();
    let objects = objects.iter().take(MAX_OBJECTS);
    let objects = objects.filter_map(|(entity, name, _)| {
        let name = name.0.clone();
        let value = serde_json::to_value(entity).ok()?;
        Some(Object { name, value })
    });
    let mut objects: Vec<_> = objects.collect();
    objects.sort_by(|a, b| a.name.cmp(&b.name));
    let mut counts = HashMap::new();
    for object in &mut objects {
        let count = counts.entry(object.name.clone()).or_insert(0);
        *count += 1;
        if *count > 1 {
            object.name = format!("{} ({count})", object.name);
        }
    }
    objects
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_api::ecs::World;

    #[test]
    fn objects_with_the_same_name_can_be_told_apart() {
        let mut world = World::new();
        for name in ["Lamp", "Crate", "Lamp", "Lamp"] {
            let name = Name(name.to_owned());
            world.spawn((name, GlobalTransform::default())).unwrap();
        }
        let objects = read(WorldView::new(&world));
        let names: Vec<_> = objects.iter().map(|object| &*object.name).collect();
        assert_eq!(names, ["Crate", "Lamp", "Lamp (2)", "Lamp (3)"]);
    }

    #[test]
    fn an_object_beyond_the_list_still_has_its_name() {
        let mut world = World::new();
        let mut last = None;
        for number in 0..=MAX_OBJECTS {
            let name = Name(format!("Object {number}"));
            last = Some(world.spawn((name, GlobalTransform::default())).unwrap());
        }
        let value = serde_json::to_value(last.unwrap()).unwrap();
        let view = WorldView::new(&world);
        assert_eq!(name_beyond(view, &value).unwrap(), "Object 1000");
        world.despawn(last.unwrap());
        assert_eq!(name_beyond(WorldView::new(&world), &value), None);
    }
}
