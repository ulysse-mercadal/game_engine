use render_api::{Link, Value};
use std::fmt;

/// What is wrong with a pipeline, and where, so that the editor can show it on the
/// node itself.
#[derive(Clone, Debug, PartialEq)]
pub struct GraphError {
    /// `None` if the whole pipeline is concerned.
    pub node: Option<String>,
    pub problem: Problem,
}

impl GraphError {
    /// Reports a problem of one node.
    ///
    /// # Arguments
    ///
    /// * `node` - Name of the node in the pipeline.
    /// * `problem` - What went wrong.
    pub(crate) fn on(node: &str, problem: Problem) -> Self {
        Self {
            node: Some(node.to_owned()),
            problem,
        }
    }

    /// Reports a problem of the pipeline as a whole.
    ///
    /// # Arguments
    ///
    /// * `problem` - What went wrong.
    pub(crate) fn global(problem: Problem) -> Self {
        Self {
            node: None,
            problem,
        }
    }
}

/// Fails if there is any error.
///
/// # Arguments
///
/// * `errors` - What was found so far.
pub(crate) fn none_or(errors: Vec<GraphError>) -> Result<(), Vec<GraphError>> {
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

impl fmt::Display for GraphError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.node {
            Some(node) => write!(f, "node `{node}`: {}", self.problem),
            None => self.problem.fmt(f),
        }
    }
}

impl std::error::Error for GraphError {}

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum Problem {
    #[error("no plugin provides the kind `{0}`")]
    UnknownKind(String),
    #[error("the kind `{kind}` is provided by several plugins: {}", plugins.join(", "))]
    AmbiguousKind { kind: String, plugins: Vec<String> },
    #[error("`{kind}` cannot be created: {message}")]
    Creation { kind: String, message: String },
    #[error("the GPU does not support {0}")]
    Unsupported(String),
    #[error("there is no input named `{0}`")]
    UnknownInput(String),
    #[error("there is no output named `{0}`")]
    UnknownOutput(String),
    #[error("there is no value named `{0}`")]
    UnknownValue(String),
    #[error("there is no parameter named `{0}`")]
    UnknownParameter(String),
    #[error("`{0}` does not exist")]
    UnknownLink(Link),
    #[error("no plugin provides `{0}`, which it needs from the scene")]
    MissingSceneData(&'static str),
    #[error("`{0}` comes from a plugin built against another version of it")]
    OutdatedSceneData(&'static str),
    #[error("several plugins provide `{data}`: {}", .plugins.join(", "))]
    AmbiguousSceneData {
        data: &'static str,
        plugins: Vec<String>,
    },
    #[error("nothing is linked to the input `{0}`")]
    MissingInput(String),
    #[error("the input `{input}` reads `{link}`, whose node is off and nothing replaces it")]
    SourceOff { input: String, link: Link },
    #[error("the value `{name}` cannot be {value:?}")]
    WrongValue { name: String, value: Value },
    #[error("the parameter `{0}` turns a node on and off, so it must be true or false")]
    NotASwitch(String),
    #[error("a node runs between 1 and {max} times, not {times}", max = crate::graph::MAX_REPEAT)]
    WrongRepeat { times: u32 },
    #[error("`{output}` cannot replace `{input}`, they do not have the same type")]
    WrongType { input: String, output: String },
    #[error("these nodes wait for each other: {}", .0.join(", "))]
    Cycle(Vec<String>),
    #[error("`{output}` is changed in place by `{by}`, so it cannot be used after that")]
    ReadAfterUpdate { output: Link, by: String },
    #[error("the input `{0}` comes from the previous frame, it cannot be changed in place")]
    UpdatesPrevious(String),
    #[error("`{output}` follows the input `{input}`, which is not a texture of this frame")]
    NothingToFollow { output: String, input: String },
    #[error("`{0}` would have to be kept for two frames, only one is possible")]
    TooOld(Link),
    #[error("its plugin describes it wrongly: {0}")]
    WrongDescription(String),
    #[error("the output of the pipeline must be a color texture")]
    WrongFinalOutput,
    #[error("`{output}` would be {width}x{height}, the GPU accepts up to {max}")]
    TextureTooLarge {
        output: String,
        width: u32,
        height: u32,
        max: u32,
    },
    #[error("`{output}` cannot be a buffer of {size} bytes")]
    WrongBufferSize { output: String, size: u64 },
    #[error("the GPU cannot write `{output}` as {format:?}")]
    UnsupportedFormat {
        output: String,
        format: render_api::wgpu::TextureFormat,
    },
    #[error("{0}")]
    Failed(String),
}
