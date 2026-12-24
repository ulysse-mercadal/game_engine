mod executor;
mod graph;
mod phase;
mod slot;
mod time;

pub use graph::ScheduleError;
pub use slot::{SystemConfig, SystemFailure, SystemId, SystemStats};
pub use time::{FixedStep, Time};

use crate::world::World;
use phase::PhaseSystems;
use std::time::Duration;

/// Part of a frame. Phases run in this order, and deferred changes are applied
/// after each one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Phase {
    Input,
    /// Runs zero or more times per frame, always with the same time step.
    Fixed,
    Update,
    /// Computes poses.
    Animation,
    /// Computes final positions, once everything has moved.
    Transform,
    /// Hands the frame's data over to the renderer.
    Extract,
}

impl Phase {
    pub const ALL: [Self; 6] = [
        Self::Input,
        Self::Fixed,
        Self::Update,
        Self::Animation,
        Self::Transform,
        Self::Extract,
    ];
}

/// Runs systems, in parallel when their accesses allow it.
#[derive(Default)]
pub struct Schedule {
    phases: [PhaseSystems; Phase::ALL.len()],
    fixed: FixedStep,
    elapsed: Duration,
    next_id: u64,
}

impl Schedule {
    pub fn new(fixed: FixedStep) -> Self {
        Self {
            fixed,
            ..Self::default()
        }
    }

    /// Fails if the ordering constraints of the phase form a cycle, in which
    /// case the schedule is left unchanged.
    pub fn add(
        &mut self,
        phase: Phase,
        system: impl Into<SystemConfig>,
    ) -> Result<SystemId, ScheduleError> {
        let id = SystemId(self.next_id);
        self.phases[phase as usize].add(id, system.into())?;
        self.next_id += 1;
        Ok(id)
    }

    pub fn remove(&mut self, id: SystemId) -> bool {
        self.phases.iter_mut().any(|phase| phase.remove(id))
    }

    /// Runs one frame. `delta` is the time since the previous one.
    pub fn run(&mut self, world: &mut World, delta: Duration) {
        let steps = self.fixed.advance(delta);
        self.elapsed += delta;
        self.advance_events(world, steps);

        for phase in Phase::ALL {
            let runs = if phase == Phase::Fixed { steps } else { 1 };
            let time = self.time(phase, delta);
            for _ in 0..runs {
                self.phases[phase as usize].run(world, time);
            }
        }
    }

    /// Systems that panicked since the last call. They no longer run.
    pub fn take_failures(&mut self) -> Vec<SystemFailure> {
        self.phases
            .iter_mut()
            .flat_map(PhaseSystems::take_failures)
            .collect()
    }

    /// Timings of every system, in execution order.
    pub fn stats(&self) -> Vec<SystemStats> {
        Phase::ALL
            .iter()
            .flat_map(|phase| self.phases[*phase as usize].stats(*phase))
            .collect()
    }

    /// Fixed systems would miss the events of a frame in which they do not run,
    /// so events are only dropped on frames that have a fixed step.
    fn advance_events(&self, world: &mut World, steps: u32) {
        if steps > 0 || self.phases[Phase::Fixed as usize].is_empty() {
            world.advance_events();
        }
    }

    fn time(&self, phase: Phase, delta: Duration) -> Time {
        Time {
            delta: match phase {
                Phase::Fixed => self.fixed.step(),
                _ => delta,
            },
            elapsed: self.elapsed,
            interpolation: self.fixed.interpolation(),
        }
    }
}
