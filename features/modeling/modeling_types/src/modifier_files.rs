use engine_api::ecs::Resource;
use std::collections::BTreeMap;
use std::sync::Arc;

/// What is in a file, or why it cannot be read.
pub type FileContent = Arc<Result<Vec<u8>, String>>;

/// The files that modifiers use, by path. See [`Modifier::files`](crate::Modifier::files).
#[derive(Resource, Debug, Default)]
#[resource(id = "modeling.modifier_files")]
pub struct ModifierFiles(pub BTreeMap<String, FileContent>);
