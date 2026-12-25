use crate::component::Value;
use serde_json::Map;

type Fields = Map<String, Value>;

/// Difference between an entity and the prefab it follows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// The prefab does not have this component.
    Added,
    /// Only the prefab has this component.
    Removed,
    /// Only one of both is enabled.
    Enabled,
    /// Path of a field, such as `color.red`. Empty if the component is a single
    /// value.
    Field(String),
}

/// Follows the change from `old` to `new`, except for the fields that `current`
/// already changed on its own.
///
/// # Arguments
///
/// * `old` - Value of the prefab before.
/// * `new` - Value of the prefab now.
/// * `current` - Value of the instance.
pub fn merge(old: &Value, new: &Value, current: &Value) -> Value {
    if current == old {
        return new.clone();
    }
    match (fields(old, current), fields(old, new)) {
        (Some((old, current)), Some((_, new))) => {
            let merged = current.iter().map(|(name, current)| {
                let value = merge(&old[name], &new[name], current);
                (name.clone(), value)
            });
            Value::Object(merged.collect())
        }
        _ => current.clone(),
    }
}

/// Paths of the fields that differ.
///
/// # Arguments
///
/// * `old` - Value of the prefab before.
/// * `current` - Value of the instance.
pub fn changed_fields(old: &Value, current: &Value) -> Vec<String> {
    let mut found = Vec::new();
    find_changes(old, current, "", &mut found);
    found
}

/// Lists the paths of the fields that differ, below a path.
///
/// # Arguments
///
/// * `old` - Value of the prefab before.
/// * `current` - Value of the instance.
/// * `path` - Path of the values, empty for a whole component.
/// * `found` - Receives the paths.
fn find_changes(old: &Value, current: &Value, path: &str, found: &mut Vec<String>) {
    if old == current {
        return;
    }
    let Some((old, current)) = fields(old, current) else {
        return found.push(path.to_owned());
    };
    for (name, current) in current {
        let separator = if path.is_empty() { "" } else { "." };
        find_changes(
            &old[name],
            current,
            &format!("{path}{separator}{name}"),
            found,
        );
    }
}

/// Fields of both values, if they can be compared one by one. This is not the case
/// of lists, of maps with other keys or of two variants of an enum: an entry has no
/// identity there, so they are compared as a whole.
///
/// # Arguments
///
/// * `a` - One of the values.
/// * `b` - The other one.
fn fields<'a>(a: &'a Value, b: &'a Value) -> Option<(&'a Fields, &'a Fields)> {
    let (a, b) = (a.as_object()?, b.as_object()?);
    a.keys().eq(b.keys()).then_some((a, b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn fields_changed_by_hand_are_kept() {
        let old = json!({ "range": 1, "color": { "red": 0, "green": 0 } });
        let new = json!({ "range": 2, "color": { "red": 5, "green": 5 } });
        let current = json!({ "range": 1, "color": { "red": 9, "green": 0 } });
        let merged = json!({ "range": 2, "color": { "red": 9, "green": 5 } });
        assert_eq!(merge(&old, &new, &current), merged);
        assert_eq!(changed_fields(&old, &current), ["color.red"]);
    }

    #[test]
    fn lists_and_variants_are_never_mixed() {
        let cone = json!({ "Cone": { "angle": 1 } });
        let sphere = json!({ "Sphere": { "radius": 1 } });
        let wide = json!({ "Cone": { "angle": 2 } });
        assert_eq!(merge(&cone, &sphere, &wide), wide);
        assert_eq!(merge(&cone, &sphere, &cone), sphere);
        assert_eq!(
            merge(&json!([1, 2]), &json!([1, 3]), &json!([4, 2])),
            json!([4, 2])
        );
        assert_eq!(changed_fields(&json!(1), &json!(2)), [""]);
    }
}
