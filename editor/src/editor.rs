use crate::history::History;
use crate::layout::Layout;
use crate::messages::Messages;
use crate::panels::Panels;
use crate::project::{Project, ProjectError};
use crate::views::Views;
use editor_api::egui::{CentralPanel, Frame, Ui};
use editor_api::{Commands, EditorPlugin, PanelContext, Request, Selection, Stats, WorldView};
use egui_wgpu::RenderState;
use engine::{Engine, PluginError, PluginState, PluginStatus};
use engine_api::ecs::{Entity, World};
use engine_api::{Assets, CommandError, LogicPlugin};
use plugin_host::Target;
use std::time::{Duration, Instant};

/// Name of the prefab that the start scene is made from.
const START_SCENE: &str = "start";

/// The state of the editor. It draws itself with egui, wherever that is.
#[derive(Default)]
pub struct Editor {
    pub(crate) engine: Engine,
    pub(crate) panels: Panels,
    pub(crate) history: History,
    pub(crate) messages: Messages,
    pub(crate) layout: Layout,
    selection: Selection,
    stats: Stats,
    /// Plugins that did not run the last time we looked, and why.
    stopped: Vec<String>,
    /// `None` if there is no graphics card to draw with.
    views: Option<Views>,
}

impl Editor {
    pub fn new(project: &Project) -> Self {
        let editor = Self::default();
        if let Some(mut assets) = editor.world().resource_mut::<Assets>() {
            assets.folder = project.folder.clone();
        }
        editor
    }

    /// Lets the panels draw the scene with this card, the one that draws the window.
    pub fn use_gpu(&mut self, project: &Project, gpu: RenderState) -> Result<(), ProjectError> {
        self.views = Some(Views::new(gpu, project.pipeline()?, project.shaders()));
        Ok(())
    }

    /// For plugins that are a part of the program.
    pub fn install(
        &mut self,
        logic: Vec<Box<dyn LogicPlugin>>,
        panels: Vec<Box<dyn EditorPlugin>>,
    ) -> Result<(), PluginError> {
        self.engine.install(logic)?;
        self.panels.replace(&[], panels)
    }

    /// Adds the start scene of a project to the world. The plugins it uses must be there.
    pub fn open_scene(&mut self, project: &Project) -> Result<(), ProjectError> {
        let scene = project.scene()?;
        let world = self.engine.world_mut();
        let spawned = world.set_prefab(START_SCENE, scene);
        let spawned = spawned.and_then(|()| world.spawn_prefab(START_SCENE));
        world.remove_prefab(START_SCENE);
        match spawned {
            Ok(_) => Ok(()),
            Err(error) => Err(project.scene_error(error)),
        }
    }

    pub fn world(&self) -> &World {
        self.engine.world()
    }

    pub fn world_mut(&mut self) -> &mut World {
        self.engine.world_mut()
    }

    pub fn messages(&self) -> &Messages {
        &self.messages
    }

    pub fn selection(&mut self) -> &mut Selection {
        &mut self.selection
    }

    /// Runs the systems without letting time go by, draws the window, then makes the
    /// changes that the panels asked for.
    pub fn ui(&mut self, ui: &mut Ui) {
        self.layout.add_missing(&self.panels);
        self.shortcuts(ui);
        self.menu(ui);
        // After what the user undoes, for systems to run on the result.
        self.update();
        self.message_bar(ui);
        let requests = self.show_panels(ui);
        self.draw_views();
        let has_requests = !requests.is_empty();
        for request in requests {
            self.run(request);
        }
        if self.selection.update() || has_requests {
            // Panels were drawn before the change.
            ui.request_repaint();
        }
        if !ui.input(|input| input.pointer.any_down()) {
            self.history.end_gesture();
        }
    }

    /// Makes a change that can be undone.
    pub fn run(&mut self, request: Request) {
        let result = self.history.run(self.engine.world_mut(), request);
        self.finish_change(result);
    }

    pub fn undo(&mut self) {
        let result = self.history.undo(self.engine.world_mut());
        self.finish_change(result);
    }

    pub fn redo(&mut self) {
        let result = self.history.redo(self.engine.world_mut());
        self.finish_change(result);
    }

    fn finish_change(&mut self, result: Result<Option<Entity>, CommandError>) {
        match result {
            Ok(Some(entity)) if self.engine.world().is_alive(entity) => {
                self.selection.show(entity);
            }
            Ok(_) => {}
            Err(error) => self.messages.add(error.to_string()),
        }
    }

    fn update(&mut self) {
        let start = Instant::now();
        let failures = self.engine.update(Duration::ZERO);
        self.stats.update = start.elapsed();
        for failure in failures {
            self.messages.add(failure.to_string());
        }
        self.report_stopped_plugins();
        self.stats.systems = self.engine.schedule().stats();
        self.stats.components = self.engine.world_mut().component_stats();
        let selected = self.selection.entity();
        if selected.is_some_and(|entity| !self.world().is_alive(entity)) {
            self.selection.clear();
            self.selection.update();
        }
    }

    /// Adds a message for each logic plugin that stopped since the last call.
    pub(crate) fn report_stopped_plugins(&mut self) {
        let problems: Vec<_> = self.engine.plugins().filter_map(problem).collect();
        for problem in &problems {
            if !self.stopped.contains(problem) {
                self.messages.add(problem);
            }
        }
        self.stopped = problems;
    }

    /// Returns what the panels asked for.
    fn show_panels(&mut self, ui: &mut Ui) -> Vec<Request> {
        let start = Instant::now();
        let Self {
            engine,
            panels,
            messages,
            layout,
            selection,
            stats,
            ..
        } = self;
        let mut commands = Commands::default();
        let titles: Vec<_> = panels.iter().map(|it| (it.id, it.title.clone())).collect();
        let title = |id: &str| {
            let known = titles.iter().find(|(panel, _)| *panel == id);
            known.map_or(id, |(_, title)| title).to_owned()
        };
        let mut draw = |id: &str, ui: &mut Ui| {
            let missing = panels.missing(id, engine);
            let Some(panel) = panels.get_mut(id) else {
                ui.label(format!("No plugin has the panel `{id}`."));
                return;
            };
            if !missing.is_empty() {
                ui.label(format!("This panel needs plugins: {}", missing.join(", ")));
                return;
            }
            let mut view = std::mem::take(&mut panel.view);
            let failure = panel.ui(
                ui,
                &mut PanelContext {
                    world: WorldView::new(engine.world()),
                    commands: &mut commands,
                    selection,
                    view: &mut view,
                    stats,
                },
            );
            panel.view = view;
            if let Some(failure) = failure {
                messages.add(failure);
            }
        };
        let frame = Frame::new().fill(ui.visuals().panel_fill);
        CentralPanel::default()
            .frame(frame)
            .show(ui, |ui| layout.ui(ui, &title, &mut draw));
        self.stats.panels = start.elapsed();
        commands.take()
    }

    fn draw_views(&mut self) {
        let start = Instant::now();
        if let Some(views) = &mut self.views {
            views.draw(self.engine.world(), &mut self.panels);
        }
        self.stats.render = start.elapsed();
    }
}

/// Why a plugin does not run.
fn problem(plugin: PluginStatus) -> Option<String> {
    let id = plugin.manifest.id;
    match plugin.state {
        PluginState::Active => None,
        PluginState::Waiting(missing) => {
            Some(format!("plugin `{id}` waits for {}", missing.join(", ")))
        }
        PluginState::Failed(reason) => Some(format!("plugin `{id}` stopped: {reason}")),
    }
}
