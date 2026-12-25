use editor_api::WorldView;
use editor_api::egui::Ui;
use editor_api::ui_kit::{choice, tr};
use engine_api::ecs::{Entity, Value};
use scene_types::{GlobalTransform, Name};
use std::cell::OnceCell;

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
            known.map_or(tr("An object that is gone"), |(name, _)| name)
        });
        let chosen = choice(ui, label, current, &names)?;
        Some(all[chosen].1.clone())
    }
}

/// The objects that have a name and a place, in alphabetical order. There can be too
/// many of them: the rest is left out.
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
    objects
}
