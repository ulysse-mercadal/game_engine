//! Runs actions one after the other, over as many frames as they need, for the window not to stop.
//! What they change is undone as one.

use crate::Editor;
use crate::actions::ActionResult;
use crate::history::Group;
use ai_link::ActionCall;
use editor_api::egui::Context;
use editor_api::ui_kit::{tr, tr_with};
use editor_api::{ActionInput, Level, Prepared, Selection};
use engine_api::ecs::catch_panic;
use engine_api::{Task, Tasks};
use std::time::{Duration, Instant};

/// How long a frame can work for actions before it is drawn, so that what is fast is done at once.
pub(crate) const PATIENCE: Duration = Duration::from_millis(30);
/// How often to look at what is prepared.
const LOOK_PERIOD: Duration = Duration::from_millis(15);

/// Actions that are being run. The user cannot change the scene meanwhile, but can take them back.
pub struct ActionRun {
    /// What the user reads.
    name: String,
    /// What the user reads to undo them, or none for the one of the first change.
    label: Option<String>,
    /// The frame where the user asked for them.
    frame: Option<u64>,
    owner: Owner,
    steps: Vec<RunStep>,
    done: Vec<ActionResult>,
    /// The next action, once its settings are known.
    next: Option<ReadyStep>,
    group: Group,
    /// What was selected before the first one.
    selection_before: Selection,
    /// What is selected for the next one, whatever the user clicks on meanwhile.
    selection: Selection,
}

/// Who asked for the actions, and gets their result.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    User,
    Assistant,
}

/// An action that waits for those that are being run, see [`Editor::can_wait`].
pub struct Asked {
    pub id: String,
    pub input: ActionInput,
    /// See [`Commands::act_as`](editor_api::Commands::act_as).
    pub label: Option<String>,
}

/// An action to run, with its settings.
pub enum RunStep {
    /// The settings are known.
    Known(String, ActionInput),
    /// They may use what the actions before gave.
    Asked(ActionCall),
}

struct ReadyStep {
    input: ActionInput,
    prepared: Option<Task<Prepared>>,
    /// A frame already waited for it.
    has_waited: bool,
}

/// Where a list of actions is after a frame.
pub enum Progress {
    Later(Box<ActionRun>),
    Done(Vec<ActionResult>),
    /// Nothing is changed.
    Failed(String),
}

impl RunStep {
    /// The id of the action.
    pub fn id(&self) -> &str {
        match self {
            Self::Known(id, _) => id,
            Self::Asked(call) => &call.action,
        }
    }
}

impl ActionRun {
    /// Whether someone asked for the actions.
    ///
    /// # Arguments
    ///
    /// * `owner` - Who may have.
    pub fn is_for(&self, owner: Owner) -> bool {
        self.owner == owner
    }
}

impl Editor {
    /// Gets actions ready to be run with [`go_on_with_actions`](Self::go_on_with_actions).
    ///
    /// # Arguments
    ///
    /// * `owner` - Who asked for them.
    /// * `name` - What the user reads.
    /// * `steps` - The actions.
    pub(crate) fn begin_actions(
        &mut self,
        owner: Owner,
        name: String,
        steps: Vec<RunStep>,
    ) -> ActionRun {
        ActionRun {
            label: (owner == Owner::Assistant).then(|| name.clone()),
            name,
            frame: None,
            owner,
            steps,
            done: Vec::new(),
            next: None,
            group: self.history.begin(),
            selection_before: self.selection.clone(),
            selection: self.selection.clone(),
        }
    }

    /// Runs actions until they are done, one fails or the frame has worked enough. Each one sees what
    /// those before did.
    ///
    /// # Arguments
    ///
    /// * `run` - The actions.
    pub(crate) fn go_on_with_actions(&mut self, mut run: ActionRun) -> Progress {
        self.release();
        self.selection = run.selection.clone();
        let end = Instant::now() + self.patience;
        let before = run.done.len();
        while run.done.len() < run.steps.len() {
            let is_late = run.done.len() > before && Instant::now() >= end;
            let went_on = match is_late {
                true => Ok(false),
                false => self.run_next(&mut run, end),
            };
            match went_on {
                Ok(true) => {}
                Ok(false) => {
                    run.selection = self.selection.clone();
                    return Progress::Later(Box::new(run));
                }
                Err(error) => return Progress::Failed(self.take_back(run, error)),
            }
        }
        self.history.end(run.group, run.label, None);
        Progress::Done(run.done)
    }

    /// Runs the next action. Returns whether it is done, since it may have to be prepared for longer
    /// than this frame. Only the frame that starts it waits a little.
    ///
    /// # Arguments
    ///
    /// * `run` - The actions.
    /// * `end` - When to stop waiting.
    ///
    /// # Errors
    ///
    /// Fails with a text for the user if it cannot be done.
    fn run_next(&mut self, run: &mut ActionRun, end: Instant) -> Result<bool, String> {
        let step = &run.steps[run.done.len()];
        let ready = match run.next.take() {
            Some(ready) => ready,
            None => {
                let input = match step {
                    RunStep::Known(_, input) => input.clone(),
                    RunStep::Asked(call) => self.input_of(call, &run.done)?,
                };
                let prepared = self.prepare_action(step.id(), &input)?;
                ReadyStep {
                    input,
                    prepared,
                    has_waited: false,
                }
            }
        };
        if let Some(prepared) = &ready.prepared {
            let left = match ready.has_waited {
                true => Duration::ZERO,
                false => end.saturating_duration_since(Instant::now()),
            };
            let Some(prepared) = prepared.take_within(left) else {
                run.next = Some(ReadyStep {
                    has_waited: true,
                    ..ready
                });
                return Ok(false);
            };
            let keep = prepared?;
            catch_panic(|| keep(&mut self.session))?;
        }
        let mut result = self.run_action(step.id(), &ready.input, None, None)?;
        if run.owner == Owner::Assistant {
            self.check_opened(&mut result)?;
        }
        self.finish_change(Ok(result.shown.clone()));
        self.settle_scene();
        run.done.push(result);
        Ok(true)
    }

    /// Refuses what an AI opens, if it would stop the game of the user or leave the project.
    ///
    /// # Arguments
    ///
    /// * `result` - What an action did.
    ///
    /// # Errors
    ///
    /// Fails with why it cannot be opened.
    fn check_opened(&self, result: &mut ActionResult) -> Result<(), String> {
        let Some(scene) = result.requests.take_scene() else {
            return Ok(());
        };
        if self.game.is_some() {
            return Err("the game is started: stop it first".to_owned());
        }
        let scene = self.scene_inside(&scene)?;
        result.requests.open_scene(scene);
        Ok(())
    }

    /// Starts to compute what an action needs, see [`Action::prepare`](editor_api::Action::prepare).
    ///
    /// # Arguments
    ///
    /// * `id` - The one of the action.
    /// * `input` - Its settings.
    ///
    /// # Errors
    ///
    /// Fails if there is no such action, or if it panics.
    pub(crate) fn prepare_action(
        &mut self,
        id: &str,
        input: &ActionInput,
    ) -> Result<Option<Task<Prepared>>, String> {
        let ready = self.ready_action(id)?;
        let called = self.call_plugin(|ctx| ready.action.prepare(input, ctx))?;
        Ok(called.result)
    }

    /// Lets the next action see what the last one selected and moved, without waiting for the
    /// next frame.
    fn settle_scene(&mut self) {
        self.selection.update();
        self.update(Duration::ZERO);
    }

    /// Takes back what actions did. Returns why, for the user.
    ///
    /// # Arguments
    ///
    /// * `run` - The actions.
    /// * `error` - Why they stop.
    fn take_back(&mut self, run: ActionRun, error: String) -> String {
        self.release();
        let cancelled = self.history.cancel(run.group, self.engine.world_mut());
        self.selection = run.selection_before;
        self.settle_scene();
        let error = match (run.owner, run.steps.get(run.done.len())) {
            (Owner::Assistant, Some(step)) => {
                let number = run.done.len() + 1;
                format!("action {number}, `{}`: {error}", step.id())
            }
            _ => error,
        };
        match cancelled {
            Ok(()) => error,
            Err(cancelled) => format!("{error}. {}", tr(&cancelled.to_string())),
        }
    }

    /// Stops the actions that are being run, and those that the user asked for after them. Returns
    /// whether there were some.
    pub(crate) fn cancel_actions(&mut self) -> bool {
        self.asked.clear();
        let run = self.action_run.take();
        let is_some = run.is_some();
        if let Some(run) = run {
            self.give_up(run);
        }
        is_some
    }

    /// The same, but only for those of an AI.
    pub(crate) fn cancel_assistant(&mut self) {
        let run = self.action_run.take_if(|run| run.is_for(Owner::Assistant));
        if let Some(run) = run {
            self.give_up(run);
        }
    }

    /// Takes back actions that nobody wants anymore. What they compute goes on by itself, so the next
    /// ones get other threads.
    ///
    /// # Arguments
    ///
    /// * `run` - The actions.
    fn give_up(&mut self, run: ActionRun) {
        self.take_back(run, String::new());
        self.action_tasks = Tasks::default();
    }

    /// Goes on with the actions of the user, then with those asked for meanwhile.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    pub(crate) fn go_on_with_user_actions(&mut self, ctx: &Context) {
        if let Some(run) = self.action_run.take_if(|run| run.is_for(Owner::User)) {
            self.go_on_for_user(ctx, run);
        }
        while self.action_run.is_none()
            && let Some(asked) = self.asked.pop_front()
        {
            self.act(ctx, &asked.id, asked.input, None, asked.label);
        }
    }

    /// Runs an action that takes a while for the user, who reads why when it fails.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `id` - The one of the action.
    /// * `input` - Its settings.
    /// * `prepared` - What [`prepare_action`](Self::prepare_action) started.
    /// * `label` - What the user reads to undo it, or none for the usual one.
    pub(crate) fn act_slowly(
        &mut self,
        ctx: &Context,
        id: &str,
        input: ActionInput,
        prepared: Task<Prepared>,
        label: Option<String>,
    ) {
        let name = self.action_name(id, &input);
        let step = RunStep::Known(id.to_owned(), input.clone());
        let mut run = self.begin_actions(Owner::User, name, vec![step]);
        run.label = label;
        run.frame = Some(ctx.cumulative_frame_nr());
        run.next = Some(ReadyStep {
            input,
            prepared: Some(prepared),
            has_waited: false,
        });
        self.go_on_for_user(ctx, run);
    }

    /// Goes on with the actions of the user until the frame has worked enough.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `run` - The actions.
    fn go_on_for_user(&mut self, ctx: &Context, run: ActionRun) {
        let id = run.steps[0].id().to_owned();
        match self.go_on_with_actions(run) {
            Progress::Later(run) => {
                self.action_run = Some(*run);
                ctx.request_repaint_after(LOOK_PERIOD);
            }
            Progress::Done(done) => {
                for mut done in done {
                    self.follow_requests(ctx, &mut done.requests);
                }
                ctx.request_repaint();
            }
            Progress::Failed(error) => self.report_action(&id, &error),
        }
    }

    /// What the actions that are being run are called, if some are.
    pub(crate) fn running_actions(&self) -> Option<&str> {
        self.action_run.as_ref().map(|run| &*run.name)
    }

    /// Whether an action that is asked for now is done after those that are being run. What the user
    /// asks for in a later frame than theirs is for a scene that they are changing.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `is_late` - See [`Commands::act_late`](editor_api::Commands::act_late).
    pub(crate) fn can_wait(&self, ctx: &Context, is_late: bool) -> bool {
        let frame = Some(ctx.cumulative_frame_nr());
        let run = self.action_run.as_ref();
        run.is_some_and(|run| is_late || run.frame == frame)
    }

    /// What the user can take back now, if there is something.
    pub(crate) fn next_undo(&self) -> Option<&str> {
        self.running_actions().or(self.history.next_undo())
    }

    /// Whether the user can change the scene. If actions are being run, tells to wait.
    pub(crate) fn can_change(&mut self) -> bool {
        match self.waiting_text() {
            None => true,
            Some(text) => {
                self.messages.add(Level::Warning, "scene", text);
                false
            }
        }
    }

    /// Why the user has to wait, if actions are being run.
    pub(crate) fn waiting_text(&self) -> Option<String> {
        let name = self.running_actions()?;
        let text = "Wait for the end of “{action}”, or undo it";
        Some(tr_with(text, &[("action", &name)]))
    }

    /// What the user reads for an action: the line of the menu, or its name.
    ///
    /// # Arguments
    ///
    /// * `id` - The one of the action.
    /// * `input` - Where its settings come from.
    fn action_name(&self, id: &str, input: &ActionInput) -> String {
        let Ok(ready) = self.ready_action(id) else {
            return id.to_owned();
        };
        let lines = ready.action.lines();
        let line = match input {
            ActionInput::Line(index) => lines.get(*index),
            ActionInput::Settings(_) => None,
        };
        tr(line.map_or(ready.action.label(), |line| line.label)).to_owned()
    }
}
