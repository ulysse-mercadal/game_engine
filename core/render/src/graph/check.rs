//! Checks a pipeline as it is written, including the nodes that are off.

use super::MAX_REPEAT;
use crate::error::{GraphError, Problem};
use render_api::{
    InputKind, Link, NodeDesc, Output, Pipeline, PipelineNode, Repeat, Value, ValueSource,
};
use std::collections::BTreeMap;

type Nodes = BTreeMap<String, NodeDesc>;
type Parameters = BTreeMap<String, Value>;

pub fn check(
    pipeline: &Pipeline,
    nodes: &Nodes,
    parameters: &Parameters,
) -> Result<(), Vec<GraphError>> {
    let mut errors = Vec::new();
    for (name, node) in &pipeline.nodes {
        let desc = &nodes[name];
        let mut problems = Vec::new();
        check_inputs(node, desc, nodes, &mut problems);
        check_values(node, desc, parameters, &mut problems);
        check_switch(node, desc, parameters, &mut problems);
        if let Some(repeat) = &node.repeat {
            check_repeat(repeat, desc, &mut problems);
        }
        errors.extend(problems.into_iter().map(|it| GraphError::on(name, it)));
    }
    match output_type(nodes, &pipeline.output) {
        None => errors.push(GraphError::global(Problem::UnknownLink(
            pipeline.output.clone(),
        ))),
        Some(is_texture) if pipeline.output.previous || !is_texture => {
            errors.push(GraphError::global(Problem::WrongFinalOutput));
        }
        Some(_) => {}
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn check_inputs(node: &PipelineNode, desc: &NodeDesc, nodes: &Nodes, problems: &mut Vec<Problem>) {
    for (input, link) in &node.inputs {
        let Some(port) = desc.input(input) else {
            problems.push(Problem::UnknownInput(input.clone()));
            continue;
        };
        match output_type(nodes, link) {
            None => problems.push(Problem::UnknownLink(link.clone())),
            Some(is_texture) if is_texture != (port.kind != InputKind::Buffer) => {
                problems.push(wrong_type(input, &link.to_string()));
            }
            Some(_) => {}
        }
    }
    for port in &desc.inputs {
        if !port.optional && !node.inputs.contains_key(&port.name) {
            problems.push(Problem::MissingInput(port.name.clone()));
        }
    }
}

fn check_values(
    node: &PipelineNode,
    desc: &NodeDesc,
    parameters: &Parameters,
    problems: &mut Vec<Problem>,
) {
    for (name, source) in &node.values {
        let Some(port) = desc.value(name) else {
            problems.push(Problem::UnknownValue(name.clone()));
            continue;
        };
        let value = match source {
            ValueSource::Constant(value) => value,
            ValueSource::Parameter { parameter } => match parameters.get(parameter) {
                Some(value) => value,
                None => {
                    problems.push(Problem::UnknownParameter(parameter.clone()));
                    continue;
                }
            },
        };
        if !port.kind.accepts(value) {
            problems.push(Problem::WrongValue {
                name: name.clone(),
                value: value.clone(),
            });
        }
    }
}

fn check_switch(
    node: &PipelineNode,
    desc: &NodeDesc,
    parameters: &Parameters,
    problems: &mut Vec<Problem>,
) {
    if let Some(switch) = &node.when {
        match parameters.get(switch) {
            None => problems.push(Problem::UnknownParameter(switch.clone())),
            Some(Value::Bool(_)) => {}
            Some(_) => problems.push(Problem::NotASwitch(switch.clone())),
        }
    }
    for (output, input) in &node.bypass {
        check_replacement(desc, output, input, problems);
    }
}

fn check_repeat(repeat: &Repeat, desc: &NodeDesc, problems: &mut Vec<Problem>) {
    if !(1..=MAX_REPEAT).contains(&repeat.times) {
        problems.push(Problem::WrongRepeat {
            times: repeat.times,
        });
    }
    check_replacement(desc, &repeat.output, &repeat.input, problems);
}

/// Checks that an input and an output of the same node can stand for each other.
fn check_replacement(desc: &NodeDesc, output: &str, input: &str, problems: &mut Vec<Problem>) {
    let input_is_texture = desc.input(input).map(|port| port.kind != InputKind::Buffer);
    let output_is_texture = is_texture(desc, output);
    if input_is_texture.is_none() {
        problems.push(Problem::UnknownInput(input.to_owned()));
    }
    if output_is_texture.is_none() {
        problems.push(Problem::UnknownOutput(output.to_owned()));
    }
    if let (Some(from), Some(to)) = (input_is_texture, output_is_texture)
        && from != to
    {
        problems.push(wrong_type(input, output));
    }
}

fn wrong_type(input: &str, output: &str) -> Problem {
    Problem::WrongType {
        input: input.to_owned(),
        output: output.to_owned(),
    }
}

/// Whether a link gives a texture or a buffer. `None` if it leads nowhere.
fn output_type(nodes: &Nodes, link: &Link) -> Option<bool> {
    is_texture(nodes.get(&link.node)?, &link.output)
}

fn is_texture(desc: &NodeDesc, output: &str) -> Option<bool> {
    match &desc.output(output)?.content {
        Output::Texture(_) => Some(true),
        Output::Buffer(_) => Some(false),
        Output::Updated { input, .. } => Some(desc.input(input)?.kind != InputKind::Buffer),
    }
}
