use crate::{Value, ValueSource};
use serde::de::{Error, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::str::FromStr;

/// Version of the pipeline files written by this engine.
pub const PIPELINE_VERSION: u32 = 1;

const PREVIOUS: &str = "@previous";

/// In an overlay, the node that stands for the image below. See [`Pipeline::add_overlay`].
const BELOW: &str = "below";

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
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parameters: BTreeMap<String, Value>,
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
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub inputs: BTreeMap<String, Link>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, ValueSource>,
    /// Parameter that turns the node on and off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    /// For each output, the input that replaces it when the node is off.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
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
    /// Links to what a node writes in this frame.
    ///
    /// # Arguments
    ///
    /// * `node` - Name of the node.
    /// * `output` - Name of its output.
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
    /// Reads a pipeline file.
    ///
    /// The version is read before the rest, because a newer file may not even have the
    /// same fields.
    ///
    /// # Arguments
    ///
    /// * `text` - Content of a pipeline file.
    ///
    /// # Errors
    ///
    /// Fails if the text is not a pipeline, or if it is in another version.
    pub fn from_text(text: &str) -> Result<Self, PipelineError> {
        #[derive(Deserialize)]
        struct Versioned {
            version: u32,
        }
        let Versioned { version } = serde_json::from_str(text)?;
        if version != PIPELINE_VERSION {
            return Err(PipelineError::Version(version));
        }
        serde_json::from_str::<UniqueKeys>(text)?;
        let pipeline: Self = serde_json::from_str(text)?;
        match pipeline.nodes.keys().find(|name| !is_name(name)) {
            Some(name) => Err(PipelineError::NodeName(name.clone())),
            None => Ok(pipeline),
        }
    }

    /// Draws another pipeline over the image of this one, which its nodes read as
    /// `below.color`. The name of the overlay goes in front of theirs, and of its parameters.
    ///
    /// The nodes must not change that image in place: the one of the previous frame may be
    /// in use.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the overlay, which no other one of this pipeline has.
    /// * `overlay` - The pipeline to draw over this one.
    ///
    /// # Errors
    ///
    /// Fails if the overlay reads anything else than `below.color` from below.
    pub fn add_overlay(&mut self, name: &str, overlay: &Self) -> Result<(), PipelineError> {
        overlay.check_below()?;
        let inside = |other: &str| format!("{name}/{other}");
        let below = self.output.clone();
        let rename = |link: &Link| match link.node == BELOW {
            true => below.clone(),
            false => Link {
                node: inside(&link.node),
                ..link.clone()
            },
        };
        for (parameter, value) in &overlay.parameters {
            self.parameters.insert(inside(parameter), value.clone());
        }
        for (node_name, node) in &overlay.nodes {
            let mut node = node.clone();
            node.inputs
                .values_mut()
                .for_each(|link| *link = rename(link));
            node.when = node.when.as_deref().map(inside);
            for value in node.values.values_mut() {
                if let ValueSource::Parameter { parameter } = value {
                    *parameter = inside(parameter);
                }
            }
            self.nodes.insert(inside(node_name), node);
        }
        self.output = rename(&overlay.output);
        Ok(())
    }

    /// Refuses an overlay that asks for more than the single image below.
    fn check_below(&self) -> Result<(), PipelineError> {
        let inputs = self.nodes.values().flat_map(|node| node.inputs.values());
        let mut links = inputs.chain([&self.output]);
        let expected = Link::new(BELOW, "color");
        match links.find(|link| link.node == BELOW && **link != expected) {
            Some(link) => Err(PipelineError::Below(link.clone())),
            None => Ok(()),
        }
    }

    /// Always gives the same text for the same pipeline, so that differences are
    /// easy to read.
    ///
    /// # Errors
    ///
    /// Fails if a setting cannot be written as JSON.
    pub fn to_text(&self) -> Result<String, PipelineError> {
        Ok(serde_json::to_string_pretty(self)? + "\n")
    }
}

/// Reads anything, and refuses an object with the same key twice. Otherwise, a node
/// copied without changing its name would silently replace the first one.
struct UniqueKeys;

impl<'de> Deserialize<'de> for UniqueKeys {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(Self)
    }
}

impl<'de> Visitor<'de> for UniqueKeys {
    type Value = Self;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a value")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<Self, A::Error> {
        let mut keys = HashSet::new();
        while let Some(key) = entries.next_key::<String>()? {
            if keys.contains(&key) {
                return Err(A::Error::custom(format!("`{key}` is there twice")));
            }
            keys.insert(key);
            entries.next_value::<Self>()?;
        }
        Ok(self)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Self, A::Error> {
        while items.next_element::<Self>()?.is_some() {}
        Ok(self)
    }

    fn visit_bool<E>(self, _: bool) -> Result<Self, E> {
        Ok(self)
    }

    fn visit_i64<E>(self, _: i64) -> Result<Self, E> {
        Ok(self)
    }

    fn visit_u64<E>(self, _: u64) -> Result<Self, E> {
        Ok(self)
    }

    fn visit_f64<E>(self, _: f64) -> Result<Self, E> {
        Ok(self)
    }

    fn visit_str<E>(self, _: &str) -> Result<Self, E> {
        Ok(self)
    }

    fn visit_unit<E>(self) -> Result<Self, E> {
        Ok(self)
    }
}

/// Whether a node or an output can have this name. Names are part of links, so they
/// cannot contain their separators.
///
/// # Arguments
///
/// * `name` - The name to check.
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
    #[error("an overlay only gets `{BELOW}.color` from below, not `{0}`")]
    Below(Link),
    #[error(transparent)]
    Syntax(#[from] serde_json::Error),
}
