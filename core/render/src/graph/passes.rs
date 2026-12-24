//! Unrolls the nodes into passes: what is off disappears, what is repeated is
//! copied, and links lead to passes instead of names.

use super::link;
use super::plan::StepId;
use crate::error::{GraphError, Problem};
use render_api::{Link, NodeDesc, Pipeline, Value};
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
    pub fn link(&self, source: Source) -> Link {
        let pass = &self.all[source.pass];
        let output = &pass.desc.outputs[source.output].name;
        link(&pass.id.node, output, source.previous)
    }
}

pub fn unroll<'a>(
    pipeline: &Pipeline,
    nodes: &'a BTreeMap<String, NodeDesc>,
    parameters: &BTreeMap<String, Value>,
) -> Result<Passes<'a>, Vec<GraphError>> {
    let links = Links::new(pipeline, nodes, parameters);
    let mut errors = Vec::new();
    let mut passes = Vec::new();
    for (name, node) in &pipeline.nodes {
        if !links.last_pass.contains_key(name.as_str()) {
            continue;
        }
        let desc = &nodes[name];
        let first = passes.len();
        let mut inputs = Vec::with_capacity(desc.inputs.len());
        for port in &desc.inputs {
            let link = node.inputs.get(&port.name);
            let source = link.and_then(|link| links.follow(link));
            if let (None, Some(link), false) = (source, link, port.optional) {
                let problem = Problem::SourceOff {
                    input: port.name.clone(),
                    link: link.clone(),
                };
                errors.push(GraphError::on(name, problem));
            }
            inputs.push(source);
        }
        passes.push(Pass {
            id: StepId {
                node: name.clone(),
                iteration: 0,
            },
            desc,
            inputs,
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
            });
        }
    }
    let output = links.follow(&pipeline.output);
    if output.is_none() {
        let off = Problem::SourceOff {
            input: "output".to_owned(),
            link: pipeline.output.clone(),
        };
        errors.push(GraphError::global(off));
    }
    match output {
        Some(output) if errors.is_empty() => Ok(Passes {
            all: passes,
            output,
        }),
        _ => Err(errors),
    }
}

struct Links<'a> {
    pipeline: &'a Pipeline,
    nodes: &'a BTreeMap<String, NodeDesc>,
    /// Index of the last pass of each node that is on.
    last_pass: BTreeMap<&'a str, usize>,
}

impl<'a> Links<'a> {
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

    /// Finds what a link really reads, going through the nodes that are off.
    fn follow(&self, link: &Link) -> Option<Source> {
        let mut link = link;
        let mut previous = link.previous;
        // Nodes that are off can form a loop, which leads nowhere.
        for _ in 0..=self.pipeline.nodes.len() {
            if let Some(pass) = self.last_pass.get(link.node.as_str()) {
                let outputs = &self.nodes[&link.node].outputs;
                return Some(Source {
                    pass: *pass,
                    output: position(outputs, |port| port.name == link.output),
                    previous,
                });
            }
            let node = &self.pipeline.nodes[&link.node];
            link = node.inputs.get(node.bypass.get(&link.output)?)?;
            previous |= link.previous;
        }
        None
    }
}

/// Index of a port that is known to exist, because the pipeline was checked.
fn position<T>(ports: &[T], is_it: impl FnMut(&T) -> bool) -> usize {
    ports
        .iter()
        .position(is_it)
        .expect("the port was checked before")
}
