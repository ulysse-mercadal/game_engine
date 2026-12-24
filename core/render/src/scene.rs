//! Runs the extractors of plugins, only those that a pass needs.

use crate::error::{GraphError, Problem, none_or};
use engine_api::ecs::Definition;
use engine_api::{Extension, Extensions};
use render_api::{ExtractContext, Extractor, Extractors};

/// Updates the inputs that the nodes ask for. `needed` holds the name of a node and
/// one of its needs.
pub fn extract<'a>(
    needed: impl Iterator<Item = (&'a str, Definition)>,
    context: &mut ExtractContext,
) -> Result<(), Vec<GraphError>> {
    let nothing = Extensions::default();
    let extensions = context.world.resource::<Extensions>();
    let extensions = extensions.as_deref().unwrap_or(&nothing);
    let mut errors = Vec::new();
    let mut done = Vec::new();
    for (node, need) in needed {
        if done.contains(&need) {
            continue;
        }
        done.push(need);
        if let Err(problem) = extract_one(need, extensions, context) {
            errors.push(GraphError::on(node, problem));
        }
    }
    none_or(errors)
}

fn extract_one(
    need: Definition,
    extensions: &Extensions,
    context: &mut ExtractContext,
) -> Result<(), Problem> {
    let (extractor, provided) = find(need.name, extensions)?;
    if provided != need {
        return Err(Problem::OutdatedSceneData(need.name));
    }
    let failure = |message| Problem::Failed(format!("`{}` was not updated: {message}", need.name));
    match extractor.call(|item| item.extract(context)) {
        Some(result) => result.map_err(|error| failure(error.to_string())),
        None => Err(failure("its plugin panicked".to_owned())),
    }
}

type Found<'a> = (Extension<'a, dyn Extractor>, Definition);

fn find<'a>(name: &'static str, extensions: &'a Extensions) -> Result<Found<'a>, Problem> {
    let extractors = extensions.get::<Extractors>();
    let described = extractors.filter_map(|item| {
        let provided = item.call(Extractor::provides)?;
        Some((item, provided))
    });
    let mut found: Vec<_> = described.filter(|(_, it)| it.name == name).collect();
    if found.len() > 1 {
        let plugins = found.iter().map(|(item, _)| item.plugin().to_owned());
        return Err(Problem::AmbiguousSceneData {
            data: name,
            plugins: plugins.collect(),
        });
    }
    found.pop().ok_or(Problem::MissingSceneData(name))
}
