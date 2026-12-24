//! Runs the world and the plugins, wherever their code comes from: a library
//! loaded at run time, or the executable itself in an exported game.

mod error;
mod plugins;

pub use error::PluginError;
pub use plugins::{PluginState, PluginStatus};

use engine_api::Extensions;
use engine_api::ecs::{CallbackFailure, Schedule, SystemFailure, World};
use plugins::Plugins;
use std::time::Duration;

/// A world, its systems and the plugins that fill them.
pub struct Engine {
    world: World,
    schedule: Schedule,
    plugins: Plugins,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new(Schedule::default())
    }
}

impl Engine {
    pub fn new(schedule: Schedule) -> Self {
        let mut world = World::new();
        world.insert_resource(Extensions::default());
        Self {
            world,
            schedule,
            plugins: Plugins::default(),
        }
    }

    pub fn world(&self) -> &World {
        &self.world
    }

    pub fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }

    pub fn schedule(&self) -> &Schedule {
        &self.schedule
    }

    /// Runs one frame, then stops the plugins that failed during it. Returns the
    /// failures that no plugin is responsible for.
    pub fn update(&mut self, delta: Duration) -> Vec<Failure> {
        self.schedule.run(&mut self.world, delta);

        let systems = self.schedule.take_failures().into_iter();
        let callbacks = self.world.take_failures().into_iter();
        let failures = systems
            .map(Failure::System)
            .chain(callbacks.map(Failure::Callback));
        failures
            .filter(|failure| !self.stop_responsible(failure))
            .collect()
    }

    fn stop_responsible(&mut self, failure: &Failure) -> bool {
        let Some(plugin) = self.plugins.responsible_for(failure) else {
            return false;
        };
        let reason = failure.to_string();
        self.plugins
            .fail(plugin, reason, &mut self.world, &mut self.schedule);
        true
    }
}

/// Code that panicked during a frame, or whose changes could not be applied.
#[derive(Clone, Debug)]
pub enum Failure {
    System(SystemFailure),
    Callback(CallbackFailure),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::System(failure) => {
                write!(f, "system `{}` failed: {}", failure.system, failure.message)
            }
            Self::Callback(failure) => write!(f, "a callback failed: {}", failure.message),
        }
    }
}
