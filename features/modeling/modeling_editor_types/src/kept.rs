use engine_api::ecs::{Resource, Value};
use std::collections::HashMap;

/// Settings that go from an operation to the next one, by the name of their field: how far
/// from the selection vertices move, for instance. It is in the session.
///
/// See [`OperationLook::keep`](crate::OperationLook::keep).
#[derive(Resource, Clone, Debug, Default)]
#[resource(id = "modeling.kept_settings")]
pub struct KeptSettings(pub HashMap<String, Value>);

impl KeptSettings {
    /// Starts an operation with what was kept from the others.
    ///
    /// # Arguments
    ///
    /// * `settings` - The settings of the operation.
    /// * `names` - Those to share with the other operations.
    pub fn fill(&self, settings: &mut Value, names: &[&'static str]) {
        for name in names {
            if let (Some(kept), Some(field)) = (self.0.get(*name), settings.get_mut(*name)) {
                field.clone_from(kept);
            }
        }
    }

    /// Remembers what the user chose. For the panels: what an AI chooses is not for the user.
    ///
    /// # Arguments
    ///
    /// * `settings` - Those of the operation.
    /// * `names` - The fields to remember.
    pub fn keep(&mut self, settings: &Value, names: &[&'static str]) {
        for name in names {
            if let Some(field) = settings.get(*name) {
                self.0.insert((*name).to_owned(), field.clone());
            }
        }
    }
}
