use asset_editor_types::FileChoices;
use editor_api::egui::Ui;
use editor_api::{ComponentLook, FieldKind, FieldLook, PanelContext};
use engine_api::ecs::Value;

/// Reads what the fields for files need. Reads nothing for a component that has no such field.
///
/// # Arguments
///
/// * `ui` - Any part of the window.
/// * `ctx` - What the panel can read and change.
/// * `look` - How the component is shown.
/// * `value` - The value of the component.
pub fn file_choices(
    ui: &Ui,
    ctx: &mut PanelContext,
    look: Option<&ComponentLook>,
    value: &Value,
) -> FileChoices {
    match look.is_some_and(|look| look.fields.iter().any(is_file)) {
        true => FileChoices::read(ui, ctx, texts(value)),
        false => FileChoices::default(),
    }
}

/// Every text inside a value.
///
/// # Arguments
///
/// * `value` - The value.
fn texts(value: &Value) -> Box<dyn Iterator<Item = &str> + '_> {
    match value {
        Value::String(text) => Box::new(std::iter::once(&**text)),
        Value::Array(items) => Box::new(items.iter().flat_map(texts)),
        Value::Object(fields) => Box::new(fields.values().flat_map(texts)),
        _ => Box::new(std::iter::empty()),
    }
}

/// Whether a field refers to a file, or has a part that does.
///
/// # Arguments
///
/// * `look` - How the field is shown.
fn is_file(look: &FieldLook) -> bool {
    matches!(look.kind, FieldKind::File(_)) || look.fields.iter().any(is_file)
}
