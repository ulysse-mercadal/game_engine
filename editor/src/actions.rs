//! Runs the actions of plugins, in the same way for the menus, the panels and AIs.

use crate::Editor;
use crate::action_run::Asked;
use crate::panels::ReadyAction;
use crate::scenes::Next;
use editor_api::egui::{Context, Id};
use editor_api::ui_kit::{tr, tr_with};
use editor_api::{ActionContext, ActionInput, Commands, PartyRequest, Request, WorldView};
use engine_api::CommandError;
use engine_api::ecs::{Entity, Value, catch_panic};

/// What an action did.
pub struct ActionResult {
    pub id: &'static str,
    /// The objects to show.
    pub shown: Vec<Entity>,
    /// See [`ActionContext::answer`].
    pub answer: Value,
    /// What to give to [`Editor::follow_requests`] once the history has no group left: opening a
    /// scene forgets every change.
    pub requests: Commands,
}

impl Editor {
    /// Does an action. What it changes is undone as one. Nothing is changed on error.
    ///
    /// # Arguments
    ///
    /// * `id` - The one of the action.
    /// * `input` - Its settings.
    /// * `gesture` - The one that it is a part of, if any.
    /// * `label` - What the user reads to undo it, or none for the one of its first change.
    ///
    /// # Errors
    ///
    /// Fails with a text for the user if it cannot be done.
    pub(crate) fn run_action(
        &mut self,
        id: &str,
        input: &ActionInput,
        gesture: Option<Id>,
        label: Option<String>,
    ) -> Result<ActionResult, String> {
        let ready = self.ready_action(id)?;
        let selection = self.selection.clone();
        let done = self.run_ready(&ready, input, gesture, label);
        if done.is_err() {
            self.selection = selection;
        }
        done
    }

    /// The same, but what the action selected stays so on error.
    ///
    /// # Arguments
    ///
    /// * `ready` - The action.
    /// * `input` - Its settings.
    /// * `gesture` - The one that it is a part of, if any.
    /// * `label` - What the user reads to undo it, or none for the one of its first change.
    ///
    /// # Errors
    ///
    /// Fails with a text for the user if it cannot be done.
    fn run_ready(
        &mut self,
        ready: &ReadyAction,
        input: &ActionInput,
        gesture: Option<Id>,
        label: Option<String>,
    ) -> Result<ActionResult, String> {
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
                cancelled.map_err(|error| tr(&error.to_string()).to_owned())?;
                return Err(tr(&error.to_string()).to_owned());
            }
        };
        self.history.end(group, label, gesture);
        self.run_party_requests(called.party);
        Ok(ActionResult {
            id: ready.id,
            shown,
            answer: called.answer,
            requests: commands,
        })
    }

    /// Does an action for the user, who reads why when it fails. It is done later if it takes a
    /// while, and not at all while others are being run.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `id` - The one of the action.
    /// * `input` - Its settings.
    /// * `gesture` - What changes of the same one share, to be undone together.
    /// * `label` - What the user reads to undo it, or none for the usual one.
    pub(crate) fn act(
        &mut self,
        ctx: &Context,
        id: &str,
        input: ActionInput,
        gesture: Option<Id>,
        label: Option<String>,
    ) {
        if !self.can_change() {
            return;
        }
        let prepared = match gesture {
            None => self.prepare_action(id, &input),
            Some(_) => Ok(None),
        };
        match prepared {
            Ok(Some(prepared)) => return self.act_slowly(ctx, id, input, prepared, label),
            Ok(None) => {}
            Err(error) => return self.report_action(id, &error),
        }
        match self.run_action(id, &input, gesture, label) {
            Ok(mut done) => {
                self.finish_change(Ok(done.shown));
                self.follow_requests(ctx, &mut done.requests);
            }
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
            let input = match asked.settings.map(ActionInput::Settings) {
                Ok(input) => input,
                Err(error) => {
                    self.report_action(asked.id, &error);
                    continue;
                }
            };
            let waits = asked.gesture.is_none() && self.can_wait(ctx, asked.is_late);
            match waits {
                true => self.asked.push_back(Asked {
                    id: asked.id.to_owned(),
                    input,
                    label: asked.label,
                }),
                false => self.act(ctx, asked.id, input, asked.gesture, asked.label),
            }
        }
    }

    /// Shows what actions would change, until the next frame. One that cannot be done now shows
    /// nothing.
    ///
    /// # Arguments
    ///
    /// * `commands` - What panels asked for.
    pub(crate) fn show_asked_actions(&mut self, commands: &mut Commands) {
        for asked in commands.take_shown_actions() {
            let ready = self.ready_action(asked.id);
            let Some((ready, settings)) = ready.ok().zip(asked.settings.ok()) else {
                continue;
            };
            let selection = self.selection.clone();
            let input = ActionInput::Settings(settings);
            let called = self.call_plugin(|ctx| ready.action.run(&input, ctx));
            self.selection = selection;
            match called {
                Ok(mut called) if called.result.is_ok() => {
                    let changes = called.commands.take().into_iter();
                    changes.for_each(|request| self.hold(request.command));
                }
                Ok(_) => {}
                Err(error) => self.stop_action(ready.id, &error),
            }
        }
    }

    /// Does not use an action again until its plugin is reloaded, and tells the user why.
    ///
    /// # Arguments
    ///
    /// * `id` - The one of the action.
    /// * `error` - What its code said when it stopped.
    pub(crate) fn stop_action(&mut self, id: &'static str, error: &str) {
        self.report_action(id, error);
        self.panels.stop_action(id);
    }

    /// Tells why a line of the menu cannot be used now, or `None` if it can. An action that cannot
    /// even tell is not used again until its plugin is reloaded.
    ///
    /// # Arguments
    ///
    /// * `ready` - The action.
    /// * `line` - The number of the line.
    pub(crate) fn problem_of(&mut self, ready: &ReadyAction, line: usize) -> Option<String> {
        if !ready.is_ready {
            return Some(tr("Its plugin does not run").to_owned());
        }
        let input = ActionInput::Line(line);
        match self.call_plugin(|ctx| ready.action.check(&input, ctx)) {
            Ok(called) => called.result.err().map(|error| error.to_string()),
            Err(error) => {
                self.stop_action(ready.id, &error);
                Some(error)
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
    pub(crate) fn report_action(&mut self, id: &str, error: &str) {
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
            party,
            ..
        } = self.call_plugin(call)?;
        for request in commands.take() {
            self.run(request);
        }
        self.run_party_requests(party);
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
        let game = self.game_state();
        catch_panic(|| {
            let mut context = ActionContext {
                world: WorldView::new(self.engine.world()),
                commands: &mut commands,
                selection: &mut self.selection,
                extensions: self.panels.extensions(),
                session: &mut self.session,
                workspace: &workspace,
                game,
                tasks: &self.action_tasks,
                party: self.party.view(),
                looks: self.panels.looks(),
                answer: Value::Null,
            };
            let result = call(&mut context);
            (result, context.answer, context.party.take_requests())
        })
        .map(|(result, answer, party)| Called {
            result,
            commands,
            answer,
            party,
        })
    }

    /// Opens what plugins asked for, and reads again the files that they changed.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `commands` - What they asked for.
    pub(crate) fn follow_requests(&mut self, ctx: &Context, commands: &mut Commands) {
        match commands.take_scene().map(|scene| self.scene_inside(&scene)) {
            Some(Ok(scene)) => self.leave_scene(ctx, Next::OpenFile(scene)),
            Some(Err(error)) => self.report("scene", error),
            None => {}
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
    /// See [`ActionContext::party`].
    party: Vec<PartyRequest>,
}
