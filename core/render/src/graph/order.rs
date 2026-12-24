//! Keeps the passes that the final image depends on, and orders them.

use super::passes::{Passes, Source};
use crate::error::{GraphError, Problem, none_or};
use render_api::Output;
use std::collections::HashMap;

/// Returns the index of the passes to run, in order.
pub fn order(passes: &Passes) -> Result<Vec<usize>, Vec<GraphError>> {
    let used = used(passes);
    let mut errors = Vec::new();
    for (pass, _) in passes.all.iter().zip(&used).filter(|(_, used)| **used) {
        let problems = pass.problems.iter().cloned();
        errors.extend(problems.map(|problem| GraphError::on(&pass.id.node, problem)));
    }
    none_or(errors)?;
    order_used(passes, &used).map_err(|error| vec![error])
}

fn order_used(passes: &Passes, used: &[bool]) -> Result<Vec<usize>, GraphError> {
    let updates = Updates::new(passes, used)?;
    let mut before = vec![Vec::new(); passes.all.len()];
    for (index, pass) in passes.all.iter().enumerate().filter(|(i, _)| used[*i]) {
        for source in pass.inputs.iter().flatten() {
            if !source.previous {
                before[index].push(source.pass);
            }
            // The pass that changes the texture waits for those that read it.
            if let Some(updater) = updates.check_read(passes, index, *source)? {
                before[updater].push(index);
            }
        }
    }
    updates.check_final(passes)?;
    sort(passes, used, &before)
}

/// The passes that contribute to the final image, this frame or a later one.
fn used(passes: &Passes) -> Vec<bool> {
    let mut used = vec![false; passes.all.len()];
    let mut waiting = vec![passes.output.pass];
    while let Some(pass) = waiting.pop() {
        if !std::mem::replace(&mut used[pass], true) {
            let sources = passes.all[pass].inputs.iter().flatten();
            waiting.extend(sources.map(|source| source.pass));
        }
    }
    used
}

/// Which pass changes each output in place. Keys are a pass and one of its outputs.
struct Updates(HashMap<(usize, usize), usize>);

impl Updates {
    fn new(passes: &Passes, used: &[bool]) -> Result<Self, GraphError> {
        let mut updates = HashMap::new();
        for (index, pass) in passes.all.iter().enumerate().filter(|(i, _)| used[*i]) {
            for (input, source) in updated_inputs(passes, index) {
                let on_this = |problem| GraphError::on(&pass.id.node, problem);
                let Some(source) = source else {
                    return Err(on_this(Problem::MissingInput(input.to_owned())));
                };
                if source.previous {
                    return Err(on_this(Problem::UpdatesPrevious(input.to_owned())));
                }
                if let Some(other) = updates.insert((source.pass, source.output), index) {
                    let by = passes.all[other].id.node.clone();
                    let output = passes.link(source);
                    return Err(on_this(Problem::ReadAfterUpdate { output, by }));
                }
            }
        }
        Ok(Self(updates))
    }

    /// Returns the pass that must wait for this read, if any.
    fn check_read(
        &self,
        passes: &Passes,
        reader: usize,
        source: Source,
    ) -> Result<Option<usize>, GraphError> {
        let Some(&updater) = self.0.get(&(source.pass, source.output)) else {
            return Ok(None);
        };
        let reads = passes.all[reader].inputs.iter().flatten();
        let reads_twice = reads.filter(|other| **other == source).count() > 1;
        if source.previous || (updater == reader && reads_twice) {
            let problem = self.read_after_update(passes, source, updater);
            return Err(GraphError::on(&passes.all[reader].id.node, problem));
        }
        Ok((updater != reader).then_some(updater))
    }

    fn check_final(&self, passes: &Passes) -> Result<(), GraphError> {
        let source = passes.output;
        match self.0.get(&(source.pass, source.output)) {
            Some(&updater) => {
                let problem = self.read_after_update(passes, source, updater);
                Err(GraphError::global(problem))
            }
            None => Ok(()),
        }
    }

    fn read_after_update(&self, passes: &Passes, source: Source, updater: usize) -> Problem {
        Problem::ReadAfterUpdate {
            output: passes.link(source),
            by: passes.all[updater].id.node.clone(),
        }
    }
}

/// Inputs that a pass changes in place, with what they are linked to.
fn updated_inputs<'a>(
    passes: &'a Passes,
    pass: usize,
) -> impl Iterator<Item = (&'a str, Option<Source>)> + 'a {
    let pass = &passes.all[pass];
    pass.desc.outputs.iter().filter_map(|port| {
        let Output::Updated { input, .. } = &port.content else {
            return None;
        };
        let index = pass.desc.inputs.iter().position(|port| port.name == *input);
        Some((input.as_str(), index.and_then(|index| pass.inputs[index])))
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Visit {
    Never,
    /// Waiting for the passes before it.
    Started,
    Done,
}

/// Depth-first, so that a texture is read soon after it is written and its memory
/// can be used again.
fn sort(passes: &Passes, used: &[bool], before: &[Vec<usize>]) -> Result<Vec<usize>, GraphError> {
    let mut visits = vec![Visit::Never; before.len()];
    let mut order = Vec::new();
    // Passes being visited, with the number of their dependencies already seen. A
    // pass that is only linked to the previous frame is not reachable from the
    // output, so every pass is a starting point.
    let starts = std::iter::once(passes.output.pass).chain((0..before.len()).filter(|i| used[*i]));
    for start in starts {
        let mut path = vec![(start, 0)];
        while let Some((pass, seen)) = path.last_mut() {
            let pass = *pass;
            if visits[pass] == Visit::Done {
                path.pop();
                continue;
            }
            visits[pass] = Visit::Started;
            let Some(&next) = before[pass].get(*seen) else {
                visits[pass] = Visit::Done;
                order.push(pass);
                path.pop();
                continue;
            };
            *seen += 1;
            if visits[next] == Visit::Started {
                return Err(cycle(passes, &path, next));
            }
            path.push((next, 0));
        }
    }
    Ok(order)
}

fn cycle(passes: &Passes, path: &[(usize, usize)], back_to: usize) -> GraphError {
    let start = path.iter().position(|(pass, _)| *pass == back_to);
    let cycle = &path[start.unwrap_or(0)..];
    let names = cycle.iter().map(|(pass, _)| &passes.all[*pass].id.node);
    let mut names: Vec<_> = names.cloned().collect();
    names.dedup();
    GraphError::on(&names[0].clone(), Problem::Cycle(names))
}
