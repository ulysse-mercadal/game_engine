use crate::{Value, ValueSource};
use serde::de::{Error, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::marker::PhantomData;
use std::str::FromStr;

/// Version of the pipeline files written by this engine.
pub const PIPELINE_VERSION: u32 = 1;

const PREVIOUS: &str = "@previous";

/// Graph that draws a frame, saved as text.
///
/// ```
/// let pipeline = render_api::Pipeline::from_text(r#"{
///     "version": 1,
///     "parameters": { "exposure": 1.0 },
///     "nodes": {
///         "scene": { "kind": "scene.opaque" },
///         "tonemap": {
///             "kind": "shader.fullscreen",
///             "settings": { "shader": "tonemap.wgsl" },
///             "inputs": { "source": "scene.color" },
///             "values": { "exposure": { "parameter": "exposure" } }
///         }
///     },
///     "output": "tonemap.color"
/// }"#);
/// assert!(pipeline.is_ok());
/// ```
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pipeline {
    pub version: u32,
    /// Values that the game or the editor can change while the pipeline runs.
    #[serde(
        default,
        deserialize_with = "unique_keys",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub parameters: BTreeMap<String, Value>,
    #[serde(deserialize_with = "unique_keys")]
    pub nodes: BTreeMap<String, PipelineNode>,
    /// The texture shown on screen.
    pub output: Link,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PipelineNode {
    /// Id of a [`NodeKind`](crate::NodeKind).
    pub kind: String,
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    pub settings: serde_json::Value,
    /// Tried in order when the GPU cannot run the node.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fallbacks: Vec<Variant>,
    /// What each input reads.
    #[serde(
        default,
        deserialize_with = "unique_keys",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub inputs: BTreeMap<String, Link>,
    #[serde(
        default,
        deserialize_with = "unique_keys",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub values: BTreeMap<String, ValueSource>,
    /// Parameter that turns the node on and off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    /// For each output, the input that replaces it when the node is off.
    #[serde(
        default,
        deserialize_with = "unique_keys",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub bypass: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat: Option<Repeat>,
}

/// Another way to do the work of a node, with the same ports.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Variant {
    pub kind: String,
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    pub settings: serde_json::Value,
}

/// Runs a node several times in a frame. Each time, `input` reads what `output`
/// was the time before.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Repeat {
    pub times: u32,
    pub output: String,
    pub input: String,
}

/// An output of a node, written `node.output`, or `node.output@previous` to read
/// what it was during the previous frame.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Link {
    pub node: String,
    pub output: String,
    pub previous: bool,
}

impl Link {
    pub fn new(node: impl Into<String>, output: impl Into<String>) -> Self {
        Self {
            node: node.into(),
            output: output.into(),
            previous: false,
        }
    }
}

impl FromStr for Link {
    type Err = PipelineError;

    fn from_str(text: &str) -> Result<Self, PipelineError> {
        let path = text.strip_suffix(PREVIOUS);
        let previous = path.is_some();
        match path.unwrap_or(text).split_once('.') {
            Some((node, output)) if is_name(node) && is_name(output) => Ok(Self {
                previous,
                ..Self::new(node, output)
            }),
            _ => Err(PipelineError::Link(text.to_owned())),
        }
    }
}

impl TryFrom<String> for Link {
    type Error = PipelineError;

    fn try_from(text: String) -> Result<Self, PipelineError> {
        text.parse()
    }
}

impl From<Link> for String {
    fn from(link: Link) -> Self {
        link.to_string()
    }
}

impl fmt::Display for Link {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let suffix = if self.previous { PREVIOUS } else { "" };
        write!(f, "{}.{}{suffix}", self.node, self.output)
    }
}

impl Pipeline {
    pub fn from_text(text: &str) -> Result<Self, PipelineError> {
        #[derive(Deserialize)]
        struct Versioned {
            version: u32,
        }
        // Read first, because a newer file may not even have the same fields.
        let Versioned { version } = serde_json::from_str(text)?;
        if version != PIPELINE_VERSION {
            return Err(PipelineError::Version(version));
        }
        let pipeline: Self = serde_json::from_str(text)?;
        match pipeline.nodes.keys().find(|name| !is_name(name)) {
            Some(name) => Err(PipelineError::NodeName(name.clone())),
            None => Ok(pipeline),
        }
    }

    /// Always gives the same text for the same pipeline, so that differences are
    /// easy to read.
    pub fn to_text(&self) -> Result<String, PipelineError> {
        Ok(serde_json::to_string_pretty(self)? + "\n")
    }
}

/// Reads a map and refuses to see the same key twice. Otherwise, a node copied
/// without changing its name would silently replace the first one.
fn unique_keys<'de, D, T>(deserializer: D) -> Result<BTreeMap<String, T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct UniqueKeys<T>(PhantomData<T>);

    impl<'de, T: Deserialize<'de>> Visitor<'de> for UniqueKeys<T> {
        type Value = BTreeMap<String, T>;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a map")
        }

        fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<Self::Value, A::Error> {
            let mut map = BTreeMap::new();
            while let Some((key, value)) = entries.next_entry::<String, T>()? {
                if map.contains_key(&key) {
                    return Err(A::Error::custom(format!("`{key}` is there twice")));
                }
                map.insert(key, value);
            }
            Ok(map)
        }
    }

    deserializer.deserialize_map(UniqueKeys(PhantomData))
}

/// Names are part of links, so they cannot contain their separators.
fn is_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(['.', '@'])
}

/// Why a pipeline file cannot be read.
#[derive(Debug, thiserror::Error)]
pub enum PipelineError {
    #[error("the pipeline is in version {0}, this engine reads version {PIPELINE_VERSION}")]
    Version(u32),
    #[error("`{0}` is not a link, expected `node.output` or `node.output@previous`")]
    Link(String),
    #[error("a node cannot be named `{0}`")]
    NodeName(String),
    #[error(transparent)]
    Syntax(#[from] serde_json::Error),
}
