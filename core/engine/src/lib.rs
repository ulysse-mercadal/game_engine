//! Runs the world and the plugins, wherever their code comes from: a library
//! loaded at run time, or the executable itself in an exported game.

mod error;
mod plugins;

pub use error::PluginError;
pub use plugins::{PluginState, PluginStatus};

use ecs::{CallbackFailure, Host, Schedule, SystemFailure, World};
use engine_api::{Assets, Cursor, ExtensionFailure, Extensions, Input, Launch, Tasks};
use plugins::Plugins;
use std::ops::DerefMut;
use std::time::Duration;

/// The game slows down past this, instead of jumping ahead after the window was stuck.
const LONGEST_FRAME: Duration = Duration::from_millis(100);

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
    /// Makes an engine without a plugin.
    ///
    /// # Arguments
    ///
    /// * `schedule` - What runs the systems.
    pub fn new(schedule: Schedule) -> Self {
        let mut world = World::new();
        world.insert_resource(Extensions::default());
        world.insert_resource(Assets::default());
        world.insert_resource(Input::default());
        world.insert_resource(Cursor::default());
        world.insert_resource(Launch::default());
        world.insert_resource(Tasks::default());
        Self {
            world,
            schedule,
            plugins: Plugins::default(),
        }
    }

    /// The world of the game.
    pub fn world(&self) -> &World {
        &self.world
    }

    /// The world of the game, to change it.
    pub fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }

    /// What runs the systems.
    pub fn schedule(&self) -> &Schedule {
        &self.schedule
    }

    /// Runs one frame, then stops the plugins that failed during it. Returns the
    /// failures that no plugin is responsible for.
    ///
    /// The input is kept while time stands still, because the game did not see it yet.
    ///
    /// # Arguments
    ///
    /// * `delta` - Time since the previous frame. When it is zero, the game stands still.
    pub fn update(&mut self, delta: Duration) -> Vec<Failure> {
        self.world.set_closed(true);
        self.schedule.run(&mut self.world, delta.min(LONGEST_FRAME));
        self.world.set_closed(false);
        if !delta.is_zero() {
            self.input().end_frame();
        }

        let (mut owned, mut unowned) = (Vec::new(), Vec::new());
        for failure in self.take_failures() {
            match self.plugins.responsible_for(&failure) {
                Some(plugin) => owned.push((plugin, failure.to_string())),
                None => unowned.push(failure),
            }
        }
        self.plugins
            .fail(owned, &mut self.world, &mut self.schedule);
        unowned
    }

    /// What the player does, to fill before each frame.
    ///
    /// # Panics
    ///
    /// Panics if the input is already borrowed, for example by what an earlier call
    /// returned.
    pub fn input(&self) -> impl DerefMut<Target = Input> + '_ {
        self.world.resource_mut().expect("it is always there")
    }

    /// Puts time and the resources of the game back to how they are before a game starts.
    /// Entities stay as they are.
    pub fn restart(&mut self) {
        self.schedule.restart();
        self.world.insert_resource(Input::default());
        self.world.insert_resource(Cursor::default());
        self.plugins.restart(&mut self.world, &mut self.schedule);
    }

    /// Waits for the tasks in the background, then runs a frame in which time stands
    /// still, which takes their results and may start others. Goes on until a frame
    /// starts none: the files that the scene uses are read. Returns the failures of all
    /// these frames.
    pub fn settle(&mut self) -> Vec<Failure> {
        let mut failures = Vec::new();
        loop {
            let tasks = self.world.resource::<Tasks>().map(|tasks| tasks.clone());
            let tasks = tasks.unwrap_or_default();
            tasks.wait();
            let started = tasks.started();
            failures.extend(self.update(Duration::ZERO));
            if tasks.started() == started {
                return failures;
            }
        }
    }

    fn take_failures(&mut self) -> Vec<Failure> {
        let systems = self.schedule.take_failures().into_iter();
        let callbacks = self.world.take_failures().into_iter();
        let extensions = self.world.resource_mut::<Extensions>();
        let extensions = extensions.map_or_else(Vec::new, |mut all| all.take_failures());
        systems
            .map(Failure::System)
            .chain(callbacks.map(Failure::Callback))
            .chain(extensions.into_iter().map(Failure::Extension))
            .collect()
    }
}

/// Code that panicked during a frame, or whose changes could not be applied.
#[derive(Clone, Debug)]
pub enum Failure {
    System(SystemFailure),
    Callback(CallbackFailure),
    Extension(ExtensionFailure),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::System(failure) => {
                write!(f, "system `{}` failed: {}", failure.system, failure.message)
            }
            Self::Callback(failure) => write!(f, "a callback failed: {}", failure.message),
            Self::Extension(failure) => write!(f, "an extension failed: {}", failure.message),
        }
    }
}
