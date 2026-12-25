use std::fmt::Display;

/// Why a node cannot work, in words that the author of the pipeline understands.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct RenderError(String);

impl RenderError {
    /// Creates an error from its text.
    ///
    /// # Arguments
    ///
    /// * `message` - What is wrong, and what to do about it if possible.
    pub fn new(message: impl Display) -> Self {
        Self(message.to_string())
    }
}

impl From<serde_json::Error> for RenderError {
    fn from(error: serde_json::Error) -> Self {
        Self::new(error)
    }
}
