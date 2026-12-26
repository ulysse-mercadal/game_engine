use editor_api::FieldLook;
use editor_api::egui::Key;
use editor_api::ui_kit::{KeyHelp, KeyPart};
use engine_api::ecs::Value;

/// A key that changes a setting of an operation while the mouse moves: it turns it on or off, or goes to the next
/// choice of a list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Switch {
    /// The key, with what the user reads beside it in the help of the tool.
    pub help: KeyHelp,
    /// The name of the setting, in the code.
    pub setting: &'static str,
}

impl Switch {
    /// A key for a setting.
    ///
    /// # Arguments
    ///
    /// * `keys` - The key, alone.
    /// * `setting` - The name of the setting, in the code.
    /// * `effect` - What it does, in a few words, in English.
    pub const fn new(
        keys: &'static [KeyPart; 1],
        setting: &'static str,
        effect: &'static str,
    ) -> Self {
        Self {
            help: KeyHelp { keys, effect },
            setting,
        }
    }

    /// The key to press.
    pub fn key(&self) -> Option<Key> {
        self.help.keys.iter().find_map(|part| match part {
            KeyPart::Key(key) => Some(*key),
            _ => None,
        })
    }

    /// Changes the setting. Nothing happens if the operation has no such one.
    ///
    /// # Arguments
    ///
    /// * `settings` - The settings of the operation.
    /// * `fields` - How they are shown, which has the choices of the lists.
    pub fn turn(&self, settings: &mut Value, fields: &[FieldLook]) {
        let Some(value) = settings.get_mut(self.setting) else {
            return;
        };
        if let Value::Bool(is_on) = value {
            *is_on = !*is_on;
            return;
        }
        let field = fields.iter().find(|field| field.name == self.setting);
        let names = field.map_or(&[][..], |field| field.variants);
        let now = names.iter().position(|(name, _)| value == name);
        if let Some(now) = now {
            *value = names[(now + 1) % names.len()].0.into();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_key_goes_through_what_a_setting_can_be() {
        let key = &[KeyPart::Key(Key::M)];
        let fields = [FieldLook::new("kind", "Kind").variants(&[("One", "1"), ("Two", "2")])];
        let mut settings = json!({ "kind": "One", "is_on": false });
        let mut press = |setting| {
            Switch::new(key, setting, "").turn(&mut settings, &fields);
            settings.get(setting).cloned()
        };
        assert_eq!(press("kind"), Some(json!("Two")));
        assert_eq!(press("kind"), Some(json!("One")));
        assert_eq!(press("is_on"), Some(json!(true)));
        assert_eq!(press("other"), None);
        assert_eq!(Switch::new(key, "kind", "").key(), Some(Key::M));
    }
}
