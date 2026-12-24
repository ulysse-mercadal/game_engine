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
    pub fn new(component: &ComponentDescriptor, value: Value) -> Self {
        Self {
            component: component.id,
            version: component.version,
            value,
        }
    }

    /// `None` if it comes from another component, or from what it was before a reload.
    pub fn value_for(&self, component: &ComponentDescriptor) -> Option<&Value> {
        let is_same = self.component == component.id && self.version == component.version;
        is_same.then_some(&self.value)
    }
}
