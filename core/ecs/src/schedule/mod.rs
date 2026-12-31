mod executor;
mod graph;
mod phase;
mod slot;
mod time;

pub use graph::ScheduleError;
pub use slot::{SystemConfig, SystemFailure, SystemId, SystemStats};
pub use time::{FixedStep, Time};

use crate::world::{Host, World};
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
    /// Whether time stood still during the last frame.
    stood_still: bool,
    next_id: u64,
}

impl Schedule {
    /// Makes an empty schedule.
    ///
    /// # Arguments
    ///
    /// * `fixed` - How time is cut for the fixed phase.
    pub fn new(fixed: FixedStep) -> Self {
        Self {
            fixed,
            ..Self::default()
        }
    }

    /// Fails if the ordering constraints of the phase form a cycle, in which
    /// case the schedule is left unchanged.
    ///
    /// # Arguments
    ///
    /// * `phase` - When the system runs.
    /// * `system` - The system.
    ///
    /// # Errors
    ///
    /// Fails if the systems of a phase wait for each other, or if two of them have the
    /// same name.
    pub fn add(
        &mut self,
        phase: Phase,
        system: impl Into<SystemConfig>,
    ) -> Result<SystemId, ScheduleError> {
        let ids = self.swap(&[], vec![(phase, system.into())])?;
        Ok(ids[0])
    }

    /// Unknown systems are ignored.
    ///
    /// # Arguments
    ///
    /// * `systems` - The systems.
    pub fn remove(&mut self, systems: &[SystemId]) {
        self.swap(systems, Vec::new())
            .expect("removing systems cannot break the order of the others");
    }

    /// Removes and adds systems in one go, or changes nothing on error. A system
    /// takes the place that the last one of the same name had among the systems it
    /// conflicts with.
    ///
    /// # Arguments
    ///
    /// * `removed` - The systems to remove.
    /// * `added` - The systems to add, with their phases.
    ///
    /// # Errors
    ///
    /// Fails if the systems of a phase wait for each other, or if two of them have the
    /// same name.
    pub fn swap(
        &mut self,
        removed: &[SystemId],
        added: Vec<(Phase, SystemConfig)>,
    ) -> Result<Vec<SystemId>, ScheduleError> {
        let mut added_by_phase: [Vec<_>; Phase::ALL.len()] = Default::default();
        let mut ids = Vec::with_capacity(added.len());
        for (phase, config) in added {
            let id = SystemId(self.next_id);
            self.next_id += 1;
            ids.push(id);
            added_by_phase[phase as usize].push((id, config));
        }

        let mut done = Vec::new();
        for (index, added) in added_by_phase.into_iter().enumerate() {
            let (change, result) = self.phases[index].swap(removed, added);
            done.push((index, change));
            if let Err(error) = result {
                for (index, change) in done {
                    self.phases[index].undo(change);
                }
                return Err(error);
            }
        }
        for (_, change) in done {
            change.finish();
        }
        Ok(ids)
    }

    /// Runs one frame. `delta` is the time since the previous one. When it is zero, the
    /// fixed phase and the systems that are
    /// [only in the game](SystemConfig::only_in_game) do not run.
    ///
    /// # Arguments
    ///
    /// * `world` - The world of the systems.
    /// * `delta` - Time since the previous frame.
    pub fn run(&mut self, world: &mut World, delta: Duration) {
        let steps = self.fixed.advance(delta);
        self.elapsed += delta;
        self.advance_events(world, steps, delta);
        if self.stood_still && !delta.is_zero() {
            for phase in Phase::ALL {
                self.phases[phase as usize].skip_events(phase, world);
            }
        }
        self.stood_still = delta.is_zero();

        for phase in Phase::ALL {
            match phase {
                Phase::Fixed => self.run_fixed(world, steps),
                _ => self.phases[phase as usize].run(world, self.frame_time(delta)),
            }
        }
    }

    /// Starts to count time from zero again, for another game.
    pub fn restart(&mut self) {
        self.fixed.restart();
        self.elapsed = Duration::ZERO;
        self.fixed_elapsed = Duration::ZERO;
    }

    /// Time between two runs of the fixed phase.
    pub fn fixed_step(&self) -> Duration {
        self.fixed.step()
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

    /// Runs the fixed phase, once for each step.
    ///
    /// # Arguments
    ///
    /// * `world` - The world of the systems.
    /// * `steps` - How many fixed steps this frame has.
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
    ///
    /// # Arguments
    ///
    /// * `world` - The world of the systems.
    /// * `steps` - How many fixed steps this frame has.
    /// * `delta` - Time since the previous frame.
    fn advance_events(&self, world: &mut World, steps: u32, delta: Duration) {
        let has_fixed_systems = !self.phases[Phase::Fixed as usize].is_empty();
        let step_is_coming = steps == 0 && !delta.is_zero();
        if !(has_fixed_systems && step_is_coming) {
            world.advance_events();
        }
    }

    /// The time that the systems of a frame see.
    ///
    /// # Arguments
    ///
    /// * `delta` - Time since the previous frame.
    fn frame_time(&self, delta: Duration) -> Time {
        Time {
            delta,
            elapsed: self.elapsed,
            interpolation: self.fixed.interpolation(),
        }
    }
}
