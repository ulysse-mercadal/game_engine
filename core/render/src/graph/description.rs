//! Checks what plugins say about their nodes, so that their mistakes are not blamed
//! on the author of the pipeline.

use crate::error::{GraphError, Problem, none_or};
use render_api::{Format, InputKind, NodeDesc, Output, Size, TextureDesc};
use std::collections::{BTreeMap, HashSet};

/// Checks that the description of each node makes sense on its own.
///
/// # Arguments
///
/// * `nodes` - Description of each node.
///
/// # Errors
///
/// One error for each node that is wrong.
pub fn check(nodes: &BTreeMap<String, NodeDesc>) -> Result<(), Vec<GraphError>> {
    let mut errors = Vec::new();
    for (name, desc) in nodes {
        if let Err(message) = check_node(desc) {
            errors.push(GraphError::on(name, Problem::WrongDescription(message)));
        }
    }
    none_or(errors)
}

/// Checks the description of one node.
///
/// # Arguments
///
/// * `desc` - What the node says about itself.
fn check_node(desc: &NodeDesc) -> Result<(), String> {
    check_unique("inputs", desc.inputs.iter().map(|port| &port.name))?;
    check_unique("outputs", desc.outputs.iter().map(|port| &port.name))?;
    check_unique("values", desc.values.iter().map(|port| &port.name))?;
    for port in &desc.values {
        if !port.kind.accepts(&port.default) {
            return Err(format!("`{}` has a default of another type", port.name));
        }
    }
    for port in &desc.outputs {
        check_output(desc, &port.content).map_err(|why| format!("`{}` {why}", port.name))?;
    }
    Ok(())
}

/// Checks that no two ports have the same name.
///
/// # Arguments
///
/// * `what` - What the names are for, in the plural.
/// * `names` - Names to compare.
fn check_unique<'a>(what: &str, names: impl Iterator<Item = &'a String>) -> Result<(), String> {
    let mut seen = HashSet::new();
    for name in names {
        if !seen.insert(name) {
            return Err(format!("two {what} are named `{name}`"));
        }
    }
    Ok(())
}

/// Checks that an output only depends on inputs that exist, and has a possible size.
///
/// # Arguments
///
/// * `desc` - What the node says about itself.
/// * `output` - What the output holds.
fn check_output(desc: &NodeDesc, output: &Output) -> Result<(), String> {
    match output {
        Output::Buffer(_) => Ok(()),
        Output::Updated { input, .. } => match desc.input(input) {
            Some(_) => Ok(()),
            None => Err(format!("updates `{input}`, which is not an input")),
        },
        Output::Texture(texture) => check_texture(desc, texture),
    }
}

/// Checks the format and the size of a texture.
///
/// # Arguments
///
/// * `desc` - What the node says about itself.
/// * `texture` - Texture that the node writes.
fn check_texture(desc: &NodeDesc, texture: &TextureDesc) -> Result<(), String> {
    if let Format::Input(input) = &texture.format {
        check_followed(desc, input)?;
    }
    let scale = match &texture.size {
        Size::Exact { width, height } if width.min(height) == &0 => {
            return Err("has no pixel".to_owned());
        }
        Size::Exact { .. } => return Ok(()),
        Size::Viewport { scale } => scale,
        Size::Input { input, scale } => {
            check_followed(desc, input)?;
            scale
        }
    };
    if scale.is_finite() && *scale > 0.0 {
        Ok(())
    } else {
        Err(format!("has a scale of {scale}"))
    }
}

/// Checks that a texture can take its format or its size from an input.
///
/// # Arguments
///
/// * `desc` - What the node says about itself.
/// * `input` - Name of the input.
fn check_followed(desc: &NodeDesc, input: &str) -> Result<(), String> {
    match desc.input(input) {
        Some(port) if port.kind != InputKind::Buffer => Ok(()),
        _ => Err(format!("follows `{input}`, which is not a texture input")),
    }
}
