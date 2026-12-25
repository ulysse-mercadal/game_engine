use engine::{Engine, PluginState};
use engine_api::Assets;
use plugin_host::PluginHost;
use project::{Project, ProjectError, read_scene};
use std::error::Error;
use std::path::Path;
use std::time::Duration;

/// A project that runs, with the plugins that only the editor needs left out.
pub struct Game {
    pub engine: Engine,
    pub project: Project,
    /// Plugins whose problem was already told.
    stopped: Vec<&'static str>,
    /// From before the first frame, not told yet.
    problems: Vec<String>,
    /// Holds the code of the plugins.
    _libraries: PluginHost<Engine>,
}

impl Game {
    /// Starts the engine with the plugins and the scene of a project. The files that
    /// the scene uses are read before it returns, for the game to start with everything
    /// that it needs. What goes wrong while they are read is not an error: the first
    /// call to `update` tells it.
    ///
    /// # Arguments
    ///
    /// * `project` - The project.
    /// * `libraries` - The folder where the plugins are.
    ///
    /// # Errors
    ///
    /// Fails if the folder of the plugins cannot be written, if a plugin does not load,
    /// does not start or waits for another one that is missing, or if the scene cannot
    /// be read.
    pub fn load(project: Project, libraries: &Path) -> Result<Self, Box<dyn Error>> {
        let mut engine = Engine::default();
        engine.share(render::definitions());
        if let Some(mut assets) = engine.world().resource_mut::<Assets>() {
            assets.folder = project.folder.clone();
            assets.scene = Some(project.settings.scene.clone());
        }
        let mut libraries = PluginHost::new(libraries)?;
        for name in &project.settings.plugins {
            libraries.load(&mut engine, name)?;
        }
        let mut game = Self {
            engine,
            project,
            stopped: Vec::new(),
            problems: Vec::new(),
            _libraries: libraries,
        };
        let problems = game.new_problems();
        if !problems.is_empty() {
            return Err(problems.join("\n").into());
        }
        game.load_scene()?;
        let failures = game.engine.settle();
        game.problems = failures.iter().map(ToString::to_string).collect();
        game.engine.restart();
        Ok(game)
    }

    fn load_scene(&mut self) -> Result<(), ProjectError> {
        let path = self.project.folder.join(&self.project.settings.scene);
        let scene = read_scene(&path)?;
        let loaded = self.engine.world_mut().load_scene(&scene);
        loaded.map_err(|error| ProjectError::new(&path, error))?;
        Ok(())
    }

    /// Runs one frame. Returns what went wrong, once for each plugin that stops. The
    /// first call also tells what went wrong while the game was loading.
    ///
    /// # Arguments
    ///
    /// * `delta` - The time since the last frame.
    pub fn update(&mut self, delta: Duration) -> Vec<String> {
        let failures = self.engine.update(delta);
        let mut problems = std::mem::take(&mut self.problems);
        problems.extend(failures.iter().map(ToString::to_string));
        problems.extend(self.new_problems());
        problems
    }

    /// Why plugins stopped since the last call.
    fn new_problems(&mut self) -> Vec<String> {
        let mut problems = Vec::new();
        for plugin in self.engine.plugins() {
            let id = plugin.manifest.id;
            let problem = match plugin.state {
                PluginState::Active => continue,
                PluginState::Waiting(missing) => format!("{id} waits for {}", missing.join(", ")),
                PluginState::Failed(reason) => format!("{id} stopped: {reason}"),
            };
            if !self.stopped.contains(&id) {
                self.stopped.push(id);
                problems.push(problem);
            }
        }
        problems
    }
}
