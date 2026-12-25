use crate::action_run::{ActionRun, Asked, PATIENCE};
use crate::assistant::Assistant;
use crate::dialogs::Dialog;
use crate::disk::Disk;
use crate::dock::{Contents, Tab};
use crate::game::Game;
use crate::history::History;
use crate::menus::Choice;
use crate::messages::EditorPanels;
use crate::panels::{PanelSlot, Panels};
use crate::party::RunningParty;
use crate::preferences::Preferences;
use crate::scenes::{SceneFile, UNTITLED};
use crate::thumbnails::Artist;
use crate::views::Views;
use crate::workspaces::Workspaces;
use ecs::Host;
use editor_api::egui::gui_zoom::kb_shortcuts::{ZOOM_IN, ZOOM_IN_SECONDARY, ZOOM_OUT};
use editor_api::egui::{
    Context, CursorIcon, Frame, Margin, Rect, RichText, ScrollArea, Sense, Ui, UiBuilder, vec2,
};
use editor_api::ui_kit::{
    Button, ButtonKind, Icon, Language, Theme, add_texts, empty_state, error_details, semibold,
    size, tr, tr_with,
};
use editor_api::{
    ChangeFollowers, Commands, EditorPlugin, FilePicker, Follow, HeldShortcuts, Level, Messages,
    PanelContext, Party, PartyRequest, Previewers, Request, Selection, Stats, Thumbnails,
    UserChange, WorldView, set_busy,
};
use egui_wgpu::RenderState;
use engine::{Engine, Failure, PluginError, PluginState, PluginStatus};
use engine_api::ecs::{Entity, World, catch_panic};
use engine_api::{Assets, Command, CommandError, LogicPlugin, ResourceMap, Tasks, apply_safely};
use gamepads::Gamepads;
use plugin_host::Target;
use project::{Project, ProjectError};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// How often to look at what is done in the background.
pub(crate) const TASKS_PERIOD: Duration = Duration::from_millis(30);

/// The state of the editor. It draws itself with egui, wherever that is.
pub struct Editor {
    pub(crate) engine: Engine,
    pub(crate) panels: Panels,
    pub(crate) history: History,
    /// What takes back the changes that are only shown, see [`Commands::hold`].
    held: Vec<Box<dyn Command>>,
    /// See [`crate::game`].
    pub(crate) game: Option<Game>,
    /// See [`crate::party`].
    pub(crate) party: RunningParty,
    /// `None` if they cannot be read.
    pub(crate) gamepads: Option<Gamepads>,
    /// Where the game keeps the cursor for itself, see [`crate::game_input`].
    pub(crate) captured: Option<Rect>,
    /// See [`Commands::hold_shortcuts`](editor_api::Commands::hold_shortcuts).
    pub(crate) held_shortcuts: HeldShortcuts,
    pub(crate) messages: Messages,
    pub(crate) workspaces: Workspaces,
    pub(crate) selection: Selection,
    /// See [`PanelContext::session`].
    pub(crate) session: ResourceMap,
    pub(crate) preferences: Preferences,
    pub(crate) dialog: Option<Dialog>,
    /// `None` unless the user allows AIs, see [`crate::assistant`].
    pub(crate) assistant: Option<Assistant>,
    /// See [`crate::file_picker`].
    pub(crate) files: FilePicker,
    /// See [`crate::action_run`].
    pub(crate) action_run: Option<ActionRun>,
    /// What a panel asked for right after an action that takes a while.
    pub(crate) asked: VecDeque<Asked>,
    /// Where actions are prepared, apart from what a game waits for.
    pub(crate) action_tasks: Tasks,
    pub(crate) patience: Duration,
    /// See [`Editor::choose_after_text`].
    pub(crate) waiting: Option<Choice>,
    /// The system shows the menus itself, as on macOS.
    pub(crate) has_system_menu: bool,
    /// Names of what is open.
    pub(crate) project: String,
    pub(crate) scene: String,
    /// See [`crate::scenes`].
    pub(crate) file: SceneFile,
    pub(crate) disk: Disk,
    stats: Stats,
    /// Plugins that did not run the last time we looked, and why.
    stopped: Vec<String>,
    /// `None` if there is no graphics card to draw with.
    pub(crate) views: Option<Views>,
    pub(crate) thumbnails: Thumbnails,
    /// See [`crate::thumbnails`].
    pub(crate) artist: Artist,
}

/// What the user asked about a panel that stopped.
enum Repair {
    Restart,
    ShowMessages,
    Close,
}

impl Default for Editor {
    fn default() -> Self {
        let mut panels = Panels::default();
        let own = panels.replace(&[], vec![Box::new(EditorPanels)]);
        own.expect("no other plugin is there yet");
        let mut engine = Engine::default();
        engine.share(render::definitions());
        Self {
            engine,
            panels,
            history: History::default(),
            held: Vec::new(),
            game: None,
            party: RunningParty::default(),
            gamepads: None,
            captured: None,
            held_shortcuts: HeldShortcuts::default(),
            messages: Messages::default(),
            workspaces: Workspaces::default(),
            selection: Selection::default(),
            session: ResourceMap::default(),
            preferences: Preferences::default(),
            dialog: None,
            assistant: None,
            files: FilePicker::default(),
            action_run: None,
            asked: VecDeque::new(),
            action_tasks: Tasks::default(),
            patience: PATIENCE,
            waiting: None,
            has_system_menu: false,
            project: String::new(),
            scene: UNTITLED.to_owned(),
            file: SceneFile::default(),
            disk: Disk::default(),
            stats: Stats::default(),
            stopped: Vec::new(),
            views: None,
            thumbnails: Thumbnails::default(),
            artist: Artist::default(),
        }
    }
}

impl Editor {
    /// An editor for a project, without any plugin nor scene yet.
    ///
    /// # Arguments
    ///
    /// * `project` - The project.
    pub fn new(project: &Project) -> Self {
        add_texts(Language::French, include_str!("../texts/fr.json"));
        add_texts(Language::French, editor_api::FRENCH);
        let editor = Self {
            project: project.name(),
            file: SceneFile::new(project),
            ..Self::default()
        };
        if let Some(mut assets) = editor.world().resource_mut::<Assets>() {
            assets.folder = project.folder.clone();
        }
        editor
    }

    /// Lets the panels draw the scene with a graphics card.
    ///
    /// # Arguments
    ///
    /// * `project` - The project.
    /// * `gpu` - The card, the one that draws the window.
    ///
    /// # Errors
    ///
    /// Fails if the pipeline of the project cannot be read.
    pub fn use_gpu(&mut self, project: &Project, gpu: RenderState) -> Result<(), ProjectError> {
        self.views = Some(Views::new(gpu, project.pipeline()?, project.shaders()));
        Ok(())
    }

    /// Lets the user play with a gamepad.
    pub fn use_gamepads(&mut self) {
        match Gamepads::new() {
            Ok(gamepads) => self.gamepads = Some(gamepads),
            Err(error) => {
                let text = tr_with("Gamepads cannot be read: {error}", &[("error", &error)]);
                self.messages.add(Level::Warning, "game", text);
            }
        }
    }

    /// Adds plugins that are a part of the program, or replaces those with the same id.
    ///
    /// # Arguments
    ///
    /// * `logic` - Those of the engine, that games have too.
    /// * `panels` - Those that add panels to the editor.
    ///
    /// # Errors
    ///
    /// Fails if two of the new plugins have the same id, if what they add cannot be
    /// together, or if one panics while it tells what it brings. If only those of the
    /// panels fail, those of the engine stay.
    pub fn install(
        &mut self,
        logic: Vec<Box<dyn LogicPlugin>>,
        panels: Vec<Box<dyn EditorPlugin>>,
    ) -> Result<(), PluginError> {
        self.engine.install(logic)?;
        self.panels.replace(&[], panels)
    }

    /// The scene.
    pub fn world(&self) -> &World {
        self.engine.world()
    }

    /// The games that run next to the scene.
    pub fn party(&self) -> Party<'_> {
        self.party.view()
    }

    /// The scene, to change it. The user cannot undo what is changed this way.
    pub fn world_mut(&mut self) -> &mut World {
        self.engine.world_mut()
    }

    /// What the user can read in the panel of the messages.
    pub fn messages(&self) -> &Messages {
        &self.messages
    }

    /// What panels ask the user about the files of the disk.
    pub fn files(&mut self) -> &mut FilePicker {
        &mut self.files
    }

    /// The selected objects, to change them.
    pub fn selection(&mut self) -> &mut Selection {
        &mut self.selection
    }

    /// Chooses how long a frame can wait for the actions that are prepared in the background. What
    /// takes longer is done in a later frame.
    ///
    /// # Arguments
    ///
    /// * `patience` - The longest wait.
    pub fn set_patience(&mut self, patience: Duration) {
        self.patience = patience;
    }

    /// Whether actions are being run, which may take several frames.
    pub fn is_running_actions(&self) -> bool {
        self.action_run.is_some()
    }

    /// Runs the systems, draws the window, then makes the changes that the panels asked
    /// for. Time only goes by while there is a game.
    ///
    /// The game reads the keys before the shortcuts, which would take them. Its time is
    /// counted after what the user undoes, for the systems to run on the result.
    ///
    /// Another frame is drawn after a change, since the panels were drawn before it.
    ///
    /// # Arguments
    ///
    /// * `ui` - The window.
    pub fn ui(&mut self, ui: &mut Ui) {
        self.apply_preferences(ui);
        if let Some(choice) = self.waiting.take() {
            self.choose(ui.ctx(), choice);
        }
        self.run_assistant(ui.ctx());
        self.go_on_with_user_actions(ui.ctx());
        self.keep_changes(ui.ctx());
        self.read_game_input(ui.ctx());
        set_busy(ui.ctx(), self.panels.are_busy());
        self.shortcuts(ui);
        let window = ui.max_rect();
        ui.painter()
            .rect_filled(window, 0.0, Theme::of(ui).background);
        let menus = window.with_max_y(window.top() + size::MENU_BAR);
        self.menu_bar(ui, menus);
        let time = self.time_to_run(ui);
        self.follow_tasks(ui);
        self.follow_disk(ui.ctx());
        self.update(time);
        self.update_party(ui);
        self.capture_cursor(ui.ctx());
        let inside = window.shrink(size::GAP).with_min_y(menus.bottom());
        let tools = inside.with_max_y(inside.top() + size::TOOLBAR);
        self.toolbar(ui, tools);
        self.receive_files(ui.ctx());
        let (mut commands, party_requests) =
            self.show_panels(ui, inside.with_min_y(tools.bottom() + size::GAP));
        self.draw_views(ui.ctx());
        self.draw_thumbnails(ui.ctx());
        self.show_dialog(ui);
        self.release();
        self.held_shortcuts = commands.take_held_shortcuts();
        let zooms = [ZOOM_IN, ZOOM_IN_SECONDARY, ZOOM_OUT];
        let can_zoom = !zooms.iter().any(|it| self.held_shortcuts.has(it));
        ui.ctx()
            .options_mut(|options| options.zoom_with_keyboard = can_zoom);
        for preview in commands.take_previews() {
            _ = self.show(preview);
            ui.request_repaint();
        }
        let requests = commands.take();
        let has_requests = !requests.is_empty() || commands.has_actions();
        for request in requests {
            self.run(request);
        }
        self.run_asked_actions(ui.ctx(), &mut commands);
        if !party_requests.is_empty() {
            self.run_party_requests(party_requests);
            ui.request_repaint();
        }
        for command in commands.take_held() {
            self.hold(command);
        }
        self.show_asked_actions(&mut commands);
        self.follow_requests(ui.ctx(), &mut commands);
        if self.selection.update() || has_requests {
            ui.request_repaint();
        }
        if !ui.input(|input| input.pointer.any_down()) {
            self.history.end_gesture(self.engine.world());
        }
        self.guard_scene(ui.ctx());
        if self.is_running_actions() {
            ui.ctx().set_cursor_icon(CursorIcon::Progress);
            ui.request_repaint_after(TASKS_PERIOD);
        }
    }

    /// Chooses the language of the window, from the next frame. It is saved with the other
    /// preferences.
    ///
    /// # Arguments
    ///
    /// * `language` - The language.
    pub fn set_language(&mut self, language: Language) {
        self.preferences.language = Some(language);
    }

    /// Makes the window follow the preferences.
    ///
    /// The style of this frame was chosen before, so it is changed too.
    ///
    /// # Arguments
    ///
    /// * `ui` - The window.
    fn apply_preferences(&mut self, ui: &mut Ui) {
        if self.preferences.apply(ui.ctx()) {
            ui.set_style(ui.ctx().global_style());
        }
    }

    /// Makes a change that the user does not know about. Returns what takes it back, or
    /// `None` if it fails.
    ///
    /// # Arguments
    ///
    /// * `command` - The change.
    fn show(&mut self, command: Box<dyn Command>) -> Option<Box<dyn Command>> {
        let result = apply_safely(command, self.engine.world_mut());
        result
            .inspect_err(|error| self.report("scene", error.to_string()))
            .ok()
    }

    /// Shows a change until the next frame.
    ///
    /// # Arguments
    ///
    /// * `command` - The change.
    pub(crate) fn hold(&mut self, command: Box<dyn Command>) {
        let inverse = self.show(command);
        self.held.extend(inverse);
    }

    /// Goes back to the scene without what is only shown.
    pub(crate) fn release(&mut self) {
        while let Some(inverse) = self.held.pop() {
            _ = self.show(inverse);
        }
    }

    /// Makes a change that can be undone. Refuses while actions are being run.
    ///
    /// # Arguments
    ///
    /// * `request` - The change, with what the user reads for it.
    pub fn run(&mut self, request: Request) {
        if !self.can_change() {
            return;
        }
        let result = self.make_change(request);
        self.finish_change(result);
    }

    /// Makes a change, and what plugins add to it. Returns the entities to show.
    ///
    /// # Arguments
    ///
    /// * `request` - The change, with what the user reads for it.
    pub(crate) fn make_change(&mut self, request: Request) -> Result<Vec<Entity>, CommandError> {
        self.release();
        let targets = catch_panic(|| request.command.targets()).unwrap_or_default();
        let follows = self.watch_change(&targets);
        let shown = self.history.run(self.engine.world_mut(), request)?;
        for follow in follows {
            let world = WorldView::new(self.engine.world());
            let commands = catch_panic(|| follow(world));
            let commands = commands.map_err(CommandError::new)?;
            for command in commands {
                self.history.extend(self.engine.world_mut(), command)?;
            }
        }
        Ok(shown)
    }

    /// Leaves the scene as it really is. Returns what shows the previews again.
    pub(crate) fn hide_previews(&mut self) -> Vec<Box<dyn Command>> {
        let world = WorldView::new(self.engine.world());
        let previewers = self.panels.extensions().get::<Previewers>();
        let commands = previewers.filter_map(|it| it.call(|it| it.take_back(world)));
        let commands: Vec<_> = commands.flatten().collect();
        self.apply_quietly(commands)
    }

    /// Makes changes that the user does not see as such. Returns what takes them back.
    ///
    /// # Arguments
    ///
    /// * `commands` - The changes, in order.
    pub(crate) fn apply_quietly(
        &mut self,
        commands: Vec<Box<dyn Command>>,
    ) -> Vec<Box<dyn Command>> {
        let mut inverses = Vec::new();
        for command in commands {
            match apply_safely(command, self.engine.world_mut()) {
                Ok(inverse) => inverses.push(inverse),
                Err(error) => self.report("scene", error.to_string()),
            }
        }
        inverses.reverse();
        inverses
    }

    /// Tells the plugins that a change will be made. Returns what those that add
    /// something to it do after.
    ///
    /// # Arguments
    ///
    /// * `targets` - The objects that change.
    fn watch_change(&self, targets: &[Entity]) -> Vec<Follow> {
        let world = WorldView::new(self.engine.world());
        let followers = self.panels.extensions().get::<ChangeFollowers>();
        let follows = followers.filter_map(|it| {
            let change = UserChange {
                world,
                session: &self.session,
                entities: targets,
                is_panel_open: &|panel| self.is_panel_open(panel),
            };
            it.call(|it| it.watch(&change))?
        });
        follows.collect()
    }

    /// Takes back the last change, or the actions that are being run.
    pub fn undo(&mut self) {
        if self.cancel_actions() {
            return;
        }
        self.release();
        let result = self.history.undo(self.engine.world_mut());
        self.finish_change(result);
    }

    /// Makes the change that was undone last. Refuses while actions are being run.
    pub fn redo(&mut self) {
        if !self.can_change() {
            return;
        }
        self.release();
        let result = self.history.redo(self.engine.world_mut());
        self.finish_change(result);
    }

    /// Selects what a change made, or tells the user why it failed.
    ///
    /// # Arguments
    ///
    /// * `result` - The objects to show, or the error.
    pub(crate) fn finish_change(&mut self, result: Result<Vec<Entity>, CommandError>) {
        match result {
            Ok(mut changed) => {
                changed.retain(|entity| self.engine.world().is_alive(*entity));
                self.selection.show(changed);
            }
            Err(error) => self.report("scene", error.to_string()),
        }
    }

    /// Adds an error to the messages.
    ///
    /// # Arguments
    ///
    /// * `source` - Where it comes from, such as `scene`.
    /// * `error` - What went wrong.
    pub(crate) fn report(&mut self, source: &str, error: String) {
        self.messages.add(Level::Error, source, error);
    }

    /// Runs the systems, then takes away what is gone from the selection.
    ///
    /// # Arguments
    ///
    /// * `time` - The time that goes by.
    pub(crate) fn update(&mut self, time: Duration) {
        let start = Instant::now();
        let failures = self.engine.update(time);
        self.stats.update = start.elapsed();
        self.report_failures(failures);
        self.report_stopped_plugins();
        self.update_extensions();
        self.stats.systems = self.engine.schedule().stats();
        self.stats.components = self.engine.world_mut().component_stats();
        let world = self.engine.world();
        self.selection.keep(|entity| world.is_alive(entity));
    }

    /// Tells the user which systems failed.
    ///
    /// # Arguments
    ///
    /// * `failures` - What failed.
    pub(crate) fn report_failures(&mut self, failures: Vec<Failure>) {
        for failure in failures {
            self.report("extension", failure.to_string());
        }
    }

    /// What is done in the background shows without waiting for the mouse.
    /// Before the frame looks at the results, not to miss one that comes meanwhile.
    ///
    /// # Arguments
    ///
    /// * `ui` - The window.
    fn follow_tasks(&self, ui: &Ui) {
        let tasks = self.engine.world().resource::<Tasks>();
        if tasks.is_some_and(|tasks| !tasks.is_idle()) {
            ui.request_repaint_after(TASKS_PERIOD);
        }
    }

    fn update_extensions(&mut self) {
        for (plugin, error) in self.panels.update_extensions(&self.engine) {
            self.report(
                "extension",
                tr_with(
                    "{plugin} stopped: {error}",
                    &[("plugin", &plugin), ("error", &error)],
                ),
            );
        }
    }

    /// Adds a message for each logic plugin that stopped since the last call.
    pub(crate) fn report_stopped_plugins(&mut self) {
        let problems: Vec<_> = self.engine.plugins().filter_map(problem).collect();
        for problem in &problems {
            if !self.stopped.contains(problem) {
                self.messages.add(Level::Error, "extension", problem);
            }
        }
        self.stopped = problems;
    }

    /// Draws the panels. Returns what they asked for.
    ///
    /// # Arguments
    ///
    /// * `ui` - The window.
    /// * `area` - Where they go.
    fn show_panels(&mut self, ui: &mut Ui, area: Rect) -> (Commands, Vec<PartyRequest>) {
        let start = Instant::now();
        let tabs: Vec<_> = self.panels.iter().map(|it| (it.id, self.tab(it))).collect();
        let tab = |id: &str| {
            let known = tabs.iter().find(|(panel, _)| *panel == id);
            known.map(|(_, tab)| tab.clone())
        };
        let game = self.game_state();
        let workspace = self.workspace();
        let scene = self.scene_name().to_owned();
        let Self {
            engine,
            panels,
            messages,
            workspaces,
            selection,
            session,
            files,
            thumbnails,
            stats,
            party,
            ..
        } = self;
        panels.forget_areas();
        let mut commands = Commands::default();
        let mut party_requests = Vec::new();
        let mut repairs = Vec::new();
        let mut draw = |id: &str, ui: &mut Ui| {
            let missing = panels.missing(id, engine);
            let Some((panel, looks, extensions)) = panels.get_with_shared(id) else {
                let help = tr_with("No extension has the panel “{id}”.", &[("id", &id)]);
                return panel_problem(ui, tr("Missing panel"), &help);
            };
            if !missing.is_empty() {
                let help = tr_with(
                    "It needs: {extensions}.",
                    &[("extensions", &missing.join(", "))],
                );
                return panel_problem(ui, tr("Extension stopped"), &help);
            }
            if let Some(failure) = panel.failure() {
                let repair = failed_ui(ui, tr(&panel.title), failure);
                repairs.extend(repair.map(|repair| (panel.id, repair)));
                return;
            }
            let mut view = std::mem::take(&mut panel.view);
            let mut context = PanelContext {
                world: WorldView::new(engine.world()),
                commands: &mut commands,
                selection,
                view: &mut view,
                stats,
                messages,
                looks,
                extensions,
                session,
                files,
                thumbnails,
                scene: &scene,
                game,
                party: party.view(),
                workspace: &workspace,
            };
            let margin = if panel.is_full { 0.0 } else { size::GAP };
            let area = ui.max_rect();
            let area = Rect::from_min_max(
                area.min + vec2(margin, margin / 3.0),
                area.max - vec2(margin, margin),
            );
            let mut inside = ui.new_child(UiBuilder::new().max_rect(area));
            inside.set_clip_rect(area.intersect(ui.clip_rect()));
            let failure = panel.ui(&mut inside, &mut context);
            party_requests.extend(context.party.take_requests());
            panel.view = view;
            if let Some(failure) = failure {
                let text = tr_with(
                    "{panel} stopped: {error}",
                    &[("panel", &tr(&panel.title)), ("error", &failure)],
                );
                messages.add(Level::Error, "extension", text);
            }
        };
        let mut contents = Contents {
            tab: &tab,
            draw: &mut draw,
        };
        let layout = workspaces.layout(&workspace);
        layout.add_missing(&workspace.panels);
        layout.ui(ui, area, &mut contents);
        for (panel, repair) in repairs {
            self.repair(panel, repair);
        }
        self.stats.panels = start.elapsed();
        (commands, party_requests)
    }

    /// Gives the files dropped on the window to the panel that takes them.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    fn receive_files(&mut self, ctx: &Context) {
        let dropped = ctx.input(|input| input.raw.dropped_files.clone());
        if dropped.is_empty() {
            return;
        }
        let workspace = self.workspace();
        let is_here = |id| workspace.panels.iter().any(|panel| panel.id == id);
        let panels = self.panels.iter().filter(|panel| panel.takes_files);
        let panel = panels.max_by_key(|panel| (self.is_panel_open(panel.id), is_here(panel.id)));
        let Some(panel) = panel.map(|panel| panel.id) else {
            let text = tr("No panel takes files.").to_owned();
            return self.messages.add(Level::Warning, "assets", text);
        };
        self.show_panel(panel);
        let files = dropped.iter().map(|file| file.path().to_owned());
        self.files.drop_files(files);
    }

    /// What the tab of a panel shows. The one of the messages counts them.
    ///
    /// # Arguments
    ///
    /// * `panel` - The panel.
    fn tab(&self, panel: &PanelSlot) -> Tab {
        let count = |level| match panel.id {
            EditorPanels::MESSAGES => self.messages.count(level),
            _ => 0,
        };
        Tab {
            title: tr(&panel.title).to_owned(),
            icon: panel.icon,
            errors: count(Level::Error),
            warnings: count(Level::Warning),
            has_failed: panel.failure().is_some(),
        }
    }

    /// Does what the user chose for a panel that stopped.
    ///
    /// # Arguments
    ///
    /// * `panel` - The id of the panel.
    /// * `repair` - What they chose.
    fn repair(&mut self, panel: &str, repair: Repair) {
        match repair {
            Repair::Restart => {
                if let Some(panel) = self.panels.get_mut(panel) {
                    panel.restart();
                }
            }
            Repair::ShowMessages => self.show_panel(EditorPanels::MESSAGES),
            Repair::Close => self.close_panel(panel),
        }
    }

    /// Draws the images that the panels asked for.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    fn draw_views(&mut self, ctx: &Context) {
        let start = Instant::now();
        if let Some(views) = &mut self.views {
            for error in views.draw(self.engine.world(), &self.party, &mut self.panels) {
                self.messages.add(Level::Error, "rendering", error);
            }
            self.stats.views = views.take_stats();
            self.stats.render = start.elapsed();
            self.stats.card_memory = views.card_memory();
            if views.is_waiting() {
                ctx.request_repaint();
            }
        }
    }
}

/// Tells why a panel cannot be shown, in its place.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `title` - What is wrong.
/// * `help` - More about it, such as what is missing.
fn panel_problem(ui: &mut Ui, title: &str, help: &str) {
    empty_state(ui, Icon::Plugin, title, help);
}

/// What is in the place of a panel that stopped. Returns what the user chooses to do.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `title` - The title of the panel.
/// * `failure` - Why it stopped.
fn failed_ui(ui: &mut Ui, title: &str, failure: &str) -> Option<Repair> {
    let theme = Theme::of(ui);
    let margin = Margin::symmetric(14, 4);
    let content = |ui: &mut Ui| {
        ui.horizontal(|ui| {
            let (area, _) = ui.allocate_exact_size(vec2(20.0, 22.0), Sense::hover());
            Icon::Plugin.paint(ui, area.center(), 18.0, theme.error);
            let text = RichText::new(tr_with("{title} stopped", &[("title", &title)]));
            ui.label(text.font(semibold(13.0)));
        });
        let help = tr(
            "Only this panel stopped: the rest of the editor works, and your settings are kept.",
        );
        ui.label(RichText::new(help).color(theme.secondary));
        error_details(ui, failure, f32::INFINITY);
        ui.horizontal_wrapped(|ui| {
            let restart = Button::new(tr("Restart")).icon(Icon::Restart);
            let restart = restart.kind(ButtonKind::Main).show(ui).clicked();
            let show = Button::new(tr("Show the error")).show(ui).clicked();
            let close = Button::new(tr("Disable")).kind(ButtonKind::Quiet).show(ui);
            let restart = restart.then_some(Repair::Restart);
            let show = show.then_some(Repair::ShowMessages);
            let close = close.clicked().then_some(Repair::Close);
            restart.or(show).or(close)
        })
        .inner
    };
    ScrollArea::vertical()
        .show(ui, |ui| {
            Frame::new().inner_margin(margin).show(ui, content).inner
        })
        .inner
}

/// Why a plugin does not run. `None` if it does.
///
/// # Arguments
///
/// * `plugin` - The plugin, with its state.
fn problem(plugin: PluginStatus) -> Option<String> {
    let id = plugin.manifest.id;
    match plugin.state {
        PluginState::Active => None,
        PluginState::Waiting(missing) => Some(tr_with(
            "{id} waits for {names}",
            &[("id", &id), ("names", &missing.join(", "))],
        )),
        PluginState::Failed(reason) => Some(tr_with(
            "{id} stopped: {reason}",
            &[("id", &id), ("reason", &reason)],
        )),
    }
}
