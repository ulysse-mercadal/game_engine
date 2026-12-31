use super::{Phase, Time};
use crate::access::Access;
use crate::deferred::DeferredQueue;
use crate::event::EventCursors;
use crate::panic::catch_panic;
use crate::system::{System, SystemContext};
use crate::tick::{Tick, Ticks};
use crate::world::World;
use std::time::{Duration, Instant};

/// Share of the latest run in the average duration.
const AVERAGE_WEIGHT: f64 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SystemId(pub(super) u64);

/// A system with its ordering constraints.
pub struct SystemConfig {
    pub(super) name: String,
    pub(super) access: Access,
    pub(super) system: Box<dyn System>,
    pub(super) before: Vec<String>,
    pub(super) after: Vec<String>,
    pub(super) main_thread: bool,
    pub(super) only_in_game: bool,
}

impl SystemConfig {
    /// Sets up a system, with the access that it declares.
    ///
    /// # Arguments
    ///
    /// * `system` - The system.
    pub fn new(system: impl System + 'static) -> Self {
        Self::from_box(Box::new(system))
    }

    /// The same as [`SystemConfig::new`], for a system whose type is not known.
    ///
    /// # Arguments
    ///
    /// * `system` - The system.
    pub fn from_box(system: Box<dyn System>) -> Self {
        Self {
            name: system.name().to_owned(),
            access: system.access(),
            system,
            before: Vec::new(),
            after: Vec::new(),
            main_thread: false,
            only_in_game: false,
        }
    }

    /// What the system reads and writes.
    pub fn access(&self) -> &Access {
        &self.access
    }

    /// Runs before the system with this name. Ignored while there is none in
    /// the phase, since the plugin that brings it may not be loaded.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the other system.
    pub fn before(mut self, name: impl Into<String>) -> Self {
        self.before.push(name.into());
        self
    }

    /// Runs after the system with this name. See [`SystemConfig::before`].
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the other system.
    pub fn after(mut self, name: impl Into<String>) -> Self {
        self.after.push(name.into());
        self
    }

    /// Always runs on the thread that calls the schedule, as window and some
    /// graphics APIs require.
    pub fn on_main_thread(mut self) -> Self {
        self.main_thread = true;
        self
    }

    /// Only runs while time goes by, as those of [`Phase::Fixed`] do. This is for the rules
    /// of a game, which stands still in the editor until it is started.
    ///
    /// Events sent while it does not run are lost for it.
    pub fn only_in_game(mut self) -> Self {
        self.only_in_game = true;
        self
    }
}

impl<S: System + 'static> From<S> for SystemConfig {
    fn from(system: S) -> Self {
        Self::new(system)
    }
}

/// A system that panicked, or deferred a change that failed. It was stopped.
#[derive(Clone, Debug)]
pub struct SystemFailure {
    pub id: SystemId,
    pub system: String,
    pub message: String,
}

/// Timings of a system.
#[derive(Clone, Debug)]
pub struct SystemStats {
    pub id: SystemId,
    pub name: String,
    pub phase: Phase,
    pub last: Duration,
    /// Moving average over the latest runs.
    pub average: Duration,
}

/// A system and the state kept between its runs.
pub(super) struct SystemSlot {
    pub id: SystemId,
    /// Rank among the systems of the phase, before explicit constraints.
    pub rank: u64,
    pub config: SystemConfig,
    queue: DeferredQueue,
    cursors: EventCursors,
    last_run: Tick,
    last: Duration,
    average: Duration,
    failure: Option<String>,
    failed: bool,
}

impl SystemSlot {
    /// Gets a system ready to run.
    ///
    /// # Arguments
    ///
    /// * `id` - What identifies the system.
    /// * `rank` - Its place among the systems that it conflicts with.
    /// * `config` - The system, and how to run it.
    pub fn new(id: SystemId, rank: u64, config: SystemConfig) -> Self {
        Self {
            id,
            rank,
            config,
            queue: DeferredQueue::default(),
            cursors: EventCursors::default(),
            last_run: Tick::ZERO,
            last: Duration::ZERO,
            average: Duration::ZERO,
            failure: None,
            failed: false,
        }
    }

    /// Whether the system must run on the main thread.
    pub fn main_thread(&self) -> bool {
        self.config.main_thread
    }

    /// Runs the system, unless it failed before or only runs in the game and time is
    /// stopped. A panic is kept as a failure.
    ///
    /// # Arguments
    ///
    /// * `world` - The world of the system.
    /// * `time` - The time that the system sees.
    pub fn run(&mut self, world: &World, time: Time) {
        if self.failed {
            return;
        }
        if self.config.only_in_game && time.delta.is_zero() {
            (self.last, self.average) = Default::default();
            return;
        }
        let this_run = world.next_tick();
        let mut ctx = SystemContext {
            world,
            access: &self.config.access,
            queue: &mut self.queue,
            cursors: &mut self.cursors,
            ticks: Ticks {
                last_run: self.last_run,
                this_run,
            },
            time,
        };
        let system = &mut self.config.system;
        let start = Instant::now();
        let result = catch_panic(|| system.run(&mut ctx));
        self.record_duration(start.elapsed());
        self.last_run = this_run;
        if let Err(message) = result {
            self.fail(message);
        }
    }

    /// Makes the system miss the events that it did not read yet.
    ///
    /// # Arguments
    ///
    /// * `world` - The world of the system.
    pub fn skip_events(&mut self, world: &World) {
        world.events.skip(&mut self.cursors);
    }

    /// Applies the changes deferred by the last run, or drops them if it
    /// panicked. When a change fails, the others are still applied.
    ///
    /// # Arguments
    ///
    /// * `world` - The world of the system.
    pub fn apply(&mut self, world: &mut World) {
        if !self.failed
            && let Err(message) = self.queue.apply(world)
        {
            self.fail(message);
        }
        if self.failed {
            self.queue.discard(world);
        }
    }

    /// Why the system stopped, if it did since the last call.
    pub fn take_failure(&mut self) -> Option<SystemFailure> {
        self.failure.take().map(|message| SystemFailure {
            id: self.id,
            system: self.config.name.clone(),
            message,
        })
    }

    /// How long the system takes.
    ///
    /// # Arguments
    ///
    /// * `phase` - The phase of the system.
    pub fn stats(&self, phase: Phase) -> SystemStats {
        SystemStats {
            id: self.id,
            name: self.config.name.clone(),
            phase,
            last: self.last,
            average: self.average,
        }
    }

    /// Stops the system for good.
    ///
    /// # Arguments
    ///
    /// * `message` - What went wrong.
    fn fail(&mut self, message: String) {
        self.failed = true;
        self.failure = Some(message);
    }

    /// Updates how long the system takes.
    ///
    /// # Arguments
    ///
    /// * `duration` - Duration of the last run.
    fn record_duration(&mut self, duration: Duration) {
        self.last = duration;
        self.average = if self.average.is_zero() {
            duration
        } else {
            self.average.mul_f64(1.0 - AVERAGE_WEIGHT) + duration.mul_f64(AVERAGE_WEIGHT)
        };
    }
}
