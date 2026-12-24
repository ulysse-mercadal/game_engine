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
    /// Time simulated by the fixed phase.
    fixed_elapsed: Duration,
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

    /// Swaps a system for another one of the same phase, without changing the
    /// order in which conflicting systems run. The old one is kept on error.
    pub fn replace(
        &mut self,
        old: SystemId,
        system: impl Into<SystemConfig>,
    ) -> Result<SystemId, ScheduleError> {
        let id = SystemId(self.next_id);
        let phase = self.phases.iter_mut().find(|phase| phase.contains(old));
        phase
            .ok_or(ScheduleError::UnknownSystem)?
            .replace(old, id, system.into())?;
        self.next_id += 1;
        Ok(id)
    }

    pub fn remove(&mut self, id: SystemId) -> bool {
        self.phases.iter_mut().any(|phase| phase.remove(id))
    }

    /// Runs one frame. `delta` is the time since the previous one, or zero to
    /// pause the fixed phase.
    pub fn run(&mut self, world: &mut World, delta: Duration) {
        let steps = self.fixed.advance(delta);
        self.elapsed += delta;
        self.advance_events(world, steps, delta);

        for phase in Phase::ALL {
            match phase {
                Phase::Fixed => self.run_fixed(world, steps),
                _ => self.phases[phase as usize].run(world, self.frame_time(delta)),
            }
        }
    }

    /// Systems that failed since the last call. They no longer run.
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

    fn run_fixed(&mut self, world: &mut World, steps: u32) {
        for _ in 0..steps {
            self.fixed_elapsed += self.fixed.step();
            let time = Time {
                delta: self.fixed.step(),
                elapsed: self.fixed_elapsed,
                interpolation: 0.0,
            };
            self.phases[Phase::Fixed as usize].run(world, time);
        }
    }

    /// Fixed systems would miss the events of a frame in which they do not run,
    /// so events are kept until the next step. While the game is paused there is
    /// no next step, and fixed systems do not get the events of the pause.
    fn advance_events(&self, world: &mut World, steps: u32, delta: Duration) {
        let has_fixed_systems = !self.phases[Phase::Fixed as usize].is_empty();
        let step_is_coming = steps == 0 && !delta.is_zero();
        if !(has_fixed_systems && step_is_coming) {
            world.advance_events();
        }
    }

    fn frame_time(&self, delta: Duration) -> Time {
        Time {
            delta,
            elapsed: self.elapsed,
            interpolation: self.fixed.interpolation(),
        }
    }
}
