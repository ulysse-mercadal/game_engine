//! Runs the actions of plugins, in the same way for the menus, the panels and AIs.

use crate::Editor;
use crate::panels::ReadyAction;
use crate::scenes::Next;
use editor_api::egui::{Context, Id};
use editor_api::ui_kit::{tr, tr_with};
use editor_api::{ActionContext, ActionInput, Commands, Request, WorldView};
use engine_api::CommandError;
use engine_api::ecs::{Entity, Value, catch_panic};

/// What an action did.
pub struct ActionResult {
    /// The objects to show.
    pub shown: Vec<Entity>,
    /// See [`ActionContext::answer`].
    pub answer: Value,
}

impl Editor {
    /// Does an action. What it changes is undone as one. Nothing is changed on error.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `id` - The one of the action.
    /// * `input` - Its settings.
    /// * `gesture` - The one that it is a part of, if any.
    ///
    /// # Errors
    ///
    /// Fails with a text for the user if it cannot be done.
    pub(crate) fn run_action(
        &mut self,
        ctx: &Context,
        id: &str,
        input: &ActionInput,
        gesture: Option<Id>,
    ) -> Result<ActionResult, String> {
        let ready = self.ready_action(id)?;
        let called = self.call_plugin(|ctx| ready.action.run(input, ctx))?;
        called.result.map_err(|error| error.to_string())?;
        let mut commands = called.commands;
        if !commands.take_actions().is_empty() {
            return Err("an action cannot ask for another one".to_owned());
        }
        let group = self.history.begin();
        let shown = match self.make_changes(commands.take()) {
            Ok(shown) => shown,
            Err(error) => {
                let cancelled = self.history.cancel(group, self.engine.world_mut());
                cancelled.map_err(|error| error.to_string())?;
                return Err(error.to_string());
            }
        };
        self.history.end(group, None, gesture);
        self.follow_requests(ctx, &mut commands);
        let answer = called.answer;
        Ok(ActionResult { shown, answer })
    }

    /// Does an action for the user, who reads why when it fails.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `id` - The one of the action.
    /// * `input` - Its settings, or why they cannot be read.
    /// * `gesture` - What changes of the same one share, to be undone together.
    pub(crate) fn act(
        &mut self,
        ctx: &Context,
        id: &str,
        input: Result<ActionInput, String>,
        gesture: Option<Id>,
    ) {
        let result = input.and_then(|input| self.run_action(ctx, id, &input, gesture));
        match result {
            Ok(done) => self.finish_change(Ok(done.shown)),
            Err(error) => self.report_action(id, &error),
        }
    }

    /// Does what panels asked for with [`Commands::act`].
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `commands` - What they asked for.
    pub(crate) fn run_asked_actions(&mut self, ctx: &Context, commands: &mut Commands) {
        for asked in commands.take_actions() {
            let input = asked.settings.map(ActionInput::Settings);
            self.act(ctx, asked.id, input, asked.gesture);
        }
    }

    /// Whether a line of the menu can be used now. An action that cannot even tell is not used
    /// again until its plugin is reloaded.
    ///
    /// # Arguments
    ///
    /// * `ready` - The action.
    /// * `line` - The number of the line.
    pub(crate) fn can_act(&mut self, ready: &ReadyAction, line: usize) -> bool {
        if !ready.is_ready {
            return false;
        }
        let input = ActionInput::Line(line);
        match self.call_plugin(|ctx| ready.action.check(&input, ctx)) {
            Ok(called) => called.result.is_ok(),
            Err(error) => {
                let id = ready.id;
                self.report_action(id, &error);
                self.panels.stop_action(id);
                false
            }
        }
    }

    /// Finds an action that can be used, as far as its plugin goes.
    ///
    /// # Arguments
    ///
    /// * `id` - The one of the action.
    ///
    /// # Errors
    ///
    /// Fails if there is none, or if its plugin does not run.
    pub(crate) fn ready_action(&self, id: &str) -> Result<ReadyAction, String> {
        let actions = self.panels.actions(&self.engine);
        let found = actions.into_iter().find(|it| it.id == id);
        let found = found.filter(|it| it.is_ready);
        found.ok_or_else(|| tr_with("the action `{id}` is not there", &[("id", &id)]))
    }

    /// Makes changes in order. Returns the entities to show, which are those of the last one that
    /// has some.
    ///
    /// # Arguments
    ///
    /// * `requests` - The changes.
    ///
    /// # Errors
    ///
    /// Stops at the first one that fails. Those before are made.
    fn make_changes(&mut self, requests: Vec<Request>) -> Result<Vec<Entity>, CommandError> {
        let mut shown = Vec::new();
        for request in requests {
            let changed = self.make_change(request)?;
            if !changed.is_empty() {
                shown = changed;
            }
        }
        Ok(shown)
    }

    /// Tells the user why an action did not work.
    ///
    /// # Arguments
    ///
    /// * `id` - The one of the action.
    /// * `error` - Why.
    fn report_action(&mut self, id: &str, error: &str) {
        let actions = self.panels.actions(&self.engine);
        let action = actions.into_iter().find(|it| it.id == id);
        let name = action.map_or(id, |it| tr(it.action.label()));
        let values: [(&str, &dyn std::fmt::Display); 2] = [("action", &name), ("error", &error)];
        let text = tr_with("“{action}” failed: {error}", &values);
        self.report("extension", text);
    }

    /// Calls the code of a plugin that is not in a panel, then makes what it asks for.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `call` - The code.
    ///
    /// # Errors
    ///
    /// Fails if it panics. What it asked for is then forgotten.
    pub(crate) fn with_actions<R>(
        &mut self,
        ctx: &Context,
        call: impl FnOnce(&mut ActionContext) -> R,
    ) -> Result<R, String> {
        let Called {
            result,
            mut commands,
            ..
        } = self.call_plugin(call)?;
        for request in commands.take() {
            self.run(request);
        }
        self.run_asked_actions(ctx, &mut commands);
        self.follow_requests(ctx, &mut commands);
        Ok(result)
    }

    /// Calls the code of a plugin, without doing what it asks for.
    ///
    /// # Arguments
    ///
    /// * `call` - The code.
    ///
    /// # Errors
    ///
    /// Fails if it panics.
    pub(crate) fn call_plugin<R>(
        &mut self,
        call: impl FnOnce(&mut ActionContext) -> R,
    ) -> Result<Called<R>, String> {
        let mut commands = Commands::default();
        let workspace = self.workspace();
        catch_panic(|| {
            let mut context = ActionContext {
                world: WorldView::new(self.engine.world()),
                commands: &mut commands,
                selection: &mut self.selection,
                extensions: self.panels.extensions(),
                session: &mut self.session,
                workspace: &workspace,
                looks: self.panels.looks(),
                answer: Value::Null,
            };
            let result = call(&mut context);
            (result, context.answer)
        })
        .map(|(result, answer)| Called {
            result,
            commands,
            answer,
        })
    }

    /// Opens what plugins asked for, and reads again the files that they changed.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `commands` - What they asked for.
    pub(crate) fn follow_requests(&mut self, ctx: &Context, commands: &mut Commands) {
        if let Some(scene) = commands.take_scene() {
            self.leave_scene(ctx, Next::OpenFile(scene));
        }
        if let Some(workspace) = commands.take_workspace() {
            self.open_workspace(workspace);
            ctx.request_repaint();
        }
        let files = commands.take_changed_files();
        if !files.is_empty() {
            self.files_changed(ctx, &files);
        }
    }
}

/// What the code of a plugin gave.
pub struct Called<R> {
    pub result: R,
    pub commands: Commands,
    pub answer: Value,
}
