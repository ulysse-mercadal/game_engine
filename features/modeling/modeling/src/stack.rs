use edit_mesh_types::EditMesh;
use modeling_types::ModifierStep;
use std::sync::Arc;

/// A mesh and the modifiers to apply to it.
#[derive(Clone, Default)]
pub(crate) struct Stack {
    pub source: Arc<EditMesh>,
    pub steps: Arc<Vec<ModifierStep>>,
}

impl Stack {
    /// Whether it gives the same image. Choosing vertices does not change it.
    pub fn looks_like(&self, other: &Self) -> bool {
        let source = Arc::ptr_eq(&self.source, &other.source);
        (source || self.source.looks_like(&other.source))
            && self.same_steps(other) == self.steps.len()
            && self.steps.len() == other.steps.len()
    }

    /// How many steps are the same from the first one.
    fn same_steps(&self, other: &Self) -> usize {
        if Arc::ptr_eq(&self.steps, &other.steps) {
            return self.steps.len();
        }
        let steps = self.steps.iter().zip(&*other.steps);
        steps
            .take_while(|(step, other)| step.is_same(other))
            .count()
    }
}

/// What came out of each modifier: its mesh, or why it was skipped.
pub(crate) type StepResult = Result<Arc<EditMesh>, String>;

/// Applies the modifiers. Those that `before` already applied to the same mesh are not applied
/// again.
pub(crate) fn run(stack: &Stack, before: Option<&(Stack, Vec<StepResult>)>) -> Vec<StepResult> {
    let known = before.filter(|(before, _)| Arc::ptr_eq(&before.source, &stack.source));
    let mut results = known.map_or_else(Vec::new, |(before, results)| {
        results[..stack.same_steps(before)].to_vec()
    });
    for step in &stack.steps[results.len()..] {
        let result = step.apply(last(stack, &results));
        results.push(result.map(Arc::new).map_err(|error| error.to_string()));
    }
    results
}

/// The mesh after the last modifier that could be applied.
pub(crate) fn last<'a>(stack: &'a Stack, results: &'a [StepResult]) -> &'a Arc<EditMesh> {
    let mut meshes = results.iter().filter_map(|result| result.as_ref().ok());
    meshes.next_back().unwrap_or(&stack.source)
}
