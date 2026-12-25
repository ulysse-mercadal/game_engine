//! Unrolls the nodes into passes: what is off disappears, what is repeated is
//! copied, and links lead to passes instead of names.

use super::link;
use super::plan::StepId;
use crate::error::{GraphError, Problem};
use render_api::{InputPort, Link, NodeDesc, Pipeline, Value};
use std::collections::BTreeMap;

pub struct Passes<'a> {
    pub all: Vec<Pass<'a>>,
    pub output: Source,
}

pub struct Pass<'a> {
    pub id: StepId,
    pub desc: &'a NodeDesc,
    /// One for each input of the description. `None` if nothing is linked.
    pub inputs: Vec<Option<Source>>,
    /// Links that lead nowhere. They only matter if the pass is used.
    pub problems: Vec<Problem>,
}

/// An output of a pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    pub pass: usize,
    /// Index in the outputs of the description.
    pub output: usize,
    pub previous: bool,
}

impl Passes<'_> {
    /// The link that a pipeline would use for an output, for error messages.
    ///
    /// # Arguments
    ///
    /// * `source` - Output to name.
    pub fn link(&self, source: Source) -> Link {
        let pass = &self.all[source.pass];
        let output = &pass.desc.outputs[source.output].name;
        link(&pass.id.node, output, source.previous)
    }
}

/// Makes the passes of a pipeline from its nodes.
///
/// # Arguments
///
/// * `pipeline` - Pipeline to unroll, already checked.
/// * `nodes` - Description of each node.
/// * `parameters` - Current value of each parameter.
///
/// # Errors
///
/// If the link to the final image leads nowhere because of nodes that are off, or goes
/// through the previous frame twice.
pub fn unroll<'a>(
    pipeline: &Pipeline,
    nodes: &'a BTreeMap<String, NodeDesc>,
    parameters: &BTreeMap<String, Value>,
) -> Result<Passes<'a>, Vec<GraphError>> {
    let links = Links::new(pipeline, nodes, parameters);
    let mut passes = Vec::new();
    for (name, node) in &pipeline.nodes {
        if !links.last_pass.contains_key(name.as_str()) {
            continue;
        }
        let desc = &nodes[name];
        let first = passes.len();
        let mut problems = Vec::new();
        let mut read = |port: &InputPort| {
            let link = node.inputs.get(&port.name)?;
            let missing = || Problem::SourceOff {
                input: port.name.clone(),
                link: link.clone(),
            };
            match links.follow(link) {
                Ok(None) if !port.optional => problems.push(missing()),
                Ok(source) => return source,
                Err(problem) => problems.push(problem),
            }
            None
        };
        let inputs = desc.inputs.iter().map(&mut read).collect();
        passes.push(Pass {
            id: StepId {
                node: name.clone(),
                iteration: 0,
            },
            desc,
            inputs,
            problems,
        });
        let Some(repeat) = &node.repeat else { continue };
        let input = position(&desc.inputs, |port| port.name == repeat.input);
        let output = position(&desc.outputs, |port| port.name == repeat.output);
        for iteration in 1..repeat.times {
            let mut inputs = passes[first].inputs.clone();
            inputs[input] = Some(Source {
                pass: passes.len() - 1,
                output,
                previous: false,
            });
            passes.push(Pass {
                id: StepId {
                    node: name.clone(),
                    iteration,
                },
                desc,
                inputs,
                problems: Vec::new(),
            });
        }
    }
    let global = |problem| vec![GraphError::global(problem)];
    let output = links.follow(&pipeline.output).map_err(global)?;
    let output = output.ok_or_else(|| {
        global(Problem::SourceOff {
            input: "output".to_owned(),
            link: pipeline.output.clone(),
        })
    })?;
    Ok(Passes {
        all: passes,
        output,
    })
}

struct Links<'a> {
    pipeline: &'a Pipeline,
    nodes: &'a BTreeMap<String, NodeDesc>,
    /// Index of the last pass of each node that is on.
    last_pass: BTreeMap<&'a str, usize>,
}

impl<'a> Links<'a> {
    /// Numbers the passes of the nodes that are on.
    ///
    /// # Arguments
    ///
    /// * `pipeline` - Pipeline to unroll, already checked.
    /// * `nodes` - Description of each node.
    /// * `parameters` - Current value of each parameter.
    fn new(
        pipeline: &'a Pipeline,
        nodes: &'a BTreeMap<String, NodeDesc>,
        parameters: &BTreeMap<String, Value>,
    ) -> Self {
        let mut count = 0;
        let mut last_pass = BTreeMap::new();
        for (name, node) in &pipeline.nodes {
            let switch = node.when.as_ref().and_then(|when| parameters.get(when));
            if switch == Some(&Value::Bool(false)) {
                continue;
            }
            count += node
                .repeat
                .as_ref()
                .map_or(1, |repeat| repeat.times as usize);
            last_pass.insert(name.as_str(), count - 1);
        }
        Self {
            pipeline,
            nodes,
            last_pass,
        }
    }

    /// Finds what a link really reads, going through the nodes that are off. `None` if
    /// nothing replaces one of them, or if they form a loop.
    ///
    /// # Arguments
    ///
    /// * `link` - Link to follow.
    fn follow(&self, link: &Link) -> Result<Option<Source>, Problem> {
        let mut link = link;
        let mut previous = link.previous;
        for _ in 0..=self.pipeline.nodes.len() {
            if let Some(pass) = self.last_pass.get(link.node.as_str()) {
                let outputs = &self.nodes[&link.node].outputs;
                return Ok(Some(Source {
                    pass: *pass,
                    output: position(outputs, |port| port.name == link.output),
                    previous,
                }));
            }
            let node = &self.pipeline.nodes[&link.node];
            let replacement = node.bypass.get(&link.output);
            let Some(next) = replacement.and_then(|input| node.inputs.get(input)) else {
                return Ok(None);
            };
            if previous && next.previous {
                return Err(Problem::TooOld(next.clone()));
            }
            previous |= next.previous;
            link = next;
        }
        Ok(None)
    }
}

/// Index of a port that is known to exist, because the pipeline was checked.
///
/// # Arguments
///
/// * `ports` - Ports of a node.
/// * `is_it` - Tells whether a port is the right one.
fn position<T>(ports: &[T], is_it: impl FnMut(&T) -> bool) -> usize {
    ports
        .iter()
        .position(is_it)
        .expect("the port was checked before")
}
