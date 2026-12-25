use engine_api::ecs::{ComponentDescriptor, Resource, Value};

/// The values of a component, copied to give them to another entity. It is in the session.
#[derive(Resource)]
#[resource(id = "inspector.copied")]
pub struct Copied {
    component: &'static str,
    version: u32,
    value: Value,
}

impl Copied {
    /// Keeps the values of a component.
    ///
    /// # Arguments
    ///
    /// * `component` - The component they come from.
    /// * `value` - Its values, as they are saved.
    pub fn new(component: &ComponentDescriptor, value: Value) -> Self {
        Self {
            component: component.id,
            version: component.version,
            value,
        }
    }

    /// The values, if they can go to a component. `None` if they come from another one,
    /// or from what it was before a reload.
    ///
    /// # Arguments
    ///
    /// * `component` - The component that would get them.
    pub fn value_for(&self, component: &ComponentDescriptor) -> Option<&Value> {
        let is_same = self.component == component.id && self.version == component.version;
        is_same.then_some(&self.value)
    }
}
