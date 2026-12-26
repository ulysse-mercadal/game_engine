use crate::ready::{START_OF_HASH, mixed};
use engine_api::ecs::Resource;
use std::collections::BTreeMap;
use std::sync::Arc;

/// What is in a file, or why it cannot be read.
#[derive(Clone, Debug)]
pub struct FileContent {
    content: Arc<Result<Vec<u8>, String>>,
    /// Two files with something else in them do not have the same one.
    key: u64,
}

impl FileContent {
    /// What was read. Long for a large file.
    ///
    /// # Arguments
    ///
    /// * `content` - What is in the file, or why it cannot be read.
    pub fn new(content: Result<Vec<u8>, String>) -> Self {
        let key = content
            .as_ref()
            .map_or(0, |bytes| mixed(START_OF_HASH, bytes));
        Self {
            content: Arc::new(content),
            key,
        }
    }

    /// What is in the file.
    ///
    /// # Errors
    ///
    /// Fails if it cannot be read, with the reason.
    pub fn bytes(&self) -> Result<&[u8], &str> {
        let content = self.content.as_ref().as_ref();
        content.map(Vec::as_slice).map_err(String::as_str)
    }

    /// The number that says what is in the file.
    pub(crate) fn key(&self) -> u64 {
        self.key
    }

    /// Whether both were read at the same time.
    ///
    /// # Arguments
    ///
    /// * `other` - The one to compare with.
    pub(crate) fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.content, &other.content)
    }
}

impl PartialEq for FileContent {
    /// Does not look at all the bytes, for large files.
    fn eq(&self, other: &Self) -> bool {
        match (self.bytes(), other.bytes()) {
            (Ok(one), Ok(two)) => one.len() == two.len() && self.key == other.key,
            (Err(one), Err(two)) => one == two,
            _ => false,
        }
    }
}

/// The files that modifiers use, by path. See [`Modifier::files`](crate::Modifier::files).
#[derive(Resource, Debug, Default)]
#[resource(id = "modeling.modifier_files")]
pub struct ModifierFiles(pub BTreeMap<String, FileContent>);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zeros_at_the_start_of_a_file_change_its_key() {
        let keys = [0, 1, 2].map(|zeros| FileContent::new(Ok(vec![0; zeros])).key());
        assert_ne!(keys[0], keys[1]);
        assert_ne!(keys[1], keys[2]);
    }
}
