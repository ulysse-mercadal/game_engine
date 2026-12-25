use super::slot::SystemSlot;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ScheduleError {
    #[error("systems wait for each other: {}", .0.join(", "))]
    Cycle(Vec<String>),
    #[error("a system named `{0}` already exists in this phase")]
    DuplicateName(String),
}

/// Which systems must wait for which.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Graph {
    /// For each system, those that wait for it.
    pub dependents: Vec<Vec<usize>>,
    /// For each system, how many it waits for.
    pub dependency_counts: Vec<usize>,
}

impl Graph {
    /// Links the systems whose accesses conflict.
    ///
    /// # Arguments
    ///
    /// * `systems` - The systems, already in an order that respects the explicit constraints.
    pub fn new(systems: &[SystemSlot]) -> Self {
        let mut graph = Self {
            dependents: vec![Vec::new(); systems.len()],
            dependency_counts: vec![0; systems.len()],
        };
        for (later, system) in systems.iter().enumerate() {
            for (earlier, other) in systems[..later].iter().enumerate() {
                let linked = must_precede(other, system);
                if linked || other.config.access.conflicts_with(&system.config.access) {
                    graph.dependents[earlier].push(later);
                    graph.dependency_counts[later] += 1;
                }
            }
        }
        graph
    }
}

/// Order that respects `before` and `after`, and otherwise follows the ranks.
///
/// # Arguments
///
/// * `systems` - The systems.
pub(super) fn execution_order(systems: &[SystemSlot]) -> Result<Vec<usize>, ScheduleError> {
    let mut remaining: Vec<usize> = (0..systems.len()).collect();
    remaining.sort_by_key(|index| systems[*index].rank);
    let mut order = Vec::with_capacity(systems.len());
    while !remaining.is_empty() {
        let next = remaining.iter().position(|candidate| {
            remaining
                .iter()
                .all(|other| !must_precede(&systems[*other], &systems[*candidate]))
        });
        let Some(next) = next else {
            let names = remaining
                .iter()
                .map(|index| systems[*index].config.name.clone());
            return Err(ScheduleError::Cycle(names.collect()));
        };
        order.push(remaining.remove(next));
    }
    Ok(order)
}

/// Whether one of two systems asks for this order.
///
/// # Arguments
///
/// * `first` - The system that would run first.
/// * `second` - The system that would run after it.
fn must_precede(first: &SystemSlot, second: &SystemSlot) -> bool {
    first.config.before.contains(&second.config.name)
        || second.config.after.contains(&first.config.name)
}
