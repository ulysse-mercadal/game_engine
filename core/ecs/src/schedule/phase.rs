use super::executor;
use super::graph::{Graph, ScheduleError, execution_order};
use super::slot::{SystemConfig, SystemFailure, SystemId, SystemSlot, SystemStats};
use super::{Phase, Time};
use crate::world::World;

/// The systems of one phase, sorted in execution order.
#[derive(Default)]
pub(super) struct PhaseSystems {
    systems: Vec<SystemSlot>,
    graph: Graph,
}

impl PhaseSystems {
    pub fn add(&mut self, id: SystemId, config: SystemConfig) -> Result<(), ScheduleError> {
        let slot = SystemSlot::new(id, config);
        if self.systems.iter().any(|system| system.name == slot.name) {
            return Err(ScheduleError::DuplicateName(slot.name));
        }
        self.systems.push(slot);
        self.sort().inspect_err(|_| {
            self.systems.pop();
        })
    }

    pub fn remove(&mut self, id: SystemId) -> bool {
        let count = self.systems.len();
        self.systems.retain(|system| system.id != id);
        if self.systems.len() == count {
            return false;
        }
        self.graph = Graph::new(&self.systems);
        true
    }

    pub fn is_empty(&self) -> bool {
        self.systems.is_empty()
    }

    pub fn run(&mut self, world: &mut World, time: Time) {
        world.flush();
        executor::run(&mut self.systems, &self.graph, world, time);
        for system in &mut self.systems {
            system.apply(world);
        }
        world.flush();
    }

    pub fn take_failures(&mut self) -> impl Iterator<Item = SystemFailure> + '_ {
        self.systems.iter_mut().filter_map(SystemSlot::take_failure)
    }

    pub fn stats(&self, phase: Phase) -> impl Iterator<Item = SystemStats> + '_ {
        self.systems.iter().map(move |system| system.stats(phase))
    }

    /// Leaves the systems untouched on error.
    fn sort(&mut self) -> Result<(), ScheduleError> {
        let order = execution_order(&self.systems)?;
        let mut slots: Vec<_> = self.systems.drain(..).map(Some).collect();
        self.systems
            .extend(order.into_iter().filter_map(|index| slots[index].take()));
        self.graph = Graph::new(&self.systems);
        Ok(())
    }
}
