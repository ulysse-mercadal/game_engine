use engine_api::ResourceMap;
use engine_api::ecs::Value;
use modeling_editor_types::KeptSettings;

/// A setting that the operations share, as the next one starts with it. `None` before the user changes it.
///
/// # Arguments
///
/// * `session` - What the editor remembers.
/// * `name` - The name of the setting.
pub fn kept<'a>(session: &'a mut ResourceMap, name: &str) -> Option<&'a Value> {
    session.get_or_default::<KeptSettings>().0.get(name)
}

/// Keeps a setting for the next operations.
///
/// # Arguments
///
/// * `session` - What the editor remembers.
/// * `name` - The name of the setting.
/// * `value` - Its value.
pub fn keep(session: &mut ResourceMap, name: &str, value: impl Into<Value>) {
    let kept = session.get_or_default::<KeptSettings>();
    kept.0.insert(name.to_owned(), value.into());
}
