use engine_api::ecs::{Resource, Value};
use std::collections::HashMap;

/// What the user chose for the operations of the tools, in place of the usual settings. It is in the session,
/// and the panel of the tool that the user holds changes it.
#[derive(Resource, Clone, Debug, Default)]
#[resource(id = "modeling.tool_choices")]
pub struct ToolChoices {
    settings: HashMap<&'static str, Vec<(&'static str, Value)>>,
    ways: HashMap<&'static str, &'static str>,
}

impl ToolChoices {
    /// The settings that the user chose for a tool, with their names in the code.
    ///
    /// # Arguments
    ///
    /// * `tool` - The id of the tool, the one of the operation for a shape that is drawn, or the
    ///   [way](Self::way) to use the tool.
    pub fn of(&self, tool: &str) -> &[(&'static str, Value)] {
        self.settings.get(tool).map_or(&[], Vec::as_slice)
    }

    /// Whether the user turned a setting on.
    ///
    /// # Arguments
    ///
    /// * `tool` - The same as for [`of`](Self::of).
    /// * `name` - The name of the setting, in the code.
    pub fn is_on(&self, tool: &str, name: &str) -> bool {
        let mut chosen = self.of(tool).iter();
        chosen.any(|(known, value)| *known == name && *value == Value::Bool(true))
    }

    /// Keeps a setting for the next times that the tool is used.
    ///
    /// # Arguments
    ///
    /// * `tool` - The same as for [`of`](Self::of).
    /// * `name` - The name of the setting, in the code.
    /// * `value` - What the user chose.
    pub fn choose(&mut self, tool: &'static str, name: &'static str, value: impl Into<Value>) {
        let chosen = self.settings.entry(tool).or_default();
        chosen.retain(|(known, _)| *known != name);
        chosen.push((name, value.into()));
    }

    /// How the user chose to use a tool: the label of an entry that is a
    /// [way](crate::OperationEntry::way_of) to do it. `None` for the usual one.
    ///
    /// # Arguments
    ///
    /// * `tool` - The id of the tool.
    pub fn way(&self, tool: &str) -> Option<&'static str> {
        self.ways.get(tool).copied()
    }

    /// Keeps how to use a tool for the next times.
    ///
    /// # Arguments
    ///
    /// * `tool` - The id of the tool.
    /// * `way` - The label of the entry.
    pub fn choose_way(&mut self, tool: &'static str, way: &'static str) {
        self.ways.insert(tool, way);
    }

    /// Puts what the user chose in the settings of an operation. The others stay as they are.
    ///
    /// # Arguments
    ///
    /// * `tool` - The same as for [`of`](Self::of).
    /// * `settings` - The settings.
    pub fn fill(&self, tool: &str, settings: &mut Value) {
        let Some(settings) = settings.as_object_mut() else {
            return;
        };
        for (name, value) in self.of(tool) {
            settings.insert((*name).to_owned(), value.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_tool_keeps_the_last_choice_for_each_setting() {
        let mut choices = ToolChoices::default();
        choices.choose("knife", "cuts_through", true);
        choices.choose("knife", "steps", 3);
        choices.choose("knife", "steps", 4);
        let mut settings = json!({ "steps": 1, "size": 2 });
        choices.fill("knife", &mut settings);
        assert_eq!(
            settings,
            json!({ "steps": 4, "size": 2, "cuts_through": true })
        );
        assert!(choices.is_on("knife", "cuts_through"));
        assert!(!choices.is_on("spin", "cuts_through"));
    }
}
