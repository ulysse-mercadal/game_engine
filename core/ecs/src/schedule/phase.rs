use super::executor;
use super::graph::{Graph, ScheduleError, execution_order};
use super::slot::{SystemConfig, SystemFailure, SystemId, SystemSlot, SystemStats};
use super::{Phase, Time};
use crate::panic::drop_safely;
use crate::world::{Host, World};
use std::collections::{HashMap, HashSet};

/// The systems of one phase, sorted in execution order.
#[derive(Default)]
pub(super) struct PhaseSystems {
    systems: Vec<SystemSlot>,
    graph: Graph,
    /// Rank given to each name, kept so that a system finds its place again even
    /// if it was removed for a while.
    ranks: HashMap<String, u64>,
}

impl PhaseSystems {
    /// Swaps systems. A new system takes the rank of the last one that had its
    /// name. On error, call [`PhaseSystems::undo`] with the change.
    ///
    /// # Arguments
    ///
    /// * `removed` - The systems to remove. Those of other phases are ignored.
    /// * `added` - The systems to add.
    pub fn swap(
        &mut self,
        removed: &[SystemId],
        added: Vec<(SystemId, SystemConfig)>,
    ) -> (Change, Result<(), ScheduleError>) {
        let (old, kept) = std::mem::take(&mut self.systems)
            .into_iter()
            .partition(|system| removed.contains(&system.id));
        self.systems = kept;
        let change = Change {
            removed: old,
            added: added.iter().map(|(id, _)| *id).collect(),
        };
        for (id, config) in added {
            let rank = *self.ranks.entry(config.name.clone()).or_insert(id.0);
            self.systems.push(SystemSlot::new(id, rank, config));
        }
        let result = self.sort();
        (change, result)
    }

    /// Cancels a swap.
    ///
    /// # Arguments
    ///
    /// * `change` - What the swap returned.
    pub fn undo(&mut self, change: Change) {
        let (added, kept): (Vec<_>, _) = std::mem::take(&mut self.systems)
            .into_iter()
            .partition(|system| change.added.contains(&system.id));
        added.into_iter().for_each(drop_safely);
        self.systems = kept;
        self.systems.extend(change.removed);
        self.sort()
            .expect("the systems were in a valid order before the change");
    }

    /// Whether there is no system.
    pub fn is_empty(&self) -> bool {
        self.systems.is_empty()
    }

    /// Runs every system once, then applies the changes that they asked for.
    ///
    /// # Arguments
    ///
    /// * `world` - The world of the systems.
    /// * `time` - The time that they see.
    pub fn run(&mut self, world: &mut World, time: Time) {
        world.flush();
        executor::run(&mut self.systems, &self.graph, world, time);
        for system in &mut self.systems {
            system.apply(world);
        }
        world.flush();
    }

    /// Makes the systems that do not run while time stands still miss the events sent so
    /// far.
    ///
    /// # Arguments
    ///
    /// * `phase` - The phase of these systems.
    /// * `world` - The world of the systems.
    pub fn skip_events(&mut self, phase: Phase, world: &World) {
        for system in &mut self.systems {
            if phase == Phase::Fixed || system.config.only_in_game {
                system.skip_events(world);
            }
        }
    }

    /// The systems that failed since the last call.
    pub fn take_failures(&mut self) -> impl Iterator<Item = SystemFailure> + '_ {
        self.systems.iter_mut().filter_map(SystemSlot::take_failure)
    }

    /// How long each system takes.
    ///
    /// # Arguments
    ///
    /// * `phase` - The phase of these systems.
    pub fn stats(&self, phase: Phase) -> impl Iterator<Item = SystemStats> + '_ {
        self.systems.iter().map(move |system| system.stats(phase))
    }

    /// Leaves the systems untouched on error.
    fn sort(&mut self) -> Result<(), ScheduleError> {
        self.check_names()?;
        let order = execution_order(&self.systems)?;
        let mut slots: Vec<_> = self.systems.drain(..).map(Some).collect();
        self.systems
            .extend(order.into_iter().filter_map(|index| slots[index].take()));
        self.graph = Graph::new(&self.systems);
        Ok(())
    }

    fn check_names(&self) -> Result<(), ScheduleError> {
        let mut names = HashSet::new();
        let duplicate = self
            .systems
            .iter()
            .find(|system| !names.insert(&system.config.name));
        match duplicate {
            Some(system) => Err(ScheduleError::DuplicateName(system.config.name.clone())),
            None => Ok(()),
        }
    }
}

/// What a swap did, to be able to undo it.
pub(super) struct Change {
    removed: Vec<SystemSlot>,
    added: Vec<SystemId>,
}

impl Change {
    /// Drops the systems that were removed.
    pub fn finish(self) {
        self.removed.into_iter().for_each(drop_safely);
    }
}
